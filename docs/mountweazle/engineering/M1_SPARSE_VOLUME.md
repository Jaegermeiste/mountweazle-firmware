# M1 · Sparse diagnostic staging and volume icons

2026-12-21 · #26 · EXP-07 · T-DIAG-03/04 · ADR-011 · MW-SEC-01.
Investigation against 3d2a903. No release, firmware or approved policy change.
The [earlier Windows trials](M1_OS_METADATA.md) left only two free
clusters after indexing, sometimes none after Recycle Bin creation.

## Geometry and RAM proposal

Retain the sparse 4 MiB disk and GPT start at LBA 2048. Extend the FAT12
partition from 26 to 42 sectors before optional static files. Keep a
512-byte cluster, one FAT sector and one 16-entry root. Both GPT tables,
headers and the BPB length change. Existing report extents stay put.

| Partition sectors | Handling |
|---|---|
| 0, 3–7, 16–25 | Generate boot and protected content |
| 1–2 | Shadow FAT and root, validate before use |
| 8–15, 26–41 | Back all 24 writable data sectors, allocate on first difference |
| 42 onward | Generate optional branded assets, never stage writes |

Reserve capacity for every allowed sector even if initially untouched.
A dense slot per writable address plus a 26-bit dirty map bounds lookup
and avoids allocation failure. Budget 13,312 bytes per full overlay,
26,624 for two, plus maps, validation workspace and ownership state.
Compared with the current ten-sector overlay this adds 8,192 bytes per
copy. Two consume 40.6% of 64 KiB before other arena clients. This is
payload arithmetic, not a linked or measured SRAM fit. Untouched sectors
come from a stable generated snapshot. Clear dirty state before reuse.

Propose three logical quotas of eight clusters each for settings, editor
scratch and disposable OS metadata. Classify by validated chains at freeze.
Windows chooses the physical clusters. Separate quotas cannot guarantee
a contiguous editor extent or prevent an OS from temporarily filling FAT.
Never infer OS ownership from an LBA or file name alone. Prove unique
ownership, expected names, attributes, lengths and complete chains, including
both indexing child orders. Ignore validated OS content only after release.
Reject excess, overlap, altered static mappings or unrecognized structures
without applying settings. Do not silently acknowledge discarded writes.
The probe counts other allocations for sizing only. It does not authorize
them. Keep the prior accepted snapshot across any interrupted validation.

## Windows 11 observations

Four fresh opt-in fixed VHDs were attached together. Each passed GPT,
disk and volume identity checks, then created, flushed and read back a
4,096-byte MWTEMP.TMP. All detached cleanly. No USB or physical drives.

| Variant | Letter | FAT sectors | Explorer logo | Other allocated data sectors |
|---|---|---:|---|---|
| Control | H | 42 | No | 11, 12, 13 |
| ICO alone | I | 48 | No | 11, 12, 34 |
| ICO and icon-only INF | L | 49 | Yes | 11, 12, 34 |
| Same with added 256 px | M | 70 | Yes | 11, 12, 34 |

Each capture used 13 changed sectors (6,656 bytes) including FAT and
root. Scratch occupied sectors 26–33. Indexing used three clusters,
sometimes split across the scratch extent. Ten clusters remained free
(5,120 bytes). With both icon files only three root slots remained after
indexing and scratch. A long temporary name could exhaust those first.
Compare a 32-entry root before adoption. It shifts data by one sector
and costs another 512 bytes per overlay. Retest editor replacement,
Recycle Bin, denied writes, reset, reconnect and low space over synthetic
USB before considering integration. Keep default letterless.

Explorer observation agreed with SHGetFileInfoW at 16 and 32 pixels.
H and I returned identical generic icons. L and M matched the ICO pixels.
Use only the [Microsoft icon directive](https://learn.microsoft.com/en-us/windows/win32/shell/autorun-cmds).
The 29-byte ASCII file uses CRLF after each line.

```ini
[autorun]
icon=AUTORUN.ICO
```

Keep both assets immutable, including FAT links and directory entries.
No commands, executable resources, dynamic paths or policy adjustments.
The hidden/system/read-only attributes alone cannot enforce this.
The compact color ICO contains 16/32/48 PNG frames (3,046 bytes).
Adding 256 takes it to 13,528 bytes. The compact pair occupies seven
static sectors, with no additional writable pages. Measure actual flash
delta before including it. The brand SVG has an opaque cream background.
Offline opaque 1/2/4-bit grayscale PNG estimates including ICO headers
were 504/683/1,036 bytes. No grayscale or transparent Shell test yet.
Prefer testing transparent color with light and dark backgrounds next.

[GNOME GVfs](https://github.com/GNOME/gvfs/blob/master/monitor/udisks2/gvfsudisks2mount.c)
can use the Windows pair or prefer .xdg-volume-info.
[Mac disk-image tooling](https://github.com/create-dmg/create-dmg/blob/master/create-dmg)
uses .VolumeIcon.icns and a custom-icon flag. Neither platform was tested.
Avoid additional long names and assets until demonstrated on FAT12.
Retain the MOUNTWEAZLE label independent of Shell behavior.

## Reproduction

From the repository root use the [metadata prerequisites](M1_OS_METADATA.md#reproduction).
Render mountweazle/brand/MountWeazle-Icon-Color.svg at its natural 480 px
with librsvg and scale using GdkPixbuf HYPER to 16.png, 32.png, 48.png
and 256.png in a private directory. Only use trusted project artwork.
Run these commands from mountweazle/probes/diagnostic-volume with absolute
paths and a new local trial directory. Keep the manifest and files private.

```sh
python3 -B -W error -m unittest discover
python3 -B sparse_volume.py "$trial" "$pngs"
sha256sum "$trial/cases.json"
```

Inspect the fresh files and pin the printed digest. In elevated PowerShell
run the following with the corresponding local Windows directory.

```powershell
.\check_metadata.ps1 -Sparse -Disposable -Directory $trial -ManifestHash $digest
```

Observe This PC without opening the volumes. The script waits up to
150 seconds or until a done file appears in the trial directory. Verify
all four detachments before running `python3 -B sparse_replay.py "$trial"`.
The replay checks changed sectors, scratch chains and quotas. It models
final differences only, without simulating write order or FAT acceptance.
Private capture directory C:\MountWeazle\DiskImages\M1-sparse-3d2a903.
