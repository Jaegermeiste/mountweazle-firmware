# SPDX-License-Identifier: MIT
"""Replay stock GET_INFO without mapping any controller peripherals or serial ports."""
import struct

import unicorn as uc
from unicorn import arm_const as arm

FLASH = 0x08004000
RAM = 0x20000000
GET_INFO = b"\x00\x03\x00"


def verify(app, symbols):
    # Run the stock command parser and response code. Substitute only the
    # packet boundary and hardware helpers. No Mount console is linked here.
    cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
    cpu.mem_map(FLASH, 128 * 1024, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_map(RAM, 224 * 1024, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    cpu.mem_write(FLASH, (app / "target.bin").read_bytes())
    data = cpu.mem_read(symbols["_ldat"], symbols["_edat"] - symbols["_sdat"])
    cpu.mem_write(symbols["_sdat"], bytes(data))

    # Model the fields populated by board and floppy initialization for
    # V4.1. Keep static firmware fields and response padding under test.
    version = bytes(cpu.mem_read(symbols[name], 1)[0] for name in ("fw_major", "fw_minor"))
    assert version == bytes([1, 8])
    cpu.mem_write(symbols["gw_info"], version)
    cpu.mem_write(symbols["gw_info"] + 9, bytes([2]))
    cpu.mem_write(symbols["gw_info"] + 16, struct.pack("<H", 128))
    cpu.mem_write(symbols["U_BUF_SZ"], struct.pack("<I", 128 * 1024))
    pending = []
    replies = []
    hooks = {symbols[name]: name for name in (
        "time_now", "act_led", "floppy_flux_end", "ep_rx_ready",
        "ep_tx_ready", "usb_read", "usb_write",
    )}

    def intercept(machine, address, size, user):
        name = hooks.get(address)
        if name is None:
            return
        endpoint = machine.reg_read(arm.UC_ARM_REG_R0)
        pointer = machine.reg_read(arm.UC_ARM_REG_R1)
        count = machine.reg_read(arm.UC_ARM_REG_R2)
        result = 0
        if name == "ep_rx_ready":
            assert endpoint == 2
            result = len(pending[0]) if pending else 0xffffffff
        elif name == "ep_tx_ready":
            assert endpoint == 3
            result = 1
        elif name == "usb_read":
            assert endpoint == 2 and len(pending) == 1 and count == len(pending[0])
            machine.mem_write(pointer, pending.pop())
        elif name == "usb_write":
            assert endpoint == 3 and count == 34
            replies.append(bytes(machine.mem_read(pointer, count)))
        machine.reg_write(arm.UC_ARM_REG_R0, result)
        machine.reg_write(arm.UC_ARM_REG_PC, machine.reg_read(arm.UC_ARM_REG_LR))

    cpu.hook_add(uc.UC_HOOK_CODE, intercept)

    def call(name):
        top = symbols["_thread_stacktop"]
        cpu.reg_write(arm.UC_ARM_REG_SP, top)
        cpu.reg_write(arm.UC_ARM_REG_LR, FLASH | 1)
        cpu.emu_start(symbols[name] | 1, FLASH, count=10000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == FLASH
        assert cpu.reg_read(arm.UC_ARM_REG_SP) == top
        assert not pending

    call("floppy_configure")
    pending.append(GET_INFO[:2])
    call("floppy_process")
    assert not replies
    call("floppy_configure")  # Discard the previous session's partial command.
    expected = b"\0\0" + struct.pack("<4BI4B3H14x", 1, 8, 1, 22, 72000000, 4, 2, 0, 0, 0, 0, 128)
    for cut in range(3):
        for packet in (GET_INFO[:cut], GET_INFO[cut:]):
            if packet:
                assert not replies
                pending.append(packet)
                call("floppy_process")
        assert replies == [expected]
        response = replies.pop()
        call("floppy_process")
        assert not replies
    print("Stock Flux GET_INFO:", response.hex())
