// SPDX-License-Identifier: MIT
//! Link roots for a sizing ELF only; Rust ABI, never invoked by stock firmware.
#![no_std]
use mountweazle_core::{
    arena::{Arena, BASE, Layout as ArenaLayout, Storage},
    bot::HostTransfer,
    diagnostic_fat::{Volume, Workspace},
    diagnostic_store::{self, Bank},
    events::{Event, Filter},
    flash_service::{Completion, Fault, Flash, Operation},
    journal_pools::{JournalFlash, JournalPools},
    native_usb::DiagnosticPort,
    settings, snapshot,
    transport::Transport,
};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

type Pools = JournalPools<2, 4, 8, 2048>;
type Page = [u8; 2048];
struct Backend<'a> {
    pages: &'a [Page; 6],
    status: Completion,
}
impl Flash for Backend<'_> {
    fn page(&self, i: usize) -> &[u8] {
        &self.pages[i]
    }
    fn completion(&mut self) -> Completion {
        core::mem::replace(&mut self.status, Completion::Busy)
    }
    fn start(&mut self, i: usize, op: Operation, data: &[u8]) -> Result<(), Fault> {
        // Retain submit arguments without doing I/O or assuming a hardware driver cost.
        core::hint::black_box((i, op, data));
        Ok(())
    }
}
impl JournalFlash for Backend<'_> {
    fn page_count(&self) -> usize {
        6
    }
}

#[unsafe(no_mangle)]
fn mw_measure_journal(
    p: &mut Pools,
    e: Event,
    f: &Filter,
    now: u64,
    window: bool,
    pages: &[Page; 6],
    status: Completion,
    storage: &mut Storage<'_>,
) {
    core::hint::black_box(p.enqueue(e, f));
    let _ =
        core::hint::black_box(p.poll(now, window, &mut Backend { pages, status }, storage.journal));
}
#[unsafe(no_mangle)]
fn mw_measure_diagnostics(
    v: &mut Volume<'_>,
    lba: u32,
    sector: &mut [u8; 512],
    banks: [&Bank; 2],
    generation: Option<u32>,
    storage: &mut Storage<'_>,
) {
    let image = &mut *storage.image;
    let _ = core::hint::black_box(v.write(lba, sector));
    let _ = core::hint::black_box(v.read(lba, sector));
    let _ = core::hint::black_box(v.candidate(sector));
    let _ = core::hint::black_box(diagnostic_store::prepare(v, banks, generation, image));
    let _ = core::hint::black_box(diagnostic_store::verify(image, banks[0], true));
    let _ = core::hint::black_box(diagnostic_store::recover_mount(v, banks));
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
    bytes: &[u8],
    limits: &settings::Limits,
    slots: [&[u8]; 2],
    uid: [u32; 3],
    out: &mut [u8],
) {
    let _ = core::hint::black_box(settings::validate(bytes, limits));
    let _ = core::hint::black_box(snapshot::export(slots, uid, limits, out));
    let _ = core::hint::black_box(snapshot::import(bytes, limits));
}
#[unsafe(no_mangle)]
fn mw_measure_transport(
    t: &mut Transport,
    p: &mut DiagnosticPort,
    wrapper: &[u8],
    setup: [u8; 8],
    data: &[u8],
    intent: HostTransfer,
) {
    let _ = core::hint::black_box(t.command(wrapper, 0));
    let _ = core::hint::black_box(t.plan(intent));
    let _ = core::hint::black_box(p.control(setup, data));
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
size_symbol!(mw_size_fat, Workspace);
size_symbol!(mw_size_storage, Storage<'static>);
size_symbol!(mw_size_upper, (Bank, Page));
size_symbol!(mw_size_volume, Volume<'static>);
size_symbol!(mw_size_port, DiagnosticPort);
size_symbol!(mw_size_bot, Transport);

#[unsafe(no_mangle)]
fn mw_measure_layout(
    v: &Volume<'_>,
    medium: mountweazle_core::scsi::Medium,
    guid: [u8; 16],
    part: [u8; 16],
    address: u32,
    sector: &mut [u8; 512],
    cdb: &[u8],
    reply: &mut [u8; 36],
) {
    use mountweazle_core::{
        diagnostic_disk::Layout,
        scsi::{self, Sense},
    };
    if let Ok(layout) = Layout::new(guid, part, false) {
        let _ = core::hint::black_box(layout.read(v, address, sector));
    }
    let _ = core::hint::black_box(scsi::prepare(cdb, Sense::default(), medium, reply));
    let _ = core::hint::black_box(medium.synthetic_sector(address, sector));
}
#[unsafe(no_mangle)]
fn mw_measure_submission(
    req: &[u8],
    trigger: &[u8],
    boot: u32,
    generation: u32,
    slots: [&[u8]; 2],
    image: &mut [u8],
) {
    let _ = core::hint::black_box(mountweazle_core::status_submission::prepare_receipt(
        req, trigger, boot, generation, slots, image,
    ));
}
size_symbol!(mw_size_layout, mountweazle_core::diagnostic_disk::Layout);

#[unsafe(no_mangle)]
fn mw_measure_arena(layout: ArenaLayout, window: &mut [u8]) -> Option<Storage<'_>> {
    Arena::new(layout, BASE, window)?.storage()
}
