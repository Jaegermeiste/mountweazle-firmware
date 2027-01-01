# Hardware, mechanisms and POST

## User-reported development setup (not independently measured)
| Item | Detail |
|---|---|
| Controller | Greaseweazle V4.1, stock firmware currently operational |
| Combo mechanism | TEAC FD-505, rev 102-U, P/N 19307571-02 |
| GW unit A | 5.25-inch mechanism |
| GW unit B | 3.5-inch mechanism |
| Power | GW and FD-505 supplied by PC ATX PSU; GW USB power disabled |
| Host | Windows 11 USB connection |
| Evidence | User reports successful stock GW CLI flux reads on both mechanisms; write/format not verified |
| Historical reference | TEAC FD-05PU USB 3.5-inch drive P/N 19308262-62, unavailable and retired from current testing |
| Other available | Generic USB-floppy adapter, 26-pin↔34-pin adapter |

A/B here denote GW physical mappings, not proof of Windows letter assignment. Confirm cable twist/jumpers, termination, select/motor wiring, shared signals and board write-enable. V4.1 setup warns against multiple strong 150-ohm terminators on a bus. Do not modify wiring while powered. External ATX supply means removing USB may not reset MCU. Recovery requires actual reset/power procedure per board instructions. No added current/voltage sensing.

## Saved stock evidence

The existing Windows inventory identifies the development unit as V4.1, AT32F403A at 216 MHz, 224 KiB SRAM, 128 KiB buffer, firmware 1.6 and Host Tools 1.23. The saved USB tree records full-speed CDC. A separate design BOM has a conflicting MCU comment and ordering code. Exact flash density and mechanism-specific behavior remain open. See the [variant and resource budget](engineering/M0_RESOURCE_BUDGET.md).

## Provisional electrical map

Confirm the mapping against the board and drive documentation, firmware
observations and drive responses. Follow the [M2 read-only qualification
policy](TEST_PLAN.md#m2-read-only-qualification-and-write-safety).

PC 34-pin convention: pins 10/16 independent motor controls, 12/14 drive selects, 34 DISK CHANGE (may differ in Shugart configurations), shared INDEX, TRACK0, WP, READ DATA, WRITE DATA, WRITE GATE, direction/step/head select. Cable twist and jumper mode affect mapping. FD-505 multiplexing of status and change latch must be measured, not assumed. Verify actual polarity and pin assignment. Never use arbitrary pin control to bypass safety or board WP. Raw commands may require documented restrictions.

## Mechanism profile fields (proposal)
Identity name/vendor/model/revision, unit/select/motor mapping, cylinder limit and head count, TPI, permitted RPM/density/data rate/step modes, direction/step pulse and interval in us, head settling/load time, index timeout, motor startup delay/stability/idle timeout, change-line semantics (including latch clear), TRACK0 and WP behavior, read/write/format allowlists, double-step mapping and compatibility restrictions. Built-ins, generic conservative fallback, validated user profile and overrides. No manufacturer auto-detection from Shugart signals. Declared/verified status separate. Safety envelope independent of user values; unknown drive should not permit unsafe write/seek.

FD-505 provisional: 5.25-inch 96 TPI 1.2M HD; 360K 48-TPI media double-step read only initially, verify manual revision; do not advertise compatible 360K writes on narrow head. 3.5-inch 720K DD/1.44M HD at nominal 300 RPM. 5.25-inch HD normally 360 RPM, verify drive mode (possible 300 RPM options). 300 RPM = 200 ms/rev; 360 RPM ≈166.7 ms/rev. These are expected values not measured. Reference future validation mechanisms: genuine 48 TPI 360K Panasonic JU-455-5, 1.2M TEAC FD-55GFR/Panasonic JU-475, standalone TEAC FD-235HF/Panasonic JU-257/Sony MPF920 variants; exact revision capability must be verified before sourcing/use.

## Motor and mechanism scheduling
Use independent motor state OFF→START_PENDING→STARTING→STABILIZING→READY→STOPPING/FAULT. Serialize spin-up windows (high inrush observed by user); configurable inter-start delay and settle, start next only after previous window closes safely; both may remain spinning if electrically supported. Do not conflate motor running with engine ownership. Apply profile timing; asynchronous wait, bounded INDEX and seek timeouts. Do not spin every TUR or click repeatedly on absent media. Check disk-change line passively if valid and select requirements met; bounded active probe only when needed. Missing INDEX may be no disk, gate condition, stalled motor or sensor issue; report unavailable rather than assert absence. Avoid inferring analog stall/current from digital signals.

## POST
Controller: reset cause, clock/peripheral state, config and journal integrity, safe RAM/buffer initialization (no destructive test of live stack), layout/version and firmware compatibility, safety gate. Mechanism A then B: select, observe TRACK0, bounded homing only if needed (FD-505 may self-home), optional small seek away/back if profile allows, start motor serialized, INDEX/RPM/startup/jitter checks when possible, media/WP observation. Never drive against end-stop or home indefinitely. PASS/FAIL/WARNING/SKIPPED/UNAVAILABLE per subtest; no media-dependent failure solely from absent disk. Faulted drive quarantined; others and diagnostics stay available. Trigger genuine cold startup or true fresh attach when distinguishable; not generic USB reset or suspend/resume. Record limitations when external power masks detach. Rerun only explicit maintenance with safe ownership.
