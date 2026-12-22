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

## Expanded root and controller icon

2026-12-21 · #26 · EXP-07 · T-DIAG-03/04 · MW-SEC-01. Host experiments
against 687de49. All five workflows on that revision passed. All four
CodeQL uploads had zero results. New experiments await separate review.

### Expanded layout

Increase BPB root capacity to 32 records. The root now spans relative
sectors 2–3. Cluster numbers stay stable. Move data by one sector.
The base partition takes 43 sectors. Writable pages include FAT, two
root sectors, 9–16 and 27–42. Static assets start at 43. The largest
overlay requires 27 pages (13,824 bytes), or 27,648 bytes for two
before maps and other arena clients. Each observed delta used 15 pages
(7,680 bytes). No on-target allocation or flash fit inferred.

Three series of four Windows VHDs each passed creation, flush and readback
of a 4 KiB temporary file and a 17-byte BENCH.INI edit. Windows allocated
slots 12–20 for the long temporary name and its short alias. Eleven slots
and ten clusters remained free. The directory crossed the old boundary.
Both indexing child orders occurred. All twelve images detached cleanly.

The host adapter checks the exact synthetic trace shape including long
names and checksums, ownership, protected data, FAT and quota boundaries.
It ignores the contents of two opaque indexing files after accounting for
their allocated clusters. It copies only the verified profile sector into
the original clean staging layout. The existing Rust editor path restored
generation 2 on cold mount in all twelve cases, assembled a 5 ms candidate
and left the active settings unchanged. The temporary file and OS data
never enter the bank. Eleven separate mutations of FAT, static entries,
name slots, profile, directory, temporary data and assets were rejected
in the detached indexed case. Other traces require separate investigation.

This is a fixture-specific bridge. Production still needs a bounded Rust
implementation, in-flight write checks, rename and interruption coverage,
durability, target RAM and stack measurements, and USB remount tests.
Do not use this offline projection to import user volumes.

### Visual decision

The controller and orange gear distinguish settings from a floppy drive.
The owner selected the indexed version after comparing sharpness in
Explorer. The [master](../../../mountweazle/brand/MountWeazle-Controller-Settings.png)
is generated artwork based on the project V4.1 guide. Only small encoded
frames would be embedded. The master and alternative art are host assets.

| Observed letter in final run | Frames in pixels | ICO bytes | Assessment |
|---|---|---:|---|
| H | 16, 32 | 2,984 | Blurry at tile size |
| I | 16, 32, 48 | 6,991 | Sharp |
| L | 16, 32, 48, 64 | 13,112 | Sharp |
| M | 16, 32, 48, 64 indexed | 3,767 | Selected |

The initial icon path AUTORUN.ICO yielded stale L and M tiles even
though Shell pixel checks matched at 16 and 32. Fresh VHDs with distinct
8.3 filenames displayed correctly on the same letters. Caching is a
hypothesis. Use MWCTRL05.ICO for the selected bytes and change the name
when artwork changes. Never ask users to clear caches or change policy.
The only INF directive is icon=MWCTRL05.ICO. Enforce immutable mappings
for both files. The selected FAT partition is 52 sectors (26 KiB).

### Single pixel bank

The indexed PNG frames occupy 447, 708, 1,044 and 1,498 bytes respectively.
The probe stores 3,697 bytes once. ICO adds 70 header bytes and matches
the on-volume icon exactly. [GNOME GVfs](https://github.com/GNOME/gvfs/blob/master/common/gvfsmountinfo.c)
may use that ICO directly. The optional 48 px PNG view needs no additional
pixel storage. The experimental ICNS view uses the 16, 32 and 64 px
[PNG chunk types](https://github.com/fiahfy/icns) and 32 header bytes,
2,685 bytes total. Exhaustive single-sector reads at every byte offset
matched the assembled views. Each exposed file still requires independent
FAT allocation and directory entries. Never cross-link chains. Neither
Mac nor Linux views were added to the Windows volumes. Finder flag support,
indexed decoding, Linux file manager behavior and high DPI remain open.

### Repeat the comparison

Follow the original VHD safeguards above with fresh directories. Use
`--wide` with `-Sparse -Wide` for the versioned artwork run or
`--tiles` with `-Sparse -Tiles` for the sharpness run. The latter
uses only the checked-in frames. Use the matching manifest hash. After
verified detach run from the probe directory with the same release
diagnostic_partition executable used by image.py.

```sh
python3 -B -W error -m unittest discover
python3 -B wide_replay.py "$trial" "$executable"
```

Private evidence resides under C:\MountWeazle\DiskImages in
M1-root32-687de49-board and its -v1 and -tiles siblings. The initial
unversioned run is historical. The small frames were exported via
GdkPixbuf HYPER. The indexed set uses libimagequant with a 48-color
limit per frame. No new dependency is required to replay those assets.

## Fragmented and replacement saves

2026-12-22 · #26/#28. The offline wide replay follows exactly eight FAT12
clusters for the known 4 KiB temporary file and one for BENCH.INI. Only
the profile's low cluster word may move beyond the previous timestamp
exceptions. The allocation must terminate at 0xfff, be disjoint from
project and OS files, and account for the complete FAT. Unclaimed dirty
pages still fail. This fixture expects one specific edited value and
does not accept arbitrary imports or activate a profile.

Repeat with `python3 -B -W error -m unittest discover -s
mountweazle/probes/diagnostic-volume` and the wide replay above. All ten
probe tests passed. The three saved four-case Windows series each yielded
the 5 ms candidate with active settings unchanged. In memory, moving
cluster 8 to 40 and reordering scratch to 25,32,26,31,27,30,28,29 gave
the same compact bank in all twelve. Partial data, orphan allocation and
an unfreed original were refused. Tests also cover invalid links, cycles
and cross-ownership. The interrupted cases are models, not observed
Windows write ordering. On-device cold recovery remains unqualified.

Local core checks passed including 16 diagnostic FAT tests, Valgrind and
AddressSanitizer. LLVM recorded 3,952/3,974 lines and 1,049/1,140 branch
outcomes. Both milestones used installed nightly 2026-12-09 for local
branch and sanitizer checks. Hosted checks for these edits remain pending.
