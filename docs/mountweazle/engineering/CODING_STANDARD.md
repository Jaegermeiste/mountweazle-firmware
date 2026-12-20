# Coding standard and contributor policy

Normative principles: readable, maintainable, defensive and deterministic code; safe Rust for new high-level logic; preserve upstream C conventions in inherited files. Inspired by Clean Code, CERT C, BARR-C, JPL Power of Ten and Design by Contract; no claim of certification or formal MISRA compliance.

## Readability

Use named compile-time constants for hardware limits, memory regions, endpoint addresses and repeated format sizes. Derive related bounds from the owning definition. Prefer Rust `const` or scoped C constants and macros over mutable globals. Keep independent golden wire bytes and boundary values in tests where deriving them from the implementation would hide a regression.

Use descriptive intention-revealing snake_case, subsystem-prefixed C API names, explicit units (`motor_start_timeout_ms`, `step_interval_us`, `target_cylinder`, `spindle_rpm_x100`, `host_bytes_written`). Short names only in obvious local scope. Avoid Hungarian notation except established upstream style, cryptic flags, magic constants and unexplained abbreviations. Use named constants for protocol/physical values, cite spec or measured reason. Prefer explicit enums/state transitions over mutually inconsistent booleans. Separate command validation, block mapping, codec, flux and logging responsibilities; dependency directions clear. Avoid gratuitous abstraction, duplicate logic, premature optimization and speculative features. DRY/KISS/YAGNI pragmatically. Optimize only with measured CPU, memory or latency evidence; document trade-offs and verify regression.

Soft review triggers for new code (not automatic rejection): about 50 executable lines/function, cyclomatic complexity >10, nesting >3 levels, >5–6 parameters, 100-character line guideline. Justify where complete state machine is clearer than forced fragmentation. Use clang-format/rustfmt on new code only; do not reformat inherited code wholesale.

## Parameter and variable names

Describe the value's purpose at the point of use. Include units when a
number could mean bytes, pages, events or ticks. Apply this to function
arguments, const generics, closures, destructured values, tests and probes.
For example, the journal's `CRITICAL_PAGES` and `ROUTINE_PAGES` size the two
rings. `QUEUE_DEPTH` counts event slots per queue and `PAGE_BYTES` sizes
one page image. Use matching terms in the caller, writer and service.

Keep `i` and `j` for obvious short index loops. Conventional lifetimes and
generic type parameters are fine where the role is genuinely generic.
Prefer a specific name such as `Backend` when the type has a subsystem role.
Retain established protocol acronyms and standard algorithm notation
where they aid comparison with the specification. Document any lint
exception at the narrowest applicable scope. Preserve external ABI names.

Review meaning even when a name passes the automated checks. In particular,
check that distinct quantities in the same scope have distinct names.

## Comments and contracts
Self-documenting code plus useful comments: explain WHY, hardware quirks, timing sources, protocol section, concurrency/ownership, invariant, compatibility workaround, nonobvious design and deliberate deviation. Do not repeat syntax or let comments drift. Public C Doxygen and Rustdoc describe purpose, units, input/output, errors, side effects, pre/postconditions, lifetime/ownership, blocking, ISR safety, failure/partial effects and relevant specs. Document unsafe invariants at each Rust unsafe block (`SAFETY:`) and review all FFI/pointer code. Example:
```c
/** Schedule a bounded seek without blocking the USB loop.
 * @pre Caller owns selected physical engine; target within validated profile.
 * @return Explicit queued/error status; not proof of physical completion.
 * @note Not callable from ISR context.
 */
```
No API is considered implemented merely because example exists.

## Safety rules
- Check external lengths, ranges, signed/unsigned conversions, multiplication/addition overflow, indexes and pointer null/alignment before access. Never trust BPB, CBW, flux, profile or journal fields. Use fixed-width types and checked arithmetic. Rust Result/Option and exhaustive matches; C explicit domain status enums; no ignored errors without rationale. Avoid `unwrap`/`expect` on external input. Assertions for internal bugs, never release-removable safety checks. Panic/fault path leaves hardware safe.
- Static allocation default; bounded pools/queues. Heap or recursion exception requires evidence, explicit owner review and measured bound. No unbounded waits/retries. Use cooperative steps and deadlines; blocking delays restricted to justified low-level operations. No logging/formatting/erase in IRQ or hot path. Use measured stack, not assumptions.
- No unchecked Rust unsafe across FFI; explicit buffer ownership, no aliasing while DMA writes, synchronization/barriers, ABI layout and panic abort. C and Rust must agree on soft-float ABI, target, vector table and startup. Keep unsafe boundary small. No second HAL or hidden duplicate global state.
- Use meaningful domain errors and map SCSI sense at presentation layer. Fail closed for write uncertainty; preserve other safe subsystems. No fake success, fake error, fabricated test evidence or rollback claims. Document legal state transitions, entry/exit, cancellation, timeout and owner; keep media generation explicit.

## AI and human review
Root AGENTS.md mandatory; inspect upstream before coding, do not invent APIs, avoid unrelated refactor, document assumptions, no hidden TODO pretending feature done, no arbitrary dependency, no unauthorized flash/push/destructive work, no test-bypass safety exceptions. Code review checks traceable requirement, contract, tests, resource impact, unsafe justification, license and upstream diff. Update evidence and ADRs with actual work. Use host-native tests for common Rust, C sanitizers for host-compatible logic, fuzz malformed input. New code must pass automated quality gates; see QUALITY_RELEASE.md.

## Warning and regression review

Follow the [host quality checks](QUALITY_RELEASE.md#host-quality-checks).
For narrowing conversions, show the range or register contract before
casting and retain the required volatile access width. Provide prototypes
for externally linked C helpers. Keep side effects out of removable
assertions, including test setup. In C host fixtures use an always-active
check that evaluates its argument once. Test optimized and debug builds.

Keep input validation, error returns and safety interlocks active in every
build. Reserve upstream C `ASSERT` and Rust `debug_assert!` for supplemental
diagnostics. Production C skips the expression under `NDEBUG`. Rust
`assert!` and its equality variants can panic in release too. Use compile-time
checks for fixed layouts. Review reachable panic paths and their handler
before target integration. An assertion does not guarantee a journal entry.

For recoverable conditions return an explicit error, contain the affected
operation and submit a bounded event from normal context. Reserve panic
for broken invariants. In a final no_std image use one terminal panic
handler. Never unwind across C, resume the interrupted operation or call
the normal logger, filesystem or flash driver on the panic stack. Prioritize
the independent safe-output path. Capture the first failure best-effort,
including boot and last known uptime, source basename, line and column.
Use an explicit function label where useful. Exclude payloads, operand
values, build paths and secrets. Review storage, recursion, stack margin,
reset and power-loss behavior before deployment. The [M1 crash probe](../../../mountweazle/probes/diagnostic-volume/crash.rs)
demonstrates volatile capture only.

Python verification tools using `assert` must reject disabled assertions
before doing work, or use explicit errors for the checks.

Reproduce each analyzer finding before changing code. Record the cause,
bounded exception or fix, rerun the affected tool and retain a regression
case. Compare apparent runtime leaks with a minimal control built using
the same compiler. A compiler-wide suppression or disabling a sanitizer
would conceal future regressions. Keep host-only test instrumentation
out of firmware and compare linked images when touching target helpers.
