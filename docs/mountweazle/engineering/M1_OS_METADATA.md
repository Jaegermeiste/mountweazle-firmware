# Diagnostic FAT host metadata comparison

2026-12-21 · M1 #26 / #11 · EXP-07, MW-DIAG-03/04, T-DIAG-03/04,
MW-SEC-01, ADR-011. Local experiments on 9eea9c5. No product policy change.

## Recommendation

Keep bounded temporary writes on the diagnostic volume. Validate a frozen
copy and discard only recognized, structurally isolated metadata before
sealing project files. Leave prebuilt files experimental. Never discard
files on an attached floppy. Continue refusing unfamiliar snapshots
without changing the last valid settings. Surface the reason to the user.

The [Notepad trial](STOCK_BENCH.md#explorer-and-notepad-cold-replay)
observed two files totaling 88 bytes. Each occupied one 512-byte cluster,
and the directory needed another. The eight writable clusters already
hold CONFIG.INI, BENCH.INI and COMMAND.INI. Of five initially free
clusters, just two (1,024 bytes) remained after normal indexing.
A Recycle Bin directory and desktop.ini consumed both in two snapshots
from distinct VHDs. An in-place 17-byte edit can pass with no room for
an editor to save via a temporary replacement.

## Measured results

Windows 11 build 10.0.26300.0, PowerShell Storage module, fixed 4 MiB
opt-in GPT VHDs with the same 26-sector FAT12 volume. Two independent
series with fresh disk and partition GUIDs, five cases each. Each first
mount overwrote only the final digit of the profile value (4 to 5) by
writing the complete 17-byte BENCH.INI, flushed and verified it. Each
second mount read it back. Both allowed five seconds before verification.
All 20 mounts passed, detached and produced snapshots. Original data
sectors, extents and short names passed the offline comparison apart
from the intended digit. The results below count acceptance by the
unmodified Rust editor replay separately from Windows file access.

| Starting state | Rust accepted / 4 | Free clusters after each pair (series 1 / 2) | Observation |
|---|---:|---|---|
| No metadata, bounded scratch | 4 | 2 / 2 | Windows created both children in the recognized order |
| Prebuilt empty System Volume Information | 1 | 2 / 0 | Opposite file order in series 1, added Recycle Bin on second mount in series 2 |
| Directory with two zero-byte children | 0 | 2 / 2 | Windows populated the files, leaving deleted slots |
| Generated content, archive attribute | 2 | 0 / 2 | Both payloads preserved, extra Recycle Bin with desktop.ini in series 1 |
| Generated content, archive and read-only file attributes | 0 | 1 / 2 | Both payloads preserved, attributes outside the importer allowlist, extra empty Recycle Bin in series 1 |

Both generated cases retained their two entire data sectors across both
mounts in both series. Directory bytes still changed. On nine of the ten
remounts the 26-sector partition was unchanged. The
exception was the directory-only second mount in series 2, where the FAT,
root and two additional sectors changed. These are final-state differences.
Identical bytes cannot establish that Windows never issued a write,
retried a request or accepted the internal meaning of the files. The
association with Recycle Bin creation varied between trials and does not
establish causation. VHD results do not qualify USB device behavior.

In-memory controls on series 1 confirmed the rejection reasons. Swapping
the two complete child entry groups restored directory-only replay.
Compacting the deleted slots restored the placeholder case. Removing only
the extra directory and its owned links and data restored the generated
case. The read-only case also required restoring ordinary file attributes.
These diagnostic transformations were confined to copies of known test
images. They are unsafe as general rules for unknown host files.

## Generated content and limits

The generator writes FAT12 links, dot entries, short aliases, long
UTF-16 names and checksums. Each IndexerVolumeGuid receives a new
brace-delimited UUIDv4 in UTF-16LE (76 bytes). WPSettings.dat contains
a 12-byte experimental record with a leading little-endian 12 and eight
random bytes. This matches the observed shape. No authoritative schema
was established for the remaining fields. Never reuse a captured identifier
or ship a common indexing identity. A valid disk layout and unchanged
payloads do not establish a valid application record.

[Windows file attributes](https://learn.microsoft.com/en-us/windows/desktop/FileIO/file-attribute-constants)
do not provide directory write protection. The read-only comparison used
attributes on files. Controller-enforced rejection was not simulated by
the VHD. A device-level denial could reject a whole sector containing a
legitimate editor update. Measure errors and retries before considering it.

No Thumbs.db was observed. [Windows thumbnail cache policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-thumbnails),
[Finder .DS_Store documentation for SMB](https://support.apple.com/en-am/102064)
and the [freedesktop trash specification](https://specifications.freedesktop.org/trash/latest/)
identify distinct host behaviors. None establishes what an actual USB
FAT mount will create on another OS. Do not synthesize a user trash
folder or treat arbitrary trash contents as disposable metadata.

## Reproduction

Use the repository Rust toolchain, Python and image.py prerequisites.
Use a new local directory each time. Never substitute downloaded images.
Run from the repository root. Generate as an ordinary user and record
the SHA-256 of cases.json. The Windows mount step requires elevation.
Verify the path and manifest hash first. Keep generated volumes and
captures private. The harness writes only to trial.vhd via the verified
volume GUID. A failed detach must be investigated before another run.

```sh
python3 -B mountweazle/probes/diagnostic-volume/test_metadata.py
python3 -B mountweazle/probes/diagnostic-volume/metadata.py /mnt/c/MountWeazle/DiskImages/new-trial
sha256sum /mnt/c/MountWeazle/DiskImages/new-trial/cases.json
```

```powershell
.\mountweazle\probes\diagnostic-volume\check_metadata.ps1 -Directory C:\MountWeazle\DiskImages\new-trial -ManifestHash 'REPLACE_WITH_VERIFIED_SHA256' -Disposable
```

```sh
python3 -B mountweazle/probes/diagnostic-volume/metadata.py /mnt/c/MountWeazle/DiskImages/new-trial --report
```

Private evidence is in C:\MountWeazle\DiskImages\M1-metadata-9eea9c5
and its -repeat sibling. The first PowerShell invocation stopped before
mounting because PowerShell 5.1 nested the JSON array. The corrected
reader verified five entries. Series 1 before-images were reconstructed
and checked against the SHA-256 values recorded before mounting. Series 2
retained the original bytes directly. The harness now retains them by default.

## Child order replay

2026-12-22 · #26. The previous 7/20 result describes the original validator.
Replaying the same two detached series with the updated Rust example
accepted 9/20 states. Scratch remained 4/4, directory rose from 1/4 to
3/4, synthetic remained 2/4, empty and readonly remained 0/4. These are
paired observations, not twenty independent Windows installations.

The first alias selects the order. Both children must pass the complete
name, checksum, length, attribute and allocation checks before cleanup.
Duplicate names fail even with independent clusters. Regression tests
compare the unchanged sectors on rejection and the clean snapshot after
success. No general allowance for arbitrary directories was added.

A separate compact Rust model starts with an existing one-byte file
and zero, one or two free clusters. A 513-byte replacement needs two.
With fewer, a forced overlap failed validation and simulated editor
rollback recovered the original. With two, the orphaned intermediate
state failed and the complete swap succeeded. Active bytes never changed.
This does not establish how a specific Windows editor handles a full disk.

## Next checks

1. Investigate the remaining rejected layouts using fresh disposable
   captures. Keep unknown children and ambiguous deleted content excluded.
2. Measure actual editor saves at zero, one and two free clusters. Budget
   metadata separately from project staging and verify space reclamation.
3. Compare fresh OS captures on removable USB media using synthetic RAM
   only, including denied writes, metadata churn and indexer behavior.
   Keep unknown OS layouts unapproved until measured.

## Desktop indexing controls and eject trials

2026-12-23 UTC · M1 #24, #25, #26 · Private test evidence only.

### What a volume can request

FAT12 has no portable volume-wide indexing opt-out. Hidden and system
bits on a directory entry control presentation and handling. They do
not exclude a volume from host services. Windows defines
[FILE_ATTRIBUTE_NOT_CONTENT_INDEXED](https://learn.microsoft.com/en-us/windows/win32/fileio/file-attribute-constants)
as 0x2000, which cannot fit in the FAT directory attribute byte.
[Removable drive indexing policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-search#disableremovabledriveindexing)
is a host setting. Neither an exclusion from content indexing nor
prebuilt files guarantee that a service never opens a volume.

* [GNOME LocalSearch](https://gnome.pages.gitlab.gnome.org/localsearch/indexed-data.html)
  supports directory content filters. A root marker can be tested for
  diagnostics. The GVfs icon file .xdg-volume-info serves a different purpose.
* [KDE Baloo](https://github.com/KDE/baloo/blob/master/src/file/fileindexerconfig.cpp)
  excludes removable devices by default unless explicitly included.
  No portable KDE volume marker was established.
* [Apple Spotlight privacy](https://support.apple.com/guide/mac-help/mchl1bb43b84/mac)
  allows the user to exclude disks. Finder's .DS_Store holds view metadata.
  Treat .metadata_never_index as an unqualified experiment on current macOS.
* Leave the Recycle Bin, .Trashes and [freedesktop Trash](https://specifications.freedesktop.org/trash/latest/)
  to the host. User identity, permissions and recoverable content matter.
  Never create a fake trash hierarchy or discard arbitrary deleted files.
  Do not inject any of these files into physical media or images of user disks.

### Isolated WSL checks

Ubuntu packages extracted into a private directory, separate home,
configuration and session bus. No desktop installation, USB forwarding
or user indexing changes. Six sibling directories under an explicitly
included local path contained TEST.INI. GNOME LocalSearch 3.11.2
reported index-removable-devices false. Its eligibility check excluded
TEST.INI in folders containing .nomedia, .trackerignore or both.
Listing TEST.INI in .hidden also excluded it but would hide a useful
file. Both plain controls were eligible. KDE Baloo 6.24.0 basic indexing
with hidden indexing off returned TEST.INI in all six directories via
baloosearch6. UDisks2 was unavailable. These results cover local paths
only. Neither physical mount classification nor eject behavior was tested
under Linux or macOS.

### Private SRAM comparison protocol

The local comparison harness applied synthetic sector fragments after
sector generation and before overlay lookup. It restricted the changes
to the private pair (1.44 MB and 720 KB). Fresh FAT serials distinguish
new images. The diagnostic interface stays read-only and letterless.

| Initial floppy state | Image bytes | Check |
| --- | ---: | --- |
| Blank writable | 87,940 | Observe OS creation and first eject |
| Same disks, powered reconnect | unchanged | Compare the contents Windows actually retained |
| Generated metadata | 88,680 | Hidden and system directory and files |
| Generated with read-only files | 88,680 | Same layout with an additional read-only file bit |
| Blank write-protected | 86,984 | Both floppy WRITE commands rejected |

Each new build passed the mock loader, ARM enumeration, generated sector
readback, diagnostic write rejection and reset guard checks before bench
use. Only the locked control omits the writable overlay. The generated
cases use three clusters on each disk. Compare normal ejection of the
verified parent with matched Windows events and post-eject SRAM overlay
sectors. A final sector snapshot cannot count repeated writes or determine
the exact interval a process held a handle. Count the parent ejection
once per attachment even though it covers two floppy children.

### Windows split USB observations

The blank writable pair received a different 1,196-byte file on each
drive after the host verified the private parent, driver, geometry,
FAT serials and drive-letter mappings. Both flushed and read back.
The initial normal parent eject returned 23. Kernel-PnP event 225
named SearchIndexer.exe and both floppy children. The revalidated
retry succeeded with Search still running. The first and second
results were logged 23.0 and 75.3 seconds after the host check ended,
including device validation. Neither interval measures handle lifetime.

Post-eject readback found 15 of 24 overlay slots occupied per drive.
Both root directories contained System Volume Information (0x16).
Each contained a 76-byte IndexerVolumeGuid (0x20). No WPSettings.dat
or Recycle Bin appeared. This differs from the earlier fixed VHD.
The reset counter held at two. The retained comparison uses this actual
state without filling in missing files.

After a powered disconnect and reconnect the same FAT serials, both
test files and both GUID payloads matched byte for byte. Each drive
still used the same 15 slots. SearchIndexer.exe again vetoed removal
of both floppy children. The normal retry succeeded. Results were
logged 22.8 and 74.6 seconds after verification. The reset counter
reached four as expected. Windows' own existing identifiers did not
prevent this veto. No additional test files were created on reconnect.

Switching the diagnostic filesystem to FAT32 would retain the same
one-byte attribute limit. In [exFAT section 7.4.4, Table 28](https://learn.microsoft.com/en-us/windows/win32/fileio/exfat-specification#744-fileattributes-field)
the two-byte attribute field reserves bits 6 through 15, including
bit 13. Neither change provides a volume-level indexing exclusion.

The owner confirmed retaining FAT12 for diagnostics on 2026-12-23.
The split trial's 26 × 512-byte diagnostic partition (13 KiB) needs
no additional filesystem implementation. Its logical size is distinct
from the physical storage cost of generated and writable sectors.
The boot label MOUNTWEAZLE is an 11-byte volume label. Keep project
files accessible through short names. Recognize only validated long
name sequences for supported host metadata during editor import.

### Generated diagnostic marker experiment

A local diagnostic image experiment added `.nomedia`, `.trackerignore`
and `.metadata_never_index` to the diagnostic root. The first two matched the installed GNOME filters.
Treat the last as a macOS test candidate. No equivalent Windows or
KDE marker was established. Do not create dummy search databases,
recycle folders or Finder state. A hidden file is still accessible.

Eight VFAT entries occupy 256 directory bytes. Each alias has hidden,
system and read-only bits set (0x07), zero length and zero starting
cluster. The long-name records retain attribute 0x0f. The generator
checks the label, empty tail, alias collisions and space for a directory
terminator before updating a newly generated valid fixture. No markers
are inserted into the user floppy path. The experimental layout leaves
too little space in a 16-entry root for general editor use. Keep it out
of the default editable layout pending the larger root and staging tests.

The raw disk and VHD payloads matched. GPT and filesystem checks passed.
A separate local ARM emulator comparison inserted the same 256 bytes
after the six fixed entries of the read-only split fixture on a blank tail
and compared all 26 FAT sectors against the generated expectation.
The private image grew from 87,896 to 88,204 bytes with unchanged linked
data and BSS. Concurrent CDC and floppy operations, rejected diagnostic
writes and reset wraparound passed. This was a temporary experimental
link only. All five live tests kept the diagnostic control unchanged.

[Windows Quick removal](https://learn.microsoft.com/en-us/windows/client-management/client-tools/change-default-removal-policy-external-storage-media)
is a per-device host caching policy. It does not suppress background
access. Do not treat a cache setting or an elapsed delay as confirmation
that safe removal succeeded.

### Windows writable pair results

| Initial state | First result | Normal retry | Overlay slots per drive |
| --- | --- | --- | --- |
| Blank | 23 at 23.0 s | 0 at 75.3 s | 15 |
| Windows-created GUID retained | 23 at 22.8 s | 0 at 74.6 s | 15 |
| Generated hidden/system (0x26) | 23 at 23.2 s | 0 at 75.2 s | 14 |
| Generated hidden/system/read-only (0x27) | 23 at 25.1 s | 0 at 78.2 s | 14 |

Times are relative to the end of the respective host file check.
The retry included a 30-second wait followed by identity checks.
Each first result matched SearchIndexer.exe and both floppy children
in event 225. No retry matched an event. No Windows services, indexing
settings or removal policies were changed. Both generated cases preserved
the two payloads and file attributes on each disk. No Recycle Bin was
observed. All test files matched and both generated cases held at two
reset indications. Stock recovery passed before each image change.

The repeated refusal is consistent with a background handle outliving
the file check. It does not demonstrate continuous content indexing,
identify the held path or establish how soon the retry could have worked.
Each condition is a single observation on one host. Do not adopt synthetic
Windows metadata as a remedy for eject refusals.

### Fully write-protected comparison

After verifying the same controller and geometry with fresh FAT serials,
[IOCTL_DISK_IS_WRITABLE](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntdddisk/ni-ntdddisk-ioctl_disk_is_writable)
returned false with [Windows error 19](https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499-)
on each synthetic disk. There was no host file creation attempt.
Normal eject succeeded on the first request (0 at 26.2 s from host
check completion), with no matching event 225. Both reset indications
and the SRAM guards were verified. The control differs in disk protection
and host workload, so this one success cannot prove which caused the
difference. A writable mount with no test writes would separate those
variables in a follow-up. Do not change physical media protection to
influence ejection.

After the final safe eject and confirmed USB data disconnect, the
complete SRAM image matched. Reset restored stock vectors and a running
core with debug disabled. A separate preflight passed. No firmware was
flashed and physical drives stayed disconnected.

### Optional host exclusions

The [first-party files and rollback instructions](../../../mountweazle/tools/search/README.md)
target just the machine PreventIndexingCertainPaths list. Local Search.admx
and Search.adml distinguish enforced computer exclusions from overridable
defaults. Do not write the internal WorkingSetRules cache. The template
check, ASCII REGEDIT4 byte comparison and offline value replay passed with an
unrelated sentinel preserved. No actual import was performed. The two named
values are independent. Revert cannot determine ownership of existing
A: or B: exclusions. Check both names before applying or reverting.
Compare effective scope, metadata, ejection and rollback with the same
workload. Do not infer effective scope from registry presence.

Under the isolated Linux configuration above, Baloo excluded exactly one
selected test folder while the other five remained searchable. The test
removed its exclusion afterward. LocalSearch warned that absolute paths
are no longer allowed in ignored-directories and left the file eligible.
No host-wide Linux settings were changed. macOS guidance uses Spotlight
Privacy, pending validation.
