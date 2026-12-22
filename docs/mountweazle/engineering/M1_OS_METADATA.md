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
