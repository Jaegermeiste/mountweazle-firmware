# System architecture

Normative: see MW-ENG-01, MW-SYS-01–04, MW-DRV, MW-LEG, MW-REL. Module names and ABI shapes below are proposals, subject to source inspection and budgets.

```mermaid
flowchart TD
  Host[Mount mode - Windows 11 storage stack] --> BOT[Rust MSC BOT and SCSI UFI]
  BOT --> LUN[LUN router and per-LUN sense]
  LUN --> Block[Block mapping and cache]
  LUN --> Diag[Diagnostic FAT volume]
  Block --> Media[Media detection and codec registry]
  Media --> Drive[Drive manager and scheduler]
  Diag --> Config[Atomic config and command registry]
  Config --> Drive
  Drive --> ABI[Audited C ABI]
  GW[Official GW tools] --> Flux[Flux mode - Greaseweazle protocol]
  Flux --> Arb[Exclusive ownership and safety gate]
  Arb --> ABI
  ABI --> PHY[C timer DMA GPIO USB peripheral and flux engine]
  PHY --> Disk[Physical mechanisms]
  Drive --> Log[Events health and journal]
  Block --> Log
  Config --> Log
  Log --> Diag
  Log --> CDC[Separate CDC telemetry]
```

## Layers and ownership
- Keep proven C startup, clock, board registers, timer/DMA/interrupts, USB peripheral and raw flux functions. C Greaseweazle parser retained as much as possible; gate every hardware-affecting entry through shared ownership and safety checks. New Rust logic: BOT/SCSI/UFI, LUN management, drive/media scheduler, codecs, logical block cache, parsers, diagnostics, configuration and health. USB class dispatch may require narrow C changes. No host OS logic in physical or codec layers.
- Cooperative event loop initially, no RTOS dependency. Existing USB/flux processing must remain responsive. Long jobs use explicit state machines, poll/step with bounded work; ISR collects events or DMA completion, never parses files, performs long recovery, blocks on logging or formats output. One physical engine/selected bus; multiple logical units and independently controlled idle motors. One owner at a time: Mount mode, Flux mode or maintenance. Diagnostics independent of floppy ownership where safe. No command can bypass the common safety gate.
- Per drive: mechanism instance, selected unit, known cylinder or unknown, motor state, media state, media generation, profile, cache references, current job. Per LUN: sense, pending unit attention, removal prevention, capacity and transport state. No hardcoded two-drive array assumptions outside board adapter. BOT only one outstanding command per interface; scheduler must not infer parallel SCSI requests from multiple LUNs.
- State lifetimes: boot ID, USB attach ID, mechanism instance, media session/generation and operation request ID distinct. Reset clears volatile ownership and invalidates affected cache; does not replay requests. Safe abort disables write gate, DMA/timers and selection as appropriate, invalidates uncertain position, reports possibly modified sectors. Disconnect with external power may not reset MCU; validate true detach detection.

## Rust/C boundary
Use `thumbv7em-none-eabi` initially to match verified soft-float upstream ABI (confirm build flags at pinned commit). One C startup, linker, vector table and IRQ ownership. Rust `no_std`, panic abort/fail-safe strategy, no unwind across ABI. Use `#[repr(C)]` layout and fixed-width scalars; avoid Rust enums/references/slices/trait objects across ABI; pass pointer plus length with checked conversion. Define nullability, alignment, lifetime, aliasing, interrupt context, units, ownership, bounds and error domain in paired headers/docs; assert size/offset in integration tests. Narrow functions for scheduling PHY jobs, reading completed data, time and events; no hidden second mutable view of DMA buffers. Explicitly transfer ownership CPU→DMA→CPU with appropriate barriers and platform coherency rules, and retain buffer until completion/cancel quiesces peripheral. No long-lived Rust reference across C mutation. Use static queues/pools; resource exhaustion returns explicit error. Avoid duplicating globals or bringing in a second HAL. Rust allocations require documented exception and budget.

Proposed development tree (not a mandate): keep upstream `src/`, `inc/`, `scripts/`; add `mountweazle/` with `crates/core`, `crates/firmware`, `ffi/`, `tests/fixtures`, `tools/`; root Cargo workspace or nested workspace integrated from Make. Host core uses `no_std` where practical, `std` only in tests/adapters. Separate Mount mode build target and stock target. Pin compiler/deps, inspect linker map for duplicate startup, sections, exception tables and static memory. Prefer minimal staticlib integration experiment (parser/state/checksum); compare stock and mixed ELF size, timing and stack. No hardware flash needed for initial link gate.

## State and mode transitions
Cold boot: safe GPIO/write gate off → validate persistent layout/config → controller POST → diagnostic availability → sequential mechanism POST → Mount mode ready or degraded. Genuine USB attach may rerun defined POST; ordinary reset/resume does not.

**Mount → Flux** requires an explicit request and safe host release of all affected volumes. Stop accepting relevant new Mount mode work, complete accepted writes and verification, invalidate cache, acquire exclusive owner, change presentation if needed. If host release cannot be established reject; do not assume empty queue means host has flushed.

**Flux → Mount** requires the controller to finish or safely abort Flux mode work, clear positioning and media observations, increment generations/reprobe, re-present LUNs. Cold boot always selects Mount mode. Offline maintenance follows same ownership discipline. Whether transition requires USB re-enumeration is empirical; live maintenance submission itself must not require reconnect.

## Fault containment and resources
A failing drive cannot poison other LUNs; parser failure permits safe raw blocks if geometry known; logger failure degrades observability, not safe reads; config failure uses last known-good/factory safe config; diagnostic FAT failure regenerates independent store. Integrity uncertainty blocks writes. Watchdog and panic recovery must leave write gate safe; crash record best-effort. Establish budgets before adding optional codecs: flash including bootloader, app, journal, staging and spare sectors; SRAM including upstream flux buffer, stack, DMA, Rust state and track cache; maximum loop latency, host deadlines, motor startup spacing, flash erase stalls and wear. Never allocate a full 1.44 MB fake disk in SRAM: generate sparse deterministic sectors/overlay. See validation backlog.
