# References and provenance

Requirements source: owner-approved MountWeazle design discussions through 2026-12-10, consolidated in DECISIONS.md. User-reported hardware baseline in HARDWARE.md. External pointers below guide verification; not a claim every specification was audited at pinned commit. Public repo, release notes, board/recovery docs and USB-IF BOT library were located during package creation. Other pointers are reference targets for Codex to verify. Cite exact section/revision/SHA in implementation ADRs and tests. Do not copy proprietary standards or third-party code without license review.

- Firmware upstream: https://github.com/keirf/greaseweazle-firmware ; releases https://github.com/keirf/greaseweazle-firmware/releases ; release notes https://github.com/keirf/greaseweazle-firmware/blob/master/RELEASE_NOTES ; source https://github.com/keirf/greaseweazle-firmware/blob/master/src/floppy.c . Pin actual commit before relying on line references.
- Official host tools: https://github.com/keirf/greaseweazle ; releases https://github.com/keirf/greaseweazle/releases .
- GW V4.1: https://github.com/keirf/greaseweazle/wiki/V4.1-Setup ; build https://github.com/keirf/greaseweazle/wiki/Building-Firmware ; recovery https://github.com/keirf/greaseweazle/wiki/Firmware-Update ; programming https://github.com/keirf/greaseweazle/wiki/Firmware-Programming .
- USB-IF BOT 1.0: https://www.usb.org/document-library/mass-storage-bulk-only-10 ; USB mass storage UFI command specification: https://www.usb.org/sites/default/files/usbmass-ufi10.pdf ; USB-IF document library https://www.usb.org/documents . Verify class/subclass/protocol definitions, CBI and UFI command requirements. SCSI SPC/SBC and removable block commands: https://www.t10.org/ (select applicable publicly accessible draft/version; record section). Historical Microsoft sample behavior is not verified Windows 11 support.
- Windows storage/USB driver documentation: https://learn.microsoft.com/en-us/windows-hardware/drivers/ ; search USBSTOR identifiers, floppy class, IOCTL_DISK_FORMAT_TRACKS, GPT basic data attributes and removable-media sense behavior. Windows driver samples https://github.com/microsoft/Windows-driver-samples (verify archived sfloppy sample provenance before use). FAT specification/UEFI GPT references to acquire/verify locally; do not assume mode page or capacity support from old docs alone.
- Artery MCU documentation https://www.arterytek.com/ ; obtain exact AT32F403A datasheet/reference manual and board schematic. Obtain the revision-specific TEAC FD-505 manual and verify model limitations before writes. Collect FD-05PU details only if used for optional comparison.
- Rust target and embedded guidance: https://doc.rust-lang.org/rustc/platform-support/thumbv7em-none-eabi.html ; https://docs.rust-embedded.org/book/ ; https://rustup.rs/ ; https://doc.rust-lang.org/nomicon/ffi.html ; https://rust-fuzz.github.io/book/ .
- CERT C https://wiki.sei.cmu.edu/confluence/display/c/SEI+CERT+C+Coding+Standard ; BARR-C https://barrgroup.com/embedded-systems/books/embedded-c-coding-standard ; JPL Power of Ten (Gerard J. Holzmann, IEEE Computer 2006, “The Power of Ten—Rules for Developing Safety Critical Code”); use as inspiration, not certification.
- WSL https://learn.microsoft.com/en-us/windows/wsl/install ; USB passthrough https://learn.microsoft.com/en-us/windows/wsl/connect-usb ; Codex https://developers.openai.com/codex/cli/ ; VS Code https://code.visualstudio.com/ ; Wireshark https://www.wireshark.org/download.html ; USBPcap https://desowin.org/usbpcap/ ; UsbTreeView https://www.uwe-sieber.de/usbtreeview_e.html .
- Name clearance not formal: https://tmsearch.uspto.gov/ ; https://branddb.wipo.int/ ; https://lookup.icann.org/ .

## Pinned engineering library

The [manifest](engineering/reference-manifest.json) lists the publisher, revision, sections, retrieval date (UTC), SHA-256, access and redistribution disposition for each artifact. Run `python3 docs/mountweazle/engineering/reference_cache.py --fetch` from the root to populate missing pinned files under the ignored `docs/mountweazle/.references/` directory. Omit the flag for offline verification, or append manifest filenames to select a subset. The script reports unavailable entries separately and fails on missing or mismatched pinned files. Review changed publisher bytes as a new revision. Keep older pins with evidence that cites them. Treat HTML access forms as missing documents. Confirm exact part, die revision, board revision and drive suffix before transferring any limit to hardware.

The current inventory has 29 verified artifacts. Artery supplies the F403A datasheet, RM 2.06, current and historical errata, IRQ FAQ and firmware library with USB examples. The V4.1 design ZIP contains the schematic and assembly BOM. Arm supplies DUI 0553B. USB-IF supplies USB 2.0 with the IAD ECN, BOT, UFI and CDC/PSTN ACM. Two Microsoft snapshots cover composite and inbox class drivers. Ecma-125/147 cover MFM recording, and a TEAC-authored FD-505-000 scan from Bitsavers covers the drive interface. The exact installed mechanism suffix and a TEAC publisher-hosted copy remain unconfirmed. See the SCSI access record below.

## SCSI and host evidence

As reviewed 2026-12-20 UTC, the [T10 catalog](https://www.t10.org/drafts.htm)
identifies SPC-6 (INCITS 566-2025) and SBC-5 (INCITS 571-2025) as the
published targets. Their final committee drafts are restricted. The SPC-7
r05 and SBC-6 r02 links returned guest forms. No registration or agreement
was submitted. Keep SPC-5 and SBC-4 as historical entries. None of these
six texts has been inspected. Record the edition actually used if obtained.

The twelve additional pins are five public T10 indexes, Microsoft's
USBSTOR identifier documentation, Linux USB storage protocol and transport
sources, the sg_modes and sdparm manuals, upstream Greaseweazle usb.py
and Jamie Craig's msc.c. The utility publisher web server failed TLS
certificate verification during retrieval. The maintainers' revision-pinned
manuals were available over verified HTTPS. Local snapshots remain ignored.
Do not execute cached source or import it into firmware.

Use the [T10 registry](https://www.t10.org/lists/1spc-lst.htm) for numeric
cross-checks. The opcode table dates to 2015 and its direct access column
references SBC-4. The sense-key table dates to 2012 and the ASC/ASCQ table
to 2024. Preserve each snapshot's scope. Look up commands by device family
and subclass because multiple commands share an opcode. Microsoft's
[identifier table](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/identifiers-generated-by-usbstor-sys)
allows both GenDisk and GenSFloppy. Only a capture on the target host
establishes actual binding.

## Revision review

Run `python3 -B docs/mountweazle/engineering/reference_review.py` for
a read-only comparison of the five public T10 pages. The [workflow](../../.github/workflows/reference-watch.yml)
runs monthly once on the default branch and supports manual dispatch.
An error or changed response requires inspection. A changed index may
describe an unrelated publication. Review the relevant rows, identify
the new revision, compare affected commands, update the evidence and
rerun the affected tests before adopting a new pin. Preserve historical
pins under revision-specific filenames when evidence depends on them.
The check never replaces a pin or submits guest forms. For other publishers
check current catalog entries, errata, source paths and release tags during
milestone review and before relying on a changed dependency. A hash match
only establishes the identity of the cached bytes.
