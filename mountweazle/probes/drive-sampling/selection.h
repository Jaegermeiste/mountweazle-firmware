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
    return MODE_A == output_a && MODE_B == output_b && selection_clock_ready();
}

static void deselect(void)
{
    SET_A = select_a;
    SET_B = select_b;
    __asm__ volatile("dsb" ::: "memory");
}

static int configure_selects(void)
{
    // Preload both latches high before changing either pin to output.
    deselect();
    if (!clock_ok() || !select_levels(0, PORT_A & idle_a, PORT_B))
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
static void advance_selects(uint32_t next)
{
    if (next == assert_a)
        SET_A = select_a << 16;
    else if (next == release_a)
        SET_A = select_a;
    else if (next == assert_b)
        SET_B = select_b << 16;
    else if (next == release_b)
        SET_B = select_b;
}
