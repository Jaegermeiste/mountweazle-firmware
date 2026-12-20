// SPDX-License-Identifier: MIT
#include "adapter.h"
#include "../../quality/check.h"

// Apply endpoint-register toggle and clear-on-zero semantics between samples.
static unsigned endpoint_after(unsigned old, unsigned command)
{
    return (command & 0x070f) | ((old ^ command) & 0x7070)
        | (old & command & 0x8080);
}

static void pma_register_path(void)
{
    uint32_t istr=0x0400, endpoint=0xffff, address=19, table=16, pma[128];
    const struct ep0_registers regs={&istr,&endpoint,&address,&table,pma};
    struct journal_clock clock={.last_tick=100,.remaining_ticks=3};
    struct ep0_control ep={0};
    unsigned i,old;
    for (i=0;i<128;i++) pma[i]=0xabababab;
    MW_CHECK(mw_ep0_poll_registers(&regs,&clock,&ep,99,true));
    MW_CHECK(table==0 && address==0x80 && pma[0]==64 && pma[2]==128 && pma[3]==0x8400);
    MW_CHECK(endpoint_after(0xffff,endpoint)==0x3220);
    istr=0; endpoint=0xa880; pma[3]=8;
    pma[64]=0x0680; pma[65]=0x0200; pma[66]=0; pma[67]=9;
    MW_CHECK(mw_ep0_poll_registers(&regs,&clock,&ep,98,true));
    MW_CHECK(pma[1]==9 && pma[32]==0x0209 && pma[33]==98 && pma[36]==250);
    MW_CHECK(pma[37]==0xabababab && pma[63]==0xabababab && pma[68]==0xabababab);
    // Complete final IN and coalesced OUT status. Timer expires while busy.
    endpoint=0xa0a0;pma[3]=0;
    MW_CHECK(mw_ep0_poll_registers(&regs,&clock,&ep,97,true));
    MW_CHECK(ep.phase==0 && clock.expired);
    endpoint=0xa800;pma[3]=8;pma[64]=0x0500;pma[65]=27;pma[67]=0;
    mw_ep0_poll_registers(&regs,&clock,&ep,96,true);
    MW_CHECK(address==0x80 && pma[1]==0);
    old=endpoint=0x3280; pma[3]=0x8407;
    MW_CHECK(!mw_ep0_poll_registers(&regs,&clock,&ep,95,false));
    MW_CHECK(address==(0x80|27) && pma[3]==0x8407 && clock.expired);
    MW_CHECK((endpoint_after(old,endpoint)&0x3000)==0x3000);
    // USB serial is served from RAM even when the flash controller is busy.
    for (unsigned j=0; j<MW_SERIAL_CHARS; j++) ep.serial[j]='A';
    endpoint=0xa800; pma[3]=8; pma[64]=0x0680; pma[65]=0x0303;
    pma[66]=0x0409; pma[67]=255;
    MW_CHECK(mw_ep0_poll_registers(&regs,&clock,&ep,94,true));
    MW_CHECK(pma[1]==50 && pma[32]==0x0332);
    for (unsigned j=0; j<MW_SERIAL_CHARS; j++) MW_CHECK(pma[33+j]=='A');
    MW_CHECK(pma[57]==0xabababab);
    // Bad setup length: cannot fetch stale request or dispatch its contents.
    endpoint=0xa800;pma[3]=3;
    mw_ep0_poll_registers(&regs,&clock,&ep,94,false);
    MW_CHECK((endpoint_after(0xa800,endpoint)&0x3030)==0x1010);
}

int main(void)
{
    struct journal_clock clock = { .last_tick = 1, .remaining_ticks = 4 };
    struct ep0_control ep = {0};
    struct ep0_reply out;
    struct ep0_event event = { .setup = true, .kind_request = 0x0680,
                               .value = 0x0200, .length = 255 };
    MW_CHECK(mw_window_step(&clock, &ep, &event, &out, 0, true));
    MW_CHECK(out.length == 64 && out.packet[0] == 9 && out.packet[2] == 98);
    event = (struct ep0_event){ .in_complete = true };
    MW_CHECK(mw_window_step(&clock, &ep, &event, &out, 0xffffff, true));
    MW_CHECK(out.length == 34);
    event = (struct ep0_event){ .setup = true, .in_complete = true,
                                .kind_request = 0x0500, .value = 42 };
    MW_CHECK(mw_window_step(&clock, &ep, &event, &out, 0xfffffe, true));
    MW_CHECK(out.address == -1 && out.length == 0 && !clock.expired);
    event.bus_reset = true;
    MW_CHECK(mw_window_step(&clock, &ep, &event, &out, 0xfffffd, true));
    MW_CHECK(out.address == 0 && out.length == -1 && clock.expired);
    event = (struct ep0_event){ .in_complete = true };
    MW_CHECK(!mw_window_step(&clock, &ep, &event, &out, 0xfffffc, false));
    MW_CHECK(out.address == -1 && out.length == -1 && clock.expired);
    event = (struct ep0_event){ .setup = true, .kind_request = 0x0680,
                               .value = 0x0200, .length = 9 };
    mw_window_step(&clock, &ep, &event, &out, 0xfffffb, false);
    MW_CHECK(out.length == 9);
    event = (struct ep0_event){ .in_complete = true, .status_out = true };
    mw_window_step(&clock, &ep, &event, &out, 0xfffffa, false);
    MW_CHECK(ep.phase == 0 && out.length == -1 && clock.expired);
    /* Independent synthetic serial survives a bus reset while flash is busy. */
    static const uint8_t serial[] = "8B0A6328E4B8B86464B7C9C5";
    for (unsigned i=0; i<MW_SERIAL_CHARS; i++) ep.serial[i]=serial[i];
    event = (struct ep0_event){ .bus_reset=true };
    mw_window_step(&clock, &ep, &event, &out, 1, true);
    event = (struct ep0_event){ .setup=true, .kind_request=0x0680,
                                .value=0x0303, .index=0x0409, .length=255 };
    mw_window_step(&clock, &ep, &event, &out, 0, true);
    MW_CHECK(out.length==50 && out.packet[0]==50 && out.packet[1]==3);
    for (unsigned i=0; i<MW_SERIAL_CHARS; i++) {
        MW_CHECK(out.packet[2+i*2]==serial[i] && !out.packet[3+i*2]);
    }
    pma_register_path();
    return 0;
}
