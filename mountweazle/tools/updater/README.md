# Offline MountWeazle updater

This prototype packages and rehearses application updates in memory. It has
no device selector, serial port, bootloader entry or live update command.
Use the separately installed Greaseweazle Python package and crcmod. Tested
with Ubuntu's Greaseweazle 1.23+dfsg using the system Python. No upstream
library code is bundled. The adapter calls the installed library's
`usb.Unit.update_main_firmware` and private `_send_cmd` on a memory port.
Repeat the tests after any library change.

From this directory, run the self-contained rehearsal and tests.

```sh
/usr/bin/python3 -B mw_update.py self-test
/usr/bin/python3 -B test_mw_update.py -v
```

For an offline application BIN linked at 0x08004000, choose a new output
path. Supply the full lowercase package SHA-256 from an independently
trusted record to both checks. The digest printed by pack identifies the
output. It cannot establish publisher authenticity.

```sh
/usr/bin/python3 -B mw_update.py pack app.bin candidate.mwu --version 1.8-mw.1-dev
/usr/bin/python3 -B mw_update.py inspect candidate.mwu --sha256 "$EXPECTED_SHA256"
/usr/bin/python3 -B mw_update.py simulate candidate.mwu --sha256 "$EXPECTED_SHA256"
```

## Proposed MWU1 format

The little-endian header uses Python struct `<4sBB16sIIIII32s32s`. Fields
in order are MWU1 magic, model 4, submodel 2, zero-padded AT32F403ACCT7,
flash bytes, application address, erase page bytes, persistence address,
32-bit transferred length, zero-padded ASCII product version and raw
SHA-256 of the transfer. The transfer contains the aligned BIN and eight
footer bytes. The footer is GW, upstream major and minor bytes, model
as little-endian u16 and CRC-CCITT-FALSE over all preceding transfer bytes
as big-endian u16. Only the transfer reaches the simulated library call.
The outer label preserves the MountWeazle revision independently of 1.8.
Stock GWUP tooling cannot consume MWU1.

The model assumes V4.1, 256 KiB flash, a 16 KiB loader, 128 KiB maximum
application, a 2 KiB footer/erase guard, 110 KiB protected persistence and
224 KiB SRAM. It checks vectors, lengths and hashes, rejects unexpected
writes or responses, compares the simulated readback and checks unaffected
bytes. Failures end the attempt without retry. A failed output write may
leave a partial file. Inspect before using it and choose a fresh path.
The model has no independent means to identify silicon, prove a compatible
loader, verify layout migration, authenticate a release or recover from
power loss. Never infer successful flash or physical rollback from it.
Retain stock recovery tools and the [backup policy](../../../docs/mountweazle/engineering/FLASH_UPDATE_ENVELOPE.md).
