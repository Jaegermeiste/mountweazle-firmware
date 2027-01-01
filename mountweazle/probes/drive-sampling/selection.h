// SPDX-License-Identifier: MIT
// Private Thumb simulation only. No command input and no live image pin.
#ifndef MW_RESET_REPLAY
#error "Select replay requires the checked reset profile"
#endif

#define MODE_A  REG(0x40010800)
#define MODE_B  REG(0x40010c04)
#define LATCH_A REG(0x4001080c)
#define LATCH_B REG(0x40010c0c)
#define SET_A   REG(0x40010810)
#define SET_B   REG(0x40010c10)

enum {
    select_a  = 1u << 4,
    select_b  = 1u << 9,
    floating  = 0x44444444u,
    output_a  = 0x44424444u, // PA4 only, stock push-pull mode
    output_b  = 0x44444424u, // PB9 only
    assert_a  =  32,
    release_a =  96,
    assert_b  = 128,
    release_b = 192,
};

int selection_clock_ready(void);

static int select_levels(uint32_t index, uint32_t port_a, uint32_t port_b)
{
    uint32_t low_a = index >= assert_a && index < release_a ? select_a : 0;
    uint32_t low_b = index >= assert_b && index < release_b ? select_b : 0;

    return port_a == (idle_a ^ low_a) && (port_b & idle_b) == (idle_b ^ low_b)
        && (LATCH_A & select_a) == (select_a ^ low_a)
        && (LATCH_B & select_b) == (select_b ^ low_b);
}

static int select_modes(void)
{
    return MODE_A == output_a && MODE_B == output_b && selection_clock_ready()
        && watchdog_ready();
}

static void deselect(void)
{
    SET_A = select_a;
    SET_B = select_b;
    __asm__ volatile("dsb" ::: "memory");
}

#ifdef MW_CLOCK_LOSS_REPLAY
int arm_clock_monitor(void);
#endif

static int configure_selects(void)
{
#ifdef MW_CLOCK_LOSS_REPLAY
    if (!watchdog_ready() || !arm_clock_monitor())
        return 0;
#endif
    // Preload both latches high before changing either pin to output.
    deselect();
    if (!clock_ok() || !watchdog_ready() || !select_levels(0, PORT_A & idle_a, PORT_B))
        return 0;
    MODE_A = output_a;
    if (MODE_A != output_a || MODE_B != floating)
        return 0;
    MODE_B = output_b;
    return select_modes() && select_levels(0, PORT_A & idle_a, PORT_B);
}

static int release_selects(void)
{
    deselect();
    int released = select_levels(0, PORT_A & idle_a, PORT_B);

    // Only undo a configuration we installed. Leave unrelated fields alone.
    if (MODE_A == output_a)
        MODE_A = floating;
    if (MODE_B == output_b)
        MODE_B = floating;
    return released && clock_ok() && select_levels(0, PORT_A & idle_a, PORT_B);
}

// Change the selection only after completing the preceding observation.
// A late, torn or contradictory observation cannot advance the sequence.
static int advance_selects(uint32_t next, uint32_t start, uint32_t due, uint32_t *command)
{
    if (next != assert_a && next != release_a && next != assert_b && next != release_b)
        return 1;

    // Never catch up a late assertion. The caller releases both on timeout.
    uint32_t issued = CYCLES - start;
    if (issued < due || issued >= due + period)
        return 0;

    if (next == assert_a)
        SET_A = select_a << 16;
    else if (next == release_a)
        SET_A = select_a;
    else if (next == assert_b)
        SET_B = select_b << 16;
    else
        SET_B = select_b;

    *command = issued / cycles_us;
    return 1;
}

_Static_assert(interrupted == 10, "shutdown status encoding");

// Entered only by exception. Do not trust the interrupted stack, return
// address, counter or mailbox. Use only the two atomic set bits. Re-entry
// (for example NMI during HardFault) repeats the same inactive requests.
// If execution or the GPIO bus stops, software cannot guarantee release.
__attribute__((naked, noreturn)) static void shutdown_selects(void)
{
    __asm__ volatile(
        "movw r0, #0x0810\n"
        "movt r0, #0x4001\n"   // GPIOA SCR
        "movs r1, #16\n"
        "str r1, [r0]\n"        // PA4
        "mov.w r1, #512\n"
        "str.w r1, [r0, #1024]\n" // GPIOB SCR, PB9
        "dsb\n"
        "movw r0, #0x6000\n"
        "movt r0, #0x2002\n"   // report.state
        "movs r1, #10\n"       // interrupted
        "str r1, [r0]\n"
        "dsb\n");
#ifdef MW_CLOCK_LOSS_REPLAY
    __asm__ volatile(
        // Only after both release stores and report invalidation. Preserve
        // interrupt enables and acknowledge CFDF alone, never other flags.
        "movw r0, #0x1008\n"
        "movt r0, #0x4002\n"
        "ldr r1, [r0]\n");
#ifdef MW_NMI_PIN
    __asm__ volatile(
        // Both releases and invalidation are complete. Use the last
        // two unused record slots. Store the exception number last.
        "movw r2, #0x6808\n"
        "movt r2, #0x2002\n"
        "str r1, [r2, #8]\n"
        "movw r3, #0x0808\n"
        "movt r3, #0x4001\n"
        "ldr r0, [r3]\n"
        "str r0, [r2]\n"
        "ldr.w r0, [r3, #1024]\n"
        "str r0, [r2, #4]\n"
        "mrs r0, ipsr\n"
        "str r0, [r2, #12]\n"
        "dsb\n"
        "movw r0, #0x1008\n"
        "movt r0, #0x4002\n");
#endif
    __asm__ volatile(
        "tst r1, #128\n"
        "beq 1f\n"
        "and r1, r1, #0x1f00\n"
        "orr r1, r1, #0x800000\n"
        "str r1, [r0]\n"
        "dsb\n"
        "1:\n");
#endif
    __asm__ volatile("2: b 2b\n");
}
