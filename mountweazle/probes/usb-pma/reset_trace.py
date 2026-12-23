# SPDX-License-Identifier: MIT
"""Decode one offline SRAM observation. No probe access or payload capture."""
import sys

TIMER_MASK = (1 << 24) - 1
WORD_MASK = (1 << 32) - 1
RESET = 1 << 10
TICKS_PER_US = 27
SLOTS = 64


def command(header):
    """CBW bytes 12 through 15, packed little endian. No block address."""
    if not header:
        return "-"
    flags, lun, width, opcode = header.to_bytes(4, "little")
    return f"{opcode:02x}/lun{lun}/len{width}/flags{flags:02x}"


def decode(lines):
    previous = None
    count = 0
    for line in lines:
        fields = line.split()
        if fields[:1] != ["event"]:
            continue
        sequence, timer, heart, setup, floppy, diagnostic, status = (
            int(field, 0) for field in fields[1:]
        )
        count += 1
        if (count > SLOTS or not 1 <= sequence <= WORD_MASK
                or not 0 <= timer <= TIMER_MASK or not 0 <= heart <= WORD_MASK
                or not 0 <= setup <= 0xffff or not 0 <= status <= 0xffffff
                or not status & RESET
                or not all(0 <= header <= WORD_MASK for header in (floppy, diagnostic))):
            raise ValueError("invalid reset observation")
        interval = "first"
        if previous:
            last, start, heartbeat = previous
            if sequence <= last:
                raise ValueError("expected one ordered observation")
            interval = "gap"
            if sequence == last + 1:
                # Extra full SysTick periods cannot be reconstructed.
                ticks = (start - timer) & TIMER_MASK
                turns = (heart - heartbeat) & WORD_MASK
                interval = f"min_us={ticks / TICKS_PER_US:.3f} turns_mod32={turns}"
        previous = sequence, timer, heart
        request = f"{setup & 255:02x}/{setup >> 8:02x}" if setup else "-"
        yield (f"{sequence} {interval} daddr={status >> 16:02x} istr={status & 0xffff:04x} "
               f"setup={request} floppy={command(floppy)} diag={command(diagnostic)}")
    if not count:
        raise ValueError("no reset observations")


if __name__ == "__main__":
    try:
        for observation in decode(sys.stdin):
            print(observation)
    except ValueError as error:
        sys.exit(str(error))
