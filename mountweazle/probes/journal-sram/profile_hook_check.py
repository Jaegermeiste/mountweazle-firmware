# SPDX-License-Identifier: MIT
"""Isolate Thumb IT-state changes with no firmware or memory callback logic."""
import json

import unicorn as uc
from unicorn import arm_const as arm

CODE, RAM = 0x1000, 0x2000
IT_BITS = 0x0600FC00
# movs r0,#0 | it eq (or nop) | ldreq r1,[sp] (or ldr) | bx lr
LOAD = bytes.fromhex("002008bf00997047")
PLAIN = bytes.fromhex("002000bf00997047")


def execute(image, mask=0, *, hit=True):
    cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
    cpu.mem_map(CODE, 4096, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_map(RAM, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    cpu.mem_write(CODE, image)
    cpu.reg_write(arm.UC_ARM_REG_SP, RAM)
    cpu.reg_write(arm.UC_ARM_REG_LR, CODE + len(image) + 1)
    cpu.reg_write(arm.UC_ARM_REG_R1, 1)
    if mask:
        start = RAM if hit else RAM + 4
        cpu.hook_add(mask, lambda *_: None, begin=start, end=start + 3)
    cpu.emu_start(CODE | 1, CODE + len(image), count=16)
    if cpu.reg_read(arm.UC_ARM_REG_PC) != CODE + len(image) or cpu.reg_read(arm.UC_ARM_REG_R1):
        raise RuntimeError("incomplete Thumb load")
    return cpu.reg_read(arm.UC_ARM_REG_XPSR)


def diagnose():
    result = {}
    read, write = uc.UC_HOOK_MEM_READ, uc.UC_HOOK_MEM_WRITE
    for name, image in (("plain", PLAIN), ("conditional", LOAD)):
        control = execute(image)
        if control & IT_BITS:
            raise RuntimeError("unexpected control IT state")
        for mode, mask, hit in (("unrelated", read, False), ("write", write, True),
                                ("read", read, True), ("both", read | write, True)):
            delta = control ^ execute(image, mask, hit=hit)
            result[f"{name}-{mode}"] = dict(matched=not delta, it_changed=bool(delta & IT_BITS),
                                            other_changed=bool(delta & ~IT_BITS))
    return dict(unicorn=uc.__version__, cases=result)


if __name__ == "__main__":
    print(json.dumps(diagnose(), indent=2))
