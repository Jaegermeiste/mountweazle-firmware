# Coding standard and contributor policy

Normative principles: readable, maintainable, defensive and deterministic code; safe Rust for new high-level logic; preserve upstream C conventions in inherited files. Inspired by Clean Code, CERT C, BARR-C, JPL Power of Ten and Design by Contract; no claim of certification or formal MISRA compliance.

## Readability

Use named compile-time constants for hardware limits, memory regions, endpoint addresses and repeated format sizes. Derive related bounds from the owning definition. Prefer Rust `const` or scoped C constants and macros over mutable globals. Keep independent golden wire bytes and boundary values in tests where deriving them from the implementation would hide a regression.

Use descriptive intention-revealing snake_case, subsystem-prefixed C API names, explicit units (`motor_start_timeout_ms`, `step_interval_us`, `target_cylinder`, `spindle_rpm_x100`, `host_bytes_written`). Short names only in obvious local scope. Avoid Hungarian notation except established upstream style, cryptic flags, magic constants and unexplained abbreviations. Use named constants for protocol/physical values, cite spec or measured reason. Prefer explicit enums/state transitions over mutually inconsistent booleans. Separate command validation, block mapping, codec, flux and logging responsibilities; dependency directions clear. Avoid gratuitous abstraction, duplicate logic, premature optimization and speculative features. DRY/KISS/YAGNI pragmatically. Optimize only with measured CPU, memory or latency evidence; document trade-offs and verify regression.

Soft review triggers for new code (not automatic rejection): about 50 executable lines/function, cyclomatic complexity >10, nesting >3 levels, >5–6 parameters, 100-character line guideline. Justify where complete state machine is clearer than forced fragmentation. Use clang-format/rustfmt on new code only; do not reformat inherited code wholesale.

### Appropriate use of whitespace

Leave one blank line between functions, methods, tests, types, enums,
traits and implementation blocks. Put the break before the next item's
documentation and attributes. Keep related rows together. Use blank
lines within a function to separate steps such as validation, transfer
and acknowledgement.

In Rust, separate a multiline control step from the preceding and following
statements at the same nesting level. This includes loops, `if` and `match`
expressions, including those that supply a local value. Leave one blank line
between match arms when either spans multiple lines. Keep consecutive short
arms together. Separate a final expression such as `Ok(())` from a preceding
block. Keep consecutive closing braces together and keep `else` attached.
Place the break before comments or attributes introducing the next step.
Adjacent guards can still share comparison columns across that single break.

Use spaces for columns so a monospaced display needs no particular tab
width. Align adjacent local and global declarations, including visibility,
keywords, mutability, names, type separators, types and assignment signs.
Keep absent fields empty. Right-align comparable decimal literals and
start expressions in a common column. Apply the same principle to enum
values, table fields and simple comparisons in flat conditions.
Within one flat condition, align comparison operators across all terms
that fit the line budget. Reserve the padding cap for independent guards.

Treat a run of similar statements as a table when comparing the rows is
useful. Align the colons in struct definitions, initializers and multiline
parameter lists, including const generics on types, impls and functions.
Align assignment operators, match arrows, simple guard
comparisons and corresponding arguments in repeated calls. Keep each
nested block independent. In multiline opcode patterns, reserve two spaces
for an absent leading pipe and space so all names start in the same
column. Use three-digit hexadecimal event IDs such as `0x001`.
Align Rust constants, statics and type aliases together within one scope
across blank lines and line comments, including Rustdoc. Keep the type
annotation column empty on aliases and leave comments in place. If a
value wraps after the assignment sign, align the declaration header
and indent the expression one level on the following line. Align decimal values within each
uninterrupted subgroup.
For local variables and statements, a blank line starts a new group.
In lookup tables and test vectors, align adjacent tuples or arrays with
the same number of fields. Keep commas next to their values. Right-align
numeric columns and preserve spaces inside strings and byte literals.
For variable-length USB descriptors, compare rows of the same descriptor
type and retain wire order. In C, align object-like macro values and member
names after their types. Keep function-like macros separate. Keep comments beside the rows they explain.

```rust
    const UNIT : u8    =    1;
pub const LIMIT: usize = 3127;

struct Window {
    start_us  : u64,
    seen      : u32,
    suppressed: u32,
}

let mut count = 0;
let     limit = LIMIT;

if     series      != AT32F403A_SERIES
    || density_kib != DENSITY_KIB
    || !rings_fit(critical, routine)
{
    return None;
}
```

Use small logical groups. Preserve evaluation order, short-circuiting,
nesting and string contents. Leave complex patterns, mixed boolean
chains and wrapped continuations to the formatter. Keep a manual
`#[rustfmt::skip]` limited to a data table or enum that needs it.

For a wrapped Rust call on the right of a local declaration or assignment,
use the start of the expression as the parent column. Indent chained methods
and arguments four spaces farther and align the closing parenthesis with the
call. If the group becomes too wide, move the expression below `=` first.
Retain rustfmt indentation when even that would exceed the width budget
or moving the block could alter a multiline literal or comment.

For multiline Rust and C enums, align explicit names and equals signs in
one table. Right-align decimal and hexadecimal literals in separate runs,
keep commas attached and align trailing comments. An implicit or compound
variant ends the group. Leave single-line enums alone. Keep attributes and
ordinary comments in place.

In Rust, reserve the width of `// UNUSED: ` when any row in the group is a
commented numeric variant. Only a standalone `// UNUSED: Name = number,`
inside an enum participates. Preserve the marker, names, numbers, trailing
notes and reserved ranges. Never activate an unused entry. The marker occupies
its own column.

```rust
#[rustfmt::skip]
enum Key {
               Valid  =  1, // present
    // UNUSED: Longer = 23, // inactive
    // UNUSED: 24-25 reserved
}
```

`#[rustfmt::skip]` disables rustfmt normalization for that item. The project
formatter still checks its columns. Keep the enum code within 100 columns.
A long registry note may extend past that guideline. An overwide code row
requires review before the formatter can write the table.

Use spaces for column padding. Reserve a position for unary operators
when a group mixes forms such as `!layout` and `layout`. Right-align signed
numbers. For related method calls on one receiver with matching arity,
align the opening parentheses. When a repeated method operates on different
slices of one buffer, align the dots. A single intervening local declaration
can supply a derived value such as a checksum.

```rust
port.read (x);
port.write(y);

out[..4]  .copy_from_slice(b"MWBK");
out[4..6] .copy_from_slice(&version);
out[6..12].copy_from_slice(data);
```

Run the formatter from the repository root. Create the isolated environment
once on Linux x86-64 (CPython 3.11–3.14). Reuse it until the pins change.

```bash
env_dir="$PWD/docs/mountweazle/.session/format-env"
bash .github/ci/python.sh "$env_dir" format
export MW_FORMAT_PYTHON="$env_dir/bin/python"
"$MW_FORMAT_PYTHON" -B mountweazle/quality/readability.py --write
"$MW_FORMAT_PYTHON" -B mountweazle/quality/test_readability.py
"$MW_FORMAT_PYTHON" -B mountweazle/quality/readability.py
```

Pinned stable rustfmt normalizes Rust first. Running plain `cargo fmt`
afterward removes the padding. Tree-sitter identifies Rust and C syntax
and scope. The layout pass groups related rows, identifies their columns
and pads them within the 100-character guideline. Keep unlike operations
separate. Review long rows and correct reported missing blank lines manually.
Retain clang-format for the M0 proof and C quality harness. Preserve
inherited upstream formatting.

Host CI checks two independent properties. For **conformance**, use an
explicit expected layout or measure actual columns independently of the
renderer. Include a deliberately misaligned example that must be repaired
and a case the rule must leave untouched. Test hand-maintained table
layouts directly, including skipped tables and macro rows. For
**idempotence**, format the result again and require byte-identical output.
A formatter that does nothing can pass the second test alone. Run both
checks when adding or changing a rule.

The check without `--write` also detects changes needed in tracked source.
The formatter checks syntax
trees, tokens, literals, comments and repeatability before writing pending
edits. Review any requested token changes separately. Inspect the diff and
run the affected tests because whitespace can influence source locations
and macro output. The pinned MIT-licensed parsers are host tools only.

Review comments alongside names. Explain why an operation is ordered,
which caller owns the buffer, what invalidates a callback and what
survives an error or reset where relevant. Avoid narrating each statement.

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

## Stack and memory

- Budget the maximum simultaneously live frames. Include caller frames,
  register spills, temporaries, copies, interrupt entry and nested handlers.
  Review the optimized target assembly when source-level size is misleading.
- Prefer references into caller-owned storage for large objects and slices
  for buffers. Use generation-checked handles for asynchronous ownership.
  Pass small independent values directly. Prefer constructing large objects
  in their final location. Verify generated copies and stack cost before
  introducing extra pointers, unsafe initialization or lifetime complexity.
- Prefer iteration. Existing owner review for recursion applies even for a
  tree. Bound depth independently of input, enforce the bound before descent,
  test the maximum and one beyond, and measure the full chain. Include
  indirect callbacks. No reliance on tail-call optimization.
- Revoke disposable session state at its ownership boundary. Metadata-only
  reset is appropriate only when readers are count-bounded and new writes
  precede exposure. It is neither secure erasure nor a journal commit.
- Keep guard checks active in optimized Mount builds. Paint only unused
  regions before stack use. Keep failure reporting bounded and terminal.
  Routine memory telemetry must be bounded, opt-in and volatile. Do not
  format or persist it from an interrupt or a transfer completion.
