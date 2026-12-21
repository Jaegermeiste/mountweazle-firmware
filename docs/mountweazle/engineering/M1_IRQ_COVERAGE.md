# M1 interrupt ordering and core coverage

2026-12-21 UTC · local candidate relative to `2f5658f5a877b87df71530562fbdccba06bd68a8`.
[Parent #3](https://github.com/Jaegermeiste/mountweazle-firmware/issues/3)
and [gate #11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11)
remain open. MW-USB-01/02/03/05, MW-SCSI-01, MW-DIAG-01–05,
MW-LOG-01/02, MW-TST-01 and MW-SEC-01. ADR-004/015/019.
Follow the [bench sequence](M1_BENCH_READINESS.md) and
[coverage review](QUALITY_RELEASE.md#reviewing-rust-coverage-changes).

## Published adapter and local tests

All seven Actions runs for the base commit succeeded, including
[extended quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50698438450)
and [Windows and ARM](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50698435888).
Managed security sign-off remains open. Check the separate analysis records.
The Windows job verified three mock identities and five rejection reasons
without device queries. Local WSL invocation of the unchanged PowerShell
fixture was blocked by AuthorizationManager. No policy changes.

The new [host model](../../../mountweazle/probes/usb-pma/interrupts.rs)
runs through the existing recovery harness with the C packet-memory planner
and Rust foreground adapter. It models a stopped endpoint, register toggle
writes, hardware ownership, pending completion flag, captured original ticket
and foreground retirement. No target ISR, MMIO or flash backend is installed.

- **#24 and #25.** With BOT IN pending, alternate both orders of simultaneous
  CDC completion handling for 64 turns each. Delayed and repeated dispatch
  must preserve packet data and deliver the storage completion once.
  Inject class reset before and after capturing the pair. Keep CDC alive
  while storage drains. Reject a late storage acknowledgement.
- **#25 and #26.** Place bus reset at eight boundaries from command arrival
  through foreground acknowledgement. Discard uncommitted plans. Test all
  127 incomplete drain masks before the all-idle case at each boundary.
  Only a retired RECOVER acknowledgement transfers once to the next attach.
  Reject the old OUT ticket and accept a fresh STATUS. This tests a reset-first
  scheduling contract. Real interrupt masking, reset flag priority, rearm
  order, endpoint timing and throughput still require target evidence.
- **#26 and #29.** Alternate 160 whole tracks per synthetic LUN on one BOT
  pair. Reconstruct 4,320 sectors in RAM, verify FAT12 geometry, duplicate
  FATs, zero data, distinct serials and continued GPT access on LUN zero.
  Windows classification, assignment and reattach require [direct
  observations](M1_DIRECT_IDENTITY.md). Keep the native ID unassigned
  pending [PID approval](https://github.com/pidcodes/pidcodes.github.com/pull/1457).
- **#27 and #28.** Check valid and invalid ring translations, exhausted
  controller tickets, repeat cancellation and crash submission, readback
  failure and retained evidence after retry exhaustion. Exercise staged
  file bounds, missing and duplicate settings, torn confirmations, invalid
  history and validation logging. Hardware timing, safe programming windows,
  actual persistence through reset and host save behavior remain open.
- **#52.** Reviewed Hardware setup, Getting help and What you can do today.
  No change to the stock user experience. Explain diagnostic discovery,
  FOLLOW levels, STOP, saved versus active settings and recovery only once
  verified on a supported native build.

## Local reproduction and limits

Follow QUALITY_RELEASE.md for check, coverage, valgrind, asan, branches
and miri. Run the journal-sram probe with `--emulate` in its isolated
environment. Private working evidence is under `.session/m1-irq/`.

| Check | Observation |
| --- | --- |
| Rust 1.100.1 | 173 tests in each profile, three EP0 checks, formatting and Clippy passed |
| LLVM host core | 3,693/3,715 lines (99.41%), 97.47% regions. Previous 97.73% lines, 95.71% regions. Inline test code contributes to the denominator. |
| Nightly 2026-12-09 | 948/1,044 instrumented outcomes (90.80%), previously 897. Local LLVM tools 23.1.5. Hosted branch gate awaits publication. |
| Additional checks | Rust ASan and Memcheck, seven bridge tests under Memcheck, Miri library, phase ordering, crash, foreground and M1 boundaries, TSan crash and foreground, seed 61 million-case stress and 43 engineering tests passed |
| ARM production / debug | 63,596 / 65,204 bytes flash against 131,072. Static SRAM 21,984 / 22,112 against 32,768. Unchanged probe sizes. Expected negative link guards and warm crash reconstruction passed. |

No evidence here authorizes target access, firmware programming or media use.
The next hardware input is identification of the disconnected probe and
connector. Seek separate permission for read-only inspection. Preserve
separate USB personalities as fallback. No M1 exit or release claim.

## Terminal close and reopen · 2026-12-21

Local follow-up to `059270c` for #25 and #27, MW-USB-03, MW-DIAG-05,
MW-LOG-02, MW-TST-01 and ADR-015/019. The initial foreground regression
failed when a parsed RECOVER was waiting for an IN slot. Dropping DTR,
then reopening and polling an idle slot, transmitted the old response.
The generic subscription close path had left STATUS and RECOVER queued.

On a DTR falling edge, discard unsent replies, input suffixes, partial
commands and the subscription. An IN packet already handed to USB retains
its original ticket. A submitted recovery reply still requires its matching
ACK. A previously acknowledged request survives once. A later queued
command cannot inherit the ACK. The host can still see an already staged
packet. A terminal that holds DTR high needs STOP to end the subscription.

For an armed OUT bank the adapter has two paths under serialization with
bus reset. Reset always takes priority.

1. If a packet arrived or quiescence is uncertain, keep the old ticket.
   Discard its eventual completion without parsing it. This conservative
   path can discard the first new command if the old bank remains armed.
2. After the controller has stopped reception, confirm NAK, no pending
   transfer flag and no captured or queued callback. Only then call
   `DiagnosticIo::retire_closed_out` with the original ticket and confirmed
   idle state. Forget the ticket only on success. Resume normal foreground
   planning with a stopped bank. Never infer idle from DTR alone.

The host bridge exercised both orders of STATUS and RECOVER in one packet
with BOT IN outstanding. It also modelled a quiet stop and a packet arriving
during close. The next STATUS succeeded in both simulations. Only the model
supplies the stop confirmation so far. On the target, verify endpoint stop
and flag readback, reset precedence, delayed callbacks, first command after
reopen and uninterrupted storage traffic before claiming live operation.

Local results in `.session/m1-619/` include the failing regression, fixed
suite, 175 Rust tests per profile, Clippy, ASan, Memcheck, 18 targeted Miri
and TSan tests each, seed 619 million-case stress, nine host bridge tests
under Memcheck and 49 engineering tests. Lines 3,704/3,726 (99.41%),
branches 953/1,048 (90.94%). The native USB missed-branch ceiling decreased
from 11 to 10. Production/debug growth probes remain 63,596/65,204 flash
bytes and 21,984/22,112 static SRAM bytes. Unlinked paths may cost more in
a complete target image. Reviewed ticket ownership, stale ACK rejection,
PMA separation and recovery boundaries. No new dependencies, drive access,
flash operations or changes to legacy transport.

## Stopped CDC receive bank after an odd packet count

Local #25/#27 host evidence on d1f5fa7, MW-USB-03, MW-LOG-01 and
MW-SEC-01. The old close fixture accepted only a literal register value.
After one completed packet the simulated DTOG bit changed and the fixture
incorrectly retained a quiet ticket. The regression failed before the fix.

The host now checks ownership and captured callbacks separately, then uses
the configuration C planner to validate the stopped bank, descriptor and
endpoint. It discards the returned write plan. No register is written.
Three preceding packet counts crossed with quiet, pending and captured
completion states exercised nine cases. A misdirected descriptor blocked
retirement. Stale tickets failed, a late RECOVER did not run, the first
STATUS after reopen succeeded and the outstanding BOT read completed.

All nine mixed bridge tests passed under the host runner and Memcheck.
Both that binary and an empty libtest control reported zero errors and the
same possible 64-byte thread allocation. The frozen harness check passed.
Logs are in .session/m1-638/. Only test code changed. No target size impact.
A real endpoint stop must still be demonstrated with readback and reset
serialization on the bench. Masking interrupts alone cannot prevent the
peripheral completing a transfer during a toggle write.
