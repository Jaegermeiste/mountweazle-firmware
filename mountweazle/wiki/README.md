# User guide media

Keep original guide illustrations, screenshots and diagrams in [media](media/).
Use short descriptive filenames. Shared logos and their notices stay in the
[brand kit](../brand/README.txt). The [public wiki](https://github.com/Jaegermeiste/mountweazle-firmware/wiki)
serves copies under `images/` so pages work independently of branch changes.

| Asset | Origin and use |
|---|---|
| [Finding floppy drives in Explorer](media/explorer-floppy-drives.svg) | Original MountWeazle illustration showing Quick access, the navigation tree and the main pane. |
| [Search indexer](media/search-indexer.svg) | Original MountWeazle illustration for Background search and safe eject and the desktop search guide. Project artwork, no third-party assets. |
| [Safe eject](media/safe-eject.svg) | Original MountWeazle decision diagram for both search guides. Illustrative messages, no screenshots or third-party assets. |
| [Internal USB headers](media/hardware-usb.svg) | Original MountWeazle artwork for Hardware setup. Motherboard headers and a USB-C data cable. No third-party assets. |
| [Drive power plugs](media/hardware-power.svg) | Original MountWeazle artwork for Hardware setup. Cable-end views of SP4, LP4 and SATA power. No third-party assets. |
| [Twisted floppy ribbon](media/hardware-ribbon.svg) | Original MountWeazle artwork for Hardware setup. PC drive positions and alternative plugs. No third-party assets. |
| [Connection overview](media/hardware-connections.svg) and [V4.1 board guide](media/hardware-v41-jumper-guide.svg) | Original MountWeazle diagrams for Hardware setup. Checked against the [V4.1 guide](https://github.com/keirf/greaseweazle/wiki/V4.1-Setup) and the lower board in the GW_V41_231112 assembly reference. No upstream image bundled. |
| [Windows format prompt](media/windows-format-prompt.svg) | Original illustrative SVG for Home and “Before you use a disk”. The drive letter and Cancel annotation are examples. No third-party screenshot is bundled. |
| [Initialize Disk](media/windows-initialize-disk.svg) | Original MountWeazle illustration for “Before you use a disk”. [Disk Management guidance](https://learn.microsoft.com/en-us/windows-server/storage/disk-management/initialize-new-disks). |
| [Drive notification](media/windows-drive-warning.svg) and [Scan and fix](media/windows-scan-and-fix.svg) | Original MountWeazle illustrations for “Before you use a disk”. [Repair behavior](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/chkdsk). |
| [Banner](../brand/MountWeazle-Horizontal-Color.svg) and [icon](../brand/MountWeazle-Icon-Color.svg) | Supplied MountWeazle kit for Home and sidebar. Retain the [Barlow notice](../brand/Barlow-OFL.txt). |

Use a labelled illustration when a prompt, setting or unfamiliar control is easy to misread. Pair it with a plain-language action, useful alt text and any exceptions. Reuse one asset wherever the same advice appears.

For every addition, record the source, usage rights and intended page here.
Use original or redistribution-cleared assets, remove personal details and
metadata, and include descriptive alt text. Distinguish illustrations from
actual device observations. Keep unlicensed references outside both repositories.

Register each published copy under `media` in
[wiki-review.json](../../docs/mountweazle/engineering/wiki-review.json).
Copy the original without conversion, check the rendered page, then follow
[the guide review procedure](../../docs/mountweazle/engineering/PROJECT_TRACKING.md#checking-for-drift).
