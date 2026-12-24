// SPDX-License-Identifier: MIT
//! Emulator-only foreground. One polled controller, no physical addresses.
//! The emulator supplies a separate array for synthetic NOR and a request
//! mailbox. All firmware buffers are charged to the split SRAM reservation.
use super::{Attachment, ControllerLog, Fixture, SPLIT_PMA_BYTES};
use core::num::NonZeroU32;
use mountweazle_core::{
    arena::AT32F403A_SERIES,
    events::Kind,
    flash_layout::{JOURNAL_LIMIT, Plan, Region, STORE_BASE, STORE_PAGES},
    flash_service::{Completion, Fault, Flash, Operation, State},
    journal_pools::{Archive, JournalFlash},
    record::{MARKER_BYTES, PAGE_BYTES},
    retained::{REPORT_BYTES, Retained},
    settings::{self, Limits},
    settings_writer::Writer,
};

           const LIMITS  : Limits     = [Some(8..=20), Some(8..=20)];
           const MARKER  : usize      = PAGE_BYTES - MARKER_BYTES;
           const CRITICAL: usize      = 4;
           const ROUTINE : usize      = JOURNAL_LIMIT - CRITICAL;
           const TIMEOUT : NonZeroU32 = NonZeroU32::new(8).unwrap();
           type  Page                 = [u8; PAGE_BYTES];
pub(super) type  Pages                = [Page; STORE_PAGES];

#[repr(C)]
pub(super) struct Memory {
    active  : Page,
    prepared: Page,
    journal : Page,
    transfer: Page,
}

struct Device {
    layout  : Plan,
    pages   : &'static mut Pages,
    transfer: &'static mut Page,
    pending : Option<(usize, Operation)>,
}

// Translate a logical slot only within the granted owner's address range.
struct View<'a> {
    device  : &'a mut Device,
    settings: bool,
}

impl View<'_> {
    fn physical(&self, index: usize) -> Option<usize> {
        let (region, slot) = if self.settings {
            (Region::Settings, index)
        } else if index < CRITICAL {
            (Region::Critical, index)
        } else {
            (Region::Routine, index - CRITICAL)
        };

        let address = self.device.layout.page(region, slot)?;
        Some((address - STORE_BASE) / PAGE_BYTES)
    }
}

impl Flash for View<'_> {
    fn page(&self, index: usize) -> &[u8] {
        assert!(self.device.pending.is_none());
        &self.device.pages[self.physical(index).unwrap()]
    }

    fn start(&mut self, index: usize, op: Operation, data: &[u8]) -> Result<(), Fault> {
        let page = self.physical(index).ok_or(Fault::Protection)?;
        assert!(self.device.pending.is_none());
        self.device.transfer.copy_from_slice(data);
        self.device.pending = Some((page, op));
        Ok(())
    }

    fn completion(&mut self) -> Completion {
        let (page, op) =  self.device.pending.take().unwrap();
        let bytes      = &mut self.device.pages[page];

        match op {
            Operation::Erase => bytes.fill(0xff),

            Operation::ProgramBody => {
                for (byte, source) in bytes[..MARKER].iter_mut().zip(self.device.transfer.iter()) {
                    *byte &= source;
                }
            }

            Operation::ProgramMarker => bytes[MARKER..].fill(0),
        }

        Completion::Done
    }
}

impl JournalFlash for View<'_> {
    fn yield_after_page(&self) -> bool {
        true
    }

    fn page_count(&self) -> usize {
        JOURNAL_LIMIT
    }
}

pub(super) struct Owner {
    device     : Device,
    writer     : Writer<'static>,
    journal    : &'static mut Page,
    generation : u32,
    active     : &'static [u8],
    ticks      : u64,
    quarantined: bool,
}

impl Owner {
    // A USB bus reset never invokes boot. Only a fresh controller startup may
    // replace the identity, even if the next generation is already durable.
    pub(super) fn boot(
        pages : &'static mut Pages,
        memory: &'static mut Memory,
    ) -> Option<(Self, Attachment)> {
        let layout = Plan::checked(
                         AT32F403A_SERIES,
                         256,
                         PAGE_BYTES,
                         STORE_BASE,
                         CRITICAL,
                         ROUTINE,
                     )?;

        let (generation, active) =
            match mountweazle_core::record::latest_settings(&pages[0], &pages[1]) {
                Ok(Some(candidate)) => {
                    let active = memory.active.get_mut(..candidate.payload.len())?;
                    active.copy_from_slice(candidate.payload);
                    (candidate.generation, &*active)
                }

                _ => (0, &[][..]),
            };

        let attachment =
            settings::validate(active, &LIMITS)
                .ok()
                .and_then(|set| {
                    Attachment::plan(&set, [None; 2], [1; 16], [2; 16], false, SPLIT_PMA_BYTES).ok()
                })
                .or_else(|| Attachment::cdc_only(SPLIT_PMA_BYTES).ok())?;
        Some((
            Self {
                device: Device {
                    layout,
                    pages,
                    transfer: &mut memory.transfer,
                    pending : None,
                },
                writer : Writer::new(&mut memory.prepared, TIMEOUT),
                journal: &mut memory.journal,
                generation,
                active,
                ticks      : 0,
                quarantined: false,
            },
            attachment,
        ))
    }

    fn poll(
        &mut self,
        log    : &mut ControllerLog,
        window : bool,
        request: Option<&Request>,
    ) -> Result<u32, ()> {
        if self.quarantined || log.pools.quarantined().is_some() {
            return Err(());
        }

        let mut view = View {
            device  : &mut self.device,
            settings: true,
        };

        if let Some(input) = request {
            // Reject contention before reading any slot. The caller may retry.
            if self.writer.reserved() || log.pools.diagnostic_state() != State::Idle {
                return Ok(BUSY);
            }

            let Some(bytes) = input.data.get(..input.length as usize) else {
                return Ok(REJECTED);
            };
            let slots       = [view.page(0), view.page(1)];

            if self
                .writer
                .prepare_bytes(slots, Some(input.expected), bytes, &LIMITS)
                .is_err()
            {
                return Ok(REJECTED);
            }
        }

        // Rejected mailbox submissions do not advance the simulated clock.
        self.ticks = self.ticks.saturating_add(1);

        if self.writer.reserved() {
            return self
                .writer
                .poll(&mut view, self.ticks, window, &LIMITS)
                .map(|done| if done.is_some() { COMMITTED } else { PENDING })
                .map_err(|_| ());
        }

        view.settings = false;

        match log.poll(self.ticks, window, &mut view, self.journal) {
            Ok(Some((_, State::VolatileOnly(_)))) | Err(_)   => Err(()),
            _ if log.pools.diagnostic_state() == State::Idle => Ok(IDLE),
            _                                                => Ok(PENDING),
        }
    }
}

const IDLE     : u32 = 1;
const PENDING  : u32 = 2;
const COMMITTED: u32 = 3;
const BUSY     : u32 = 4;
const REJECTED : u32 = 5;

#[repr(C)]
struct Request {
    expected: u32,
    length  : u32,
    data    : Page,
}

// The emulator seeds this mailbox independently of initialized controller RAM.
// Never issued by a USB request. Archive only during exclusive startup.
#[unsafe(no_mangle)]
static MW_STORE_RETAINED: Retained = Retained::empty();

fn startup_archive(store: &mut Owner, log: &mut ControllerLog) -> u32 {
    if store.quarantined || store.writer.reserved() {
        return BUSY;
    }

    let view = View {
        device  : &mut store.device,
        settings: false,
    };
    let scratch = (&mut store.journal[..REPORT_BYTES]).try_into().unwrap();

    match log.archive(&MW_STORE_RETAINED, &view, scratch) {
        Ok(Archive::Empty)                              => IDLE,
        Ok(Archive::Pending)                            => PENDING,
        Ok(Archive::Verified)                           => COMMITTED,
        Err(mountweazle_core::persistence::Error::Busy) => BUSY,
        Err(_)                                          => REJECTED,
    }
}

/// Synthetic scheduler entry, called between USB turns with IRQs restored.
/// Test event injection uses the same log as real USB observations.
#[unsafe(no_mangle)]
extern "C" fn mw_store_poll(
    state  : &mut Fixture,
    log    : &mut ControllerLog,
    command: u32,
    input  : &Request,
) -> u32 {
    super::memory::guards();
    let store = &mut state.store;

    match command {
        0..=2 => {}
        3     => log.emit(Kind::UsbControllerFault),
        4     => log.emit(Kind::BotReset),
        5     => return store.generation,
        6     => return mountweazle_core::record::checksum(store.active),
        7     => return startup_archive(store, log),
        _     => return 0,
    }

    match store.poll(log, command != 0, (command == 2).then_some(input)) {
        Ok(status) => status,

        Err(()) => {
            store.quarantined = true;
            log.emit(Kind::SettingsStoreFailed);
            0
        }
    }
}
