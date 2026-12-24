// SPDX-License-Identifier: MIT
//! Link roots for a sizing ELF only; Rust ABI, never invoked by stock firmware.
#![no_std]
use mountweazle_core::{
    arena::{AT32F403A_SERIES, Arena, BASE, EXTENDED_SRAM_KIB, Layout as ArenaLayout, Storage},
    bot::HostTransfer,
    bulk_io::{InTicket, OutTicket, Reset},
    composite::{Composite, Idle, Reply},
    diagnostic_fat::{Volume, Workspace},
    diagnostic_store::{self, Bank},
    events::{Event, Filter},
    flash_service::{Completion, Fault, Flash, Operation},
    journal_pools::{JournalFlash, JournalPools},
    persistence::{Commit, Controller, Submission},
    settings, snapshot,
    transport::Transport,
};

#[cfg(not(crash_probe))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

use mountweazle_core::{diagnostic_store::Page, record::PAGE_BYTES};

const CRITICAL_PAGES: usize = 2;
const ROUTINE_PAGES : usize = 4;
const QUEUE_DEPTH   : usize = 8;
type  Pools                 = JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, QUEUE_DEPTH, PAGE_BYTES>;

struct Backend<'a> {
    pages : &'a [Page; CRITICAL_PAGES + ROUTINE_PAGES],
    status: Completion,
}

impl Flash for Backend<'_> {
    fn page(&self, page_index: usize) -> &[u8] {
        &self.pages[page_index]
    }

    fn completion(&mut self) -> Completion {
        core::mem::replace(&mut self.status, Completion::Busy)
    }

    fn start(&mut self, page_index: usize, op: Operation, data: &[u8]) -> Result<(), Fault> {
        // Retain submit arguments without doing I/O or assuming a hardware driver cost.
        core::hint::black_box((page_index, op, data));
        Ok(())
    }
}

impl JournalFlash for Backend<'_> {
    fn page_count(&self) -> usize {
        6
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Keep independent sizing inputs live without adding a wrapper to the measured ABI"
)]
#[unsafe(no_mangle)]
fn mw_measure_journal(
    pools  : &mut Pools,
    event  : Event,
    filter : &Filter,
    now    : u64,
    window : bool,
    pages  : &[Page; 6],
    status : Completion,
    storage: &mut Storage<'_>,
) {
    core::hint::black_box(pools.enqueue(event, filter));
    let _ = core::hint::black_box(pools.poll(
                now,
                window,
                &mut Backend { pages, status },
                storage.journal,
            ));
}

#[unsafe(no_mangle)]
fn mw_measure_diagnostics(
    volume    : &mut Volume<'_>,
    lba       : u32,
    sector    : &mut [u8; 512],
    banks     : [&Bank; 2],
    generation: Option<u32>,
    event_page: &Page,
    storage   : &mut Storage<'_>,
) {
    let _ = core::hint::black_box(mountweazle_core::events::page_report(event_page, sector));
    let image = &mut *storage.image;
    let _ = core::hint::black_box(volume.write(lba, sector));
    let _ = core::hint::black_box(volume.read(lba, sector));
    let _ = core::hint::black_box(volume.candidate(sector));

    if let Ok(plan) = diagnostic_store::replacement(volume, banks, generation, image) {
        let mut controller = Controller::default();
        let _ = core::hint::black_box(Commit::begin(&mut controller, plan));
    }

    let _ = core::hint::black_box(diagnostic_store::verify(image, banks[0], true));
    let _ = core::hint::black_box(diagnostic_store::recover_mount(volume, banks));
}

#[unsafe(no_mangle)]
fn mw_measure_mount<'a>(
    status: &'a [u8],
    active: &'a [u8],
    memory: &'a mut Workspace,
) -> Option<Volume<'a>> {
    Volume::new(status, active, memory).ok()
}

#[unsafe(no_mangle)]
fn mw_measure_settings(
    bytes : &[u8],
    limits: &settings::Limits,
    slots : [&[u8]; 2],
    uid   : [u32; 3],
    out   : &mut [u8],
) {
    let _ = core::hint::black_box(settings::validate(bytes, limits));
    let _ = core::hint::black_box(snapshot::export(slots, uid, limits, out));
    let _ = core::hint::black_box(snapshot::import(bytes, limits));
}

#[unsafe(no_mangle)]
fn mw_measure_transport(
    transport: &mut Transport,
    owner    : &mut Composite,
    wrapper  : &[u8],
    setup    : [u8; 8],
    data     : &[u8],
    intent   : HostTransfer,
) {
    let _ = core::hint::black_box(owner.command(transport, wrapper));
    let _ = core::hint::black_box(transport.plan(intent));

    if let Reply::ReceiveCoding(ticket) = core::hint::black_box(owner.setup(setup)) {
        core::hint::black_box(owner.coding_out(core::hint::black_box(ticket), data));
    }

    if let Some((id, notification)) = owner.serial_state() {
        core::hint::black_box(notification);
        core::hint::black_box(owner.notified(core::hint::black_box(id), true));
    }

    let Some(diagnostics) = owner.diagnostics() else {
        return;
    };

    if let Some(id) = diagnostics.arm_out() {
        core::hint::black_box(diagnostics.received(
            core::hint::black_box(id),
            data,
            mountweazle_core::flash_service::State::Idle,
        ));
    }

    if let Some((id, reply)) = diagnostics.send() {
        core::hint::black_box(reply);
        core::hint::black_box(diagnostics.sent(core::hint::black_box(id)));
    }

    core::hint::black_box(diagnostics.take_recovery_request());
}

// The archive symbol sizes drive linker reservations; zero-filled sizing
// symbols themselves are unreferenced and discarded by section GC.
macro_rules! size_symbol {
    ($name:ident,$ty:ty) => {
        #[unsafe(no_mangle)]
        pub static $name: [u8; core::mem::size_of::<$ty>()] = [0; core::mem::size_of::<$ty>()];
    };
}
size_symbol!(mw_size_pools, Pools);
// EXP-16 sensitivity only. Only the original queues are reserved in the link.
size_symbol!(
    mw_size_one_more,
    JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, { QUEUE_DEPTH + 1 }, PAGE_BYTES>
);
size_symbol!(
    mw_size_two_more,
    JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, { QUEUE_DEPTH + 2 }, PAGE_BYTES>
);
size_symbol!(
    mw_size_double_depth,
    JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, { QUEUE_DEPTH * 2 }, PAGE_BYTES>
);
size_symbol!(mw_size_fat, Workspace);
size_symbol!(mw_size_storage, Storage<'static>);
size_symbol!(mw_size_upper, (Bank, Page));
size_symbol!(mw_size_volume, Volume<'static>);
size_symbol!(mw_size_port, Composite);
size_symbol!(
    mw_size_async,
    (
        Controller,
        Commit<'static>,
        [mountweazle_core::scsi::UnitSerial; 3],
        [u8; mountweazle_core::scsi::REPLY_BYTES],
        mountweazle_core::diagnostic_fat::Sector, // immutable event snapshot
    )
);
size_symbol!(mw_size_bot, Transport);

#[expect(
    clippy::too_many_arguments,
    reason = "Keep independent sizing inputs live without adding a wrapper to the measured ABI"
)]
#[unsafe(no_mangle)]
fn mw_measure_layout(
    volume  : &Volume<'_>,
    medium  : mountweazle_core::scsi::Medium,
    uid     : [u32; 3],
    role    : mountweazle_core::backup_identity::Role,
    guid    : [u8; 16],
    part    : [u8; 16],
    policy  : settings::Diagnostics,
    cdc     : bool,
    recovery: bool,
    address : u32,
    sector  : &mut [u8; 512],
    cdb     : &[u8],
    reply   : &mut [u8; mountweazle_core::scsi::REPLY_BYTES],
) {
    use mountweazle_core::{
        diagnostic_disk::Layout,
        scsi::{self, Sense},
    };

    if let Ok(Some(layout)) = Layout::for_attach(guid, part, policy, cdc, recovery) {
        let _ = core::hint::black_box(layout.read(volume, address, sector));
    }

    core::hint::black_box(mountweazle_core::native_usb::controller_serial(uid));

    if let Some(id) = scsi::UnitSerial::new(role, uid) {
        let _ = core::hint::black_box(id.inquiry(cdb, reply));
    }

    let _ = core::hint::black_box(scsi::prepare(cdb, Sense::default(), medium, reply));
    let _ = core::hint::black_box(scsi::prepare_ufi_read(cdb, Sense::default(), medium, reply));
    let _ = core::hint::black_box(medium.synthetic_sector(address, sector));
}

#[expect(
    clippy::too_many_arguments,
    reason = "Keep independent sizing inputs live without adding a wrapper to the measured ABI"
)]
#[unsafe(no_mangle)]
fn mw_measure_submission(
    volume    : &Volume<'_>,
    readback  : &[u8],
    boot      : u32,
    generation: u32,
    slots     : [&[u8]; 2],
    nonce     : [u8; 16],
    fresh     : [u8; 16],
    response  : &[u8],
    scratch   : &mut [u8],
    image     : &mut [u8],
) {
    use mountweazle_core::status_submission::Challenge;

    if let Ok(c) = Challenge::new(slots, nonce) {
        core::hint::black_box(c.prompt());

        if let Ok(r) = c.confirm(response, fresh, scratch) {
            let _ = core::hint::black_box(r.first().verify_before_marker(readback));
            let _ = core::hint::black_box(r.second(readback, image));
        }
    }

    if let Ok(plan) =
        mountweazle_core::status_submission::stage_status(volume, boot, generation, slots, image)
    {
        let _ = core::hint::black_box(plan.verify_before_marker(readback));
        let _ = core::hint::black_box(plan.verify_after_marker(readback));
    }
}
size_symbol!(mw_size_layout, mountweazle_core::diagnostic_disk::Layout);

#[unsafe(no_mangle)]
fn mw_measure_arena(layout: ArenaLayout, window: &mut [u8]) -> Option<Storage<'_>> {
    let mut arena   = Arena::new(layout, BASE, window)?;
    let     storage = arena.storage()?;
    #[cfg(split_probe)]
    ARENA_PEAK.fetch_max(
        (mountweazle_core::arena::CAPACITY - arena.remaining()) as u32,
        core::sync::atomic::Ordering::Relaxed,
    );
    Some(storage)
}

/// Disposable target link only. The C owner verifies the silicon, linker
/// bounds and DMA exclusion, and holds the lease until this call returns.
#[unsafe(no_mangle)]
unsafe extern "C" fn mw_upper_init(base: *mut u8, end: u32, ring: u32) -> u32 {
    use mountweazle_core::arena::CAPACITY;

    if base.addr() != BASE as usize {
        return 0;
    }

    // SAFETY: upper.c grants exclusive access to the entire contiguous
    // linker-reserved span. Initialize before forming a slice. No reference
    // escapes this synchronous call or survives release of the gate.
    let window = unsafe {
        base.write_bytes(0, CAPACITY);
        core::slice::from_raw_parts_mut(base, CAPACITY)
    };
    let layout = ArenaLayout {
        series    : AT32F403A_SERIES,
        sram_kib  : EXTENDED_SRAM_KIB,
        bss_end   : end,
        ring_start: end,
        ring_bytes: ring,
    };
    u32::from(mw_measure_arena(layout, window).is_some())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Keep independent sizing inputs live without adding a wrapper to the measured ABI"
)]
#[unsafe(no_mangle)]
fn mw_measure_completion(
    tx       : &mut Commit<'_>,
    ticket   : Submission,
    index    : usize,
    outcome  : Option<Result<&[u8], ()>>,
    reset    : bool,
    idle     : bool,
    owner    : &mut Composite,
    transport: &mut Transport,
    out      : OutTicket,
    input    : InTicket,
    packet   : &[u8],
    reason   : Reset,
) {
    if reset {
        tx.cancel();

        if reason == Reset::Bus {
            owner.bus_reset();
        }

        let storage     = core::hint::black_box(tx.drain_cancelled(idle));
        let observation = Idle {
            ep0     : idle,
            bulk_out: idle,
            bulk_in : idle,
            storage,
            cdc_in    : idle,
            cdc_out   : idle,
            cdc_notify: idle,
        };
        core::hint::black_box(owner.drain(transport, core::hint::black_box(observation)));
    } else {
        core::hint::black_box(tx.observe(ticket, index, outcome));
        core::hint::black_box(owner.take_attach_recovery());
        core::hint::black_box(owner.configure(index as u8));
        let Some(io) = owner.bulk() else { return };

        if let Ok(setup) = packet.try_into()
            && let Ok(clear) = io.begin_clear(transport, setup)
        {
            let _ = core::hint::black_box(io.finish_clear(
                        transport,
                        core::hint::black_box(clear),
                        idle,
                        idle,
                    ));
        }

        core::hint::black_box(io.may_arm_out(transport));
        let _ = core::hint::black_box(io.queue_out(transport, packet));
        let _ = core::hint::black_box(io.take_out(out, idle));
        let _ = core::hint::black_box(io.queue_in(transport, packet));
        core::hint::black_box(io.transmit(input));
        let _ = core::hint::black_box(io.sent(transport, input, idle));
    }
}

/// Disposable probe only. The caller supplies opaque fixture bytes to keep
/// both outcomes reachable. This is never a firmware source of randomness.
#[cfg(device_recovery)]
#[unsafe(no_mangle)]
fn mw_measure_device_recovery(
    slots  : [&[u8]; 2],
    before : [&Bank; 2],
    after  : [&Bank; 2],
    pair   : Option<[mountweazle_core::status_submission::Context; 2]>,
    scratch: &mut Workspace,
    image  : &mut [u8],
) {
    use mountweazle_core::{
        device_recovery::{Attempt, DeviceSource},
        status_submission::Context,
    };

    struct Fixture(Option<[Context; 2]>);
    impl DeviceSource for Fixture {
        fn take_pair(&mut self) -> Option<[Context; 2]> {
            self.0.take()
        }
    }

    if let Ok(attempt) = Attempt::start(slots, before, &mut Fixture(pair)) {
        core::hint::black_box(attempt.prompt());
        let _ = core::hint::black_box(attempt.confirm(after, scratch, image));
    }
}
#[cfg(device_recovery)]
size_symbol!(
    mw_size_attempt,
    mountweazle_core::device_recovery::Attempt<'static>
);

/// Separate integration sizing root. Reuse the two data pages of the idle
/// bank scratch while the live filesystem and persistence queues are drained.
#[cfg(device_recovery)]
#[expect(
    clippy::too_many_arguments,
    reason = "Keep independent sizing inputs live without adding a wrapper to the measured ABI"
)]
#[unsafe(no_mangle)]
fn mw_measure_validation(
    banks     : [&Bank; 2],
    generation: u32,
    stems     : &[&str],
    limits    : &settings::Limits,
    workspace : &mut Workspace,
    storage   : &mut Storage<'_>,
    pools     : &Pools,
    reports   : &mut mountweazle_core::diagnostic_fat::Reports<'_>,
    stats     : &mut mountweazle_core::diagnostic_fat::Sector,
) {
    let [files, assembled, _] = &mut *storage.image;
    let validation            =  core::hint::black_box(snapshot::from_staging(
                                     banks, generation, stems, limits, workspace, files, assembled,
                                 ));
    reports.set_config_result(validation.as_ref());
    core::hint::black_box(pools.stats(stats));
    core::hint::black_box(pools.diagnostic_state());
}
#[cfg(device_recovery)]
size_symbol!(mw_size_stats, mountweazle_core::diagnostic_fat::Sector);

#[cfg(crash_probe)]
mod crash;

// Additional sizing and emulation image only. The stock startup never calls
// these roots. No peripheral, flash, drive or normal journal access.
#[cfg(crash_probe)]
mod fatal {
    use super::crash::{CrashLog, REPORT_BYTES};
    use crate::controller_assert;

    use mountweazle_core::retained::Retained;

    // SAFETY: isolated NOLOAD section outside initialized data and BSS.
    // Retained uses only full-domain atomic integers. Startup validates it.
    #[unsafe(link_section = ".mw_retained")]
    static RETAINED: Retained = Retained::empty();
    static LOG     : CrashLog = CrashLog::empty();

    #[cfg(split_probe)]
    pub(super) fn guard_failure(message: &[u8]) -> ! {
        // Best effort only. Preserve the first fault and never resume USB.
        let _captured = RETAINED.capture(message);
        mw_crash_stop()
    }

    #[panic_handler]
    fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
        LOG.panic(info);
        let mut buffer    = [0; REPORT_BYTES];
        let     _captured = RETAINED.capture(LOG.report(&mut buffer));
        mw_crash_stop()
    }

    // SAFETY: unique emulator stop symbol. No return or unwinding.
    #[inline(never)]
    #[unsafe(no_mangle)]
    fn mw_crash_stop() -> ! {
        loop {
            core::hint::spin_loop();
        }
    }

    // SAFETY: unique emulator-only root for a confirmed cold start, before
    // any writer is active. Never infer a cold start from an invalid CRC.
    #[unsafe(no_mangle)]
    extern "C" fn mw_crash_cold() {
        RETAINED.initialize_cold();
    }

    // SAFETY: emulator-only symbol with three integer arguments. Never export
    // deliberate failure injection to a deployable image or host command.
    #[unsafe(no_mangle)]
    extern "C" fn mw_measure_crash(boot: u32, seconds: u32, scenario: u32) {
        LOG.sample(boot, seconds);
        controller_assert!(LOG, mw_measure_crash, scenario != 1);
        assert!(scenario != 2);
    }

    // SAFETY: unique emulator root. Caller owns one aligned, writable output
    // array exclusively until return. No pointer is retained.
    #[unsafe(no_mangle)]
    extern "C" fn mw_crash_report(output: &mut [u8; REPORT_BYTES]) -> usize {
        match RETAINED.recover(output) {
            Ok(Some(report)) => {
                let text = report.text();
                text.len()
            }

            Ok(None) => 0,
            Err(_)   => usize::MAX,
        }
    }

    // SAFETY: Rust sizing root only. Normal-context archive through the same
    // cooperative controller used by the journal. No MMIO in this image.
    #[unsafe(no_mangle)]
    fn mw_measure_archive<'a>(
        log    : &mut super::ControllerLog,
        pages  : &[super::Page; 6],
        output : &'a mut [u8; REPORT_BYTES],
        reports: &mut mountweazle_core::diagnostic_fat::Reports<'a>,
    ) {
        let backend = super::Backend {
            pages,
            status: super::Completion::Busy,
        };
        let _ = core::hint::black_box(log.archive(&RETAINED, &backend, output));

        if let Ok(text) = log.pools.crash_snapshot(&backend, output) {
            reports.set_crash(text);
        }
    }
}

#[cfg(split_store)]
type ControllerLog = mountweazle_core::telemetry::ControllerLog<4, 41, 32, PAGE_BYTES>;
#[cfg(all(crash_probe, not(split_store)))]
type ControllerLog = mountweazle_core::telemetry::ControllerLog<
    CRITICAL_PAGES,
    ROUTINE_PAGES,
    QUEUE_DEPTH,
    PAGE_BYTES,
>;
#[cfg(crash_probe)]
size_symbol!(mw_size_controller_log, ControllerLog);
#[cfg(crash_probe)]
size_symbol!(
    mw_size_frozen_crash,
    [u8; mountweazle_core::retained::REPORT_BYTES]
);

#[cfg(crash_probe)]
#[path = "../usb-pma/foreground.rs"]
mod foreground;

/// Isolated growth link. Exercise all observation boundaries with runtime inputs.
#[cfg(crash_probe)]
#[expect(
    clippy::too_many_arguments,
    reason = "Keep independent sizing inputs live without adding a wrapper to the measured ABI"
)]
#[unsafe(no_mangle)]
fn mw_measure_telemetry(
    words          : &mut foreground::Pma,
    observation_cdc: foreground::Snapshot,
    log            : &mut ControllerLog,
    owner          : &mut Composite,
    transport      : &mut Transport,
    observation    : Idle,
    setup          : [u8; 8],
    packet         : &[u8],
    sense          : mountweazle_core::scsi::Sense,
    volume         : &mut Volume<'_>,
    banks          : [&Bank; 2],
    validation     : Result<&settings::Candidate<'_>, &snapshot::StagedError>,
    pages          : &[Page; 6],
    ticks          : u64,
    uptime_us      : u64,
    window         : bool,
    storage        : &mut Storage<'_>,
) {
    use core::hint::black_box;
    black_box(log.sample(uptime_us));
    black_box(log.configure(owner, setup[0]));
    let _ = black_box(log.command(owner, transport, packet));
    black_box(log.setup(owner, setup));
    black_box(log.drain(owner, transport, observation));
    log.check_condition(sense);
    let _ = black_box(log.mount(volume, banks));
    log.validation(validation);
    let mut backend = Backend {
        pages,
        status: Completion::Busy,
    };
    let _ = black_box(log.poll(ticks, window, &mut backend, storage.journal));

    if let Ok(plans) = foreground::service(owner, log, uptime_us, words, observation_cdc) {
        black_box((plans.rx, plans.tx));
    }

    black_box(log.runtime.pop());
    black_box(log.suppressed());
}

#[cfg(split_probe)]
#[path = "../usb-pma/split_banks.rs"]
mod split_banks;
#[cfg(split_probe)]
#[path = "../usb-pma/split_fixture.rs"]
mod split_fixture;
#[cfg(split_probe)]
#[path = "../usb-pma/split_loop.rs"]
mod split_loop;
#[cfg(split_probe)]
size_symbol!(mw_size_split, split_fixture::Fixture);
#[cfg(split_probe)]
size_symbol!(mw_size_split_buffers, split_fixture::Buffers);

#[cfg(split_probe)]
static ARENA_PEAK: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
