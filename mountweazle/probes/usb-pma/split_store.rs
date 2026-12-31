// SPDX-License-Identifier: MIT
//! Emulator-only foreground. One polled controller, no physical addresses.
//! The emulator supplies a separate array for synthetic NOR and a request
//! mailbox. All firmware buffers are charged to the split SRAM reservation.
use super::{Attachment, ControllerLog, Fixture, SPLIT_PMA_BYTES};
use core::num::NonZeroU32;
use mountweazle_core::{
    arena::AT32F403A_SERIES,
    durable::{Controller, Medium},
    events::Kind,
    flash_layout::{JOURNAL_LIMIT, Plan, Region, STORE_BASE, STORE_PAGES},
    flash_service::{Fault, Flash, State},
    journal_pools::{Archive, Pool},
    persistence::Error as PlanError,
    record::{self, PAGE_BYTES, Store},
    retained::{REPORT_BYTES, Retained},
    settings::{self, Limits},
    settings_writer::Writer,
};

           const LIMITS  : Limits     = [Some(8..=20), Some(8..=20)];
           const CRITICAL: usize      = 4;
           const ROUTINE : usize      = JOURNAL_LIMIT - CRITICAL;
// One synthetic tick per turn. Allow a full body and one parked turn.
pub(super) const TIMEOUT : NonZeroU32 = NonZeroU32::new((PAGE_BYTES / 2 + 1) as u32).unwrap();
           type  Page                 = [u8; PAGE_BYTES];
pub(super) type  Pages                = [Page; STORE_PAGES];

#[repr(C)]
pub(super) struct Memory {
    active  : Page,
    prepared: Page,
    journal : Page,
    transfer: Page,
}

struct Nor {
    pages      : &'static mut Pages,
    // Only the dedicated maintenance entry arms the watchdog.
    detached   : bool,
    // One admitted page per detached boot. The SRAM guard independently
    // binds that page and verifies the erase before returning.
    needs_erase: bool,
}

fn issue_step(bytes: &mut [u8], value: u16) {
    // SAFETY: the SRAM routine receives an exclusive live synthetic page or pair.
    // The synthetic controller is idle before the routine returns.
    unsafe { mw_maintenance_issue(bytes.as_mut_ptr(), bytes.len(), u32::from(value)) }
}

impl Medium for Nor {
    fn requires_erase(&self) -> bool {
        self.needs_erase
    }

    fn read(&self, page: usize) -> &Page {
        &self.pages[page]
    }

    fn erase(&mut self, page: usize) -> Result<(), Fault> {
        if self.detached {
            issue_step(&mut self.pages[page], u16::MAX);
            self.needs_erase = false;
        } else {
            self.pages[page].fill(0xff);
        }

        Ok(())
    }

    fn program(&mut self, page: usize, offset: usize, value: u16) -> Result<(), Fault> {
        let pair = &mut self.pages[page][offset..offset + 2];

        if pair != [0xff; 2] {
            return Err(Fault::Program);
        }

        if self.detached {
            issue_step(pair, value);
        } else {
            pair.copy_from_slice(&value.to_le_bytes());
        }

        Ok(())
    }
}

pub(super) struct Owner {
    device     : Controller<'static, Nor>,
    writer     : Writer<'static>,
    journal    : &'static mut Page,
    generation : u32,
    active     : &'static [u8],
    ticks      : u64,
    quarantined: bool,
}

unsafe extern "C" {
    static mut mw_boot_plan: BootPlan;
    fn mw_watchdog_reset() -> u32;
    fn mw_maintenance_take(token: *mut u32, command: u32) -> u32;
    fn mw_maintenance_progress() -> u32;
    fn mw_maintenance_begin(grant: u32, command: u32, destination: usize) -> u32;
    fn mw_maintenance_issue(bytes: *mut u8, length: usize, value: u32);
    fn mw_maintenance_exit(verified: u32) -> !;
}

impl Owner {
    // A USB bus reset never invokes boot. Only a fresh controller startup may
    // replace the identity, even if the next generation is already durable.
    pub(super) fn boot(
        pages : &'static mut Pages,
        memory: &'static mut Memory,
    ) -> Option<(Self, Attachment)> {
        let store      = Self::open(pages, memory, false)?;
        let attachment =
            settings::validate(store.active, &LIMITS)
                .ok()
                .and_then(|set| {
                    Attachment::plan(&set, [None; 2], [1; 16], [2; 16], false, SPLIT_PMA_BYTES).ok()
                })
                .or_else(|| Attachment::cdc_only(SPLIT_PMA_BYTES).ok())?;
        Some((store, attachment))
    }

    #[inline(never)]
    fn open(
        pages   : &'static mut Pages,
        memory  : &'static mut Memory,
        detached: bool,
    ) -> Option<Self> {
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

        Some(Self {
            device: Controller::new(
                layout,
                Nor {
                    pages,
                    detached,
                    needs_erase: detached,
                },
                &mut memory.transfer,
            ),
            writer : Writer::new(&mut memory.prepared, TIMEOUT),
            journal: &mut memory.journal,
            generation,
            active,
            ticks      : 0,
            // SAFETY: the store link supplies a no-argument, read-only
            // reset flag sampler. Keep this decision across USB resets.
            quarantined: unsafe { mw_watchdog_reset() } != 0,
        })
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

        let mut view = self.device.settings();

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

        let mut view = self.device.journal();

        match log.poll(self.ticks, window, &mut view, self.journal) {
            // A refused ring scan issued no controller operation. Preserve
            // the queued event and let the other pool make progress.
            Err(PlanError::Damaged | PlanError::FullGeneration) => Ok(REJECTED),
            Ok(Some((_, State::VolatileOnly(_)))) | Err(_)      => Err(()),
            _ if log.pools.diagnostic_state() == State::Idle    => Ok(IDLE),
            _                                                   => Ok(PENDING),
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

    let view    = store.device.journal();
    let scratch = (&mut store.journal[..REPORT_BYTES]).try_into().unwrap();

    match log.archive(&MW_STORE_RETAINED, &view, scratch) {
        Ok(Archive::Empty)                              => IDLE,
        Ok(Archive::Pending)                            => PENDING,
        Ok(Archive::Verified)                           => COMMITTED,
        Err(mountweazle_core::persistence::Error::Busy) => BUSY,
        Err(_)                                          => REJECTED,
    }
}

// Private emulator ABI only. Output is a dedicated, disjoint host mailbox.
// Never expose raw configuration through CDC, a diagnostic file or a save.
const EVIDENCE_HEADER: usize = 8;
const EVIDENCE_BODY  : usize = EVIDENCE_HEADER + 2 * PAGE_BYTES;
const EVIDENCE_BYTES : usize = EVIDENCE_BODY + size_of::<u32>();

/// Copy one coherent pair between turns. Never infer a valid configuration
/// from a fragment. A refusal invalidates any previous mailbox contents.
#[unsafe(no_mangle)]
extern "C" fn mw_store_evidence(
    state: &mut Fixture,
    log  : &ControllerLog,
    out  : &mut [u8; EVIDENCE_BYTES],
) -> u32 {
    super::memory::guards();
    let store = &mut state.store;
    out.fill(0);

    // USB reset events may be queued without a controller operation.
    // Inspect both writers directly and never drain the queue for a read.
    if     store.generation                          != 0
        || store.quarantined
        || store.writer.reserved()
        || log.pools.quarantined().is_some()
        || log.pools.service(Pool::Critical).state() != State::Idle
        || log.pools.service(Pool::Routine).state()  != State::Idle
    {
        return 0;
    }

    let view  = store.device.settings();
    let slots = [view.page(0), view.page(1)];

    // Pending operations return empty views. Require a nonblank body and
    // an entirely erased marker on each page before copying either one.
    for slot in slots {
        if     slot.len()                                != PAGE_BYTES
            || slot[PAGE_BYTES - record::MARKER_BYTES..] != [0xff; record::MARKER_BYTES]
            || slot.iter().all(|&byte| byte == 0xff)
        {
            return 0;
        }
    }

    out[..4] .copy_from_slice(b"MWTE");
    out[4..6].copy_from_slice(&1u16.to_le_bytes());
    out[6..8].copy_from_slice(&(PAGE_BYTES as u16).to_le_bytes());
    out[EVIDENCE_HEADER..EVIDENCE_HEADER + PAGE_BYTES].copy_from_slice(slots[0]);
    out[EVIDENCE_HEADER + PAGE_BYTES..EVIDENCE_BODY]  .copy_from_slice(slots[1]);
    let crc = record::checksum(&out[..EVIDENCE_BODY]);
    out[EVIDENCE_BODY..]                              .copy_from_slice(&crc.to_le_bytes());
    EVIDENCE_BYTES as u32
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
        // Read counters without advancing either queue or the settings writer.
         8    => return log.pools.service(Pool::Critical).dropped(),
         9    => return log.pools.service(Pool::Routine).dropped(),
        10    => return log.suppressed().1,

        // Compare the recovered diagnostic text against the host fixture.
        // No page addresses or raw reports cross the probe boundary.
        11 => {
            if store.quarantined || store.writer.reserved() {
                return BUSY;
            }

            let view    = store.device.journal();
            let scratch = (&mut store.journal[..REPORT_BYTES]).try_into().unwrap();

            return match log.pools.crash_snapshot(&view, scratch) {
                Ok(text) if input.data.get(..input.length as usize) == Some(text) => COMMITTED,
                _                                                                 => REJECTED,
            };
        }

        _ => return 0,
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

// Retained mailbox. A request alone carries no authority. The first three
// grant bits describe detached USB, drained DMA and stopped Flux. The SRAM
// issuer checks the owner separately.
#[repr(C)]
struct Maintenance {
    grant  : u32,
    command: u32,
    boot_id: u32, // Synthetic event provenance only. Never grants ownership.
    request: Request,
}

// Private BSS populated by the startup gate. The producer supplies an
// independently planned successor and the exact settings, never a digest
// or an address selected by the mailbox. Journal events have no input.
#[repr(C)]
struct BootPlan {
    page      : u32,
    generation: u32,
    boot_id   : u32,
    request   : Request,
}

impl BootPlan {
    fn matches(&self, task: &Maintenance, settings: bool) -> bool {
        let proposed = &task.request;
        let approved = &self.request;

        if     self.boot_id      == 0
            || self.boot_id      != task.boot_id
            || proposed.expected != approved.expected
            || proposed.length   != approved.length
        {
            return false;
        }

        if !settings {
            return proposed.expected == 0 && proposed.length == 0;
        }

        let length = approved.length as usize;
        length != 0 && length <= PAGE_BYTES && proposed.data[..length] == approved.data[..length]
    }
}

// Private boot command only. Never infer permission from generation zero.
const PROVISION    : u32 = 5;
const RECOVER_FIRST: u32 = 6;

// Bind one destination before the backend can issue commands. The ordinary
// writer still selects its own page and must agree with this immutable scan.
// Detached journal startup may scan a complete ring before arming WDT.
fn destination(pages: &Pages, command: u32) -> Option<(usize, u32)> {
    if command == RECOVER_FIRST {
        // The writer independently checks the interrupted prefix and spare.
        return pages[1].iter().all(|&byte| byte == 0xff).then_some((1, 1));
    }

    if command == PROVISION {
        // Independent of the writer's erased-slot check. A torn first
        // commit is recovery evidence and cannot authorize another erase.
        return pages[..2]
            .iter()
            .flatten()
            .all(|&byte| byte == 0xff)
            .then_some((0, 1));
    }

    if command == 2 {
        let active = record::latest_settings(&pages[0], &pages[1]).ok()??;
        let first  = record::inspect(&pages[0], Store::Settings).ok()?;
        let index  = usize::from(first.is_some_and(|slot| slot.generation == active.generation));
        return Some((index, active.generation.checked_add(1)?));
    }

    let layout = Plan::checked(
                     AT32F403A_SERIES,
                     256,
                     PAGE_BYTES,
                     STORE_BASE,
                     CRITICAL,
                     ROUTINE,
                 )?;

    let (region, count) = match command {
        3 => (Region::Critical, CRITICAL),
        4 => (Region::Routine, ROUTINE),
        _ => return None,
    };

    let start               = (layout.page(region, 0)? - STORE_BASE) / PAGE_BYTES;
    let ring                = pages.get(start..start + count)?;
    let (index, generation) =
        mountweazle_core::persistence::destination(
            ring.iter().map(|page| {
                // SAFETY: this private entry owns the scan counter. An empty
                // slice ends the scan with Error::Size before decoding a page.
                if unsafe { mw_maintenance_progress() } == 0 {
                    page.as_slice()
                } else {
                    &[]
                }
            }),
            PAGE_BYTES,
        )
        .ok()?;
    // SAFETY: close the final page interval before opening the store.
    (unsafe { mw_maintenance_progress() } == 0).then_some((start + index, generation))
}

#[unsafe(no_mangle)]
extern "C" fn mw_store_maintain(
    pages : &'static mut Pages,
    memory: &'static mut Memory,
    log   : &mut core::mem::MaybeUninit<ControllerLog>,
    task  : &mut Maintenance,
) -> u32 {
    const SETTINGS : u32   =  8;
    const JOURNAL  : u32   = 16;
    const INITIAL  : u32   = 32;
    const RECOVERY : u32   = 64;
    const QUIET    : u32   =  7;
    // One complete ring search, one body and the launch/verify turns.
    const MAX_TURNS: usize = JOURNAL_LIMIT + PAGE_BYTES / 2 + 16;

    // SAFETY: private startup owns the mailbox exclusively. The SRAM
    // routine clears the grant synchronously and retains no pointer.
    let grant = unsafe { mw_maintenance_take(&mut task.grant, task.command) };

    let owner = match task.command {
        2             => SETTINGS,
        PROVISION     => SETTINGS | INITIAL,
        RECOVER_FIRST => SETTINGS | RECOVERY,
        3 | 4         => JOURNAL,
        _             => return REJECTED,
    };

    if grant != (QUIET | owner) {
        return REJECTED;
    }

    // SAFETY: the one-shot startup gate copied the private plan into BSS
    // before returning a grant. The issuer and planner only read it until reset.
    let raw_plan = &raw const mw_boot_plan;
    let plan     =  unsafe { &*raw_plan };
    let settings =  owner & SETTINGS != 0;

    if !plan.matches(task, settings) || !super::start_log(log, plan.boot_id) {
        return REJECTED;
    }

    if destination(pages, task.command) != Some((plan.page as usize, plan.generation)) {
        return REJECTED;
    }

    // SAFETY: start_log initialized this exclusive slot on success.
    let log             = unsafe { log.assume_init_mut() };
    let Some(mut store) = Owner::open(pages, memory, true) else {
        return REJECTED;
    };

    if store.quarantined {
        return REJECTED;
    }

    if settings {
        let input       = &plan.request;
        let Some(bytes) =  input.data.get(..input.length as usize) else {
            return REJECTED;
        };

        let view  = store.device.settings();
        let slots = [view.page(0), view.page(1)];

        let prepared = match task.command {
            2 => store
                .writer
                .prepare_bytes(slots, Some(input.expected), bytes, &LIMITS),

            PROVISION if input.expected == 0 => {
                store.writer.prepare_bytes(slots, None, bytes, &LIMITS)
            }

            RECOVER_FIRST if input.expected == 0 => {
                store.writer.prepare_first_recovery(slots, bytes, &LIMITS)
            }

            _ => return REJECTED,
        };

        if prepared.is_err() {
            return REJECTED;
        }
    } else {
        log.emit(if task.command == 3 {
            Kind::UsbControllerFault
        } else {
            Kind::BotReset
        });
    }

    // SAFETY: this dedicated entry never attaches USB. A successful
    // claim owns the controller and IRQ mask through the terminal reset.
    if unsafe { mw_maintenance_begin(grant, task.command, plan.page as usize) } != 0 {
        return REJECTED;
    }

    let mut verified = false;

    for _ in 0..MAX_TURNS {
        match store.poll(log, true, None) {
            Ok(PENDING)               => continue,
            Ok(COMMITTED) if settings => verified = true,

            Ok(IDLE) if owner == JOURNAL => {
                let pool = if task.command == 3 {
                    Pool::Critical
                } else {
                    Pool::Routine
                };

                verified = log.pools.service(pool).workload().committed_events == 1;
            }

            _ => {}
        }

        break;
    }

    // SAFETY: never return to a caller with the watchdog armed.
    unsafe { mw_maintenance_exit(u32::from(verified)) }
}

#[cfg(durability_probe)]
#[path = "split_durability.rs"]
mod qualification;
