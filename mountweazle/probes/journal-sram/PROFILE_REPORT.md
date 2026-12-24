# Compare ARM replay profiles

[M2 task #80](https://github.com/Jaegermeiste/mountweazle-firmware/issues/80)
uses the existing production and debug reports. The host reads the files
after the replay. It adds no target code, hooks or performance thresholds.

Download the two successful runs' `m0-link-evidence` artifacts into separate
directories. From the repository root, compare the snapshots.

```sh
probe=mountweazle/probes/journal-sram
python3 -B "$probe/profile_report.py" compare before/profile-report.json after/profile-report.json
```

Each change lists the build and workload, metric, old value, new value and
signed difference (after minus before). Stack use and capacity are in
bytes. Instruction maxima measure work observed during the replay.
They do not predict wall time. A zero handler count does not prove that
the hardware interrupt stack was unused. Unknown IRQ peaks stay in the
`unknown` list, even if the other snapshot contains a measurement.

## Existing artifacts

For older runs with only `m1-stacks`, supply the producing commit, tool
versions and workload identity from the run records. Use the same workload
ID only after checking the replay inputs and measurement rules. Save the
output outside the source directory.

```sh
python3 -B "$probe/profile_report.py" capture m1-stacks \
    --revision "$SOURCE_COMMIT" --toolchain "$BUILD_TOOLS" \
    --workload "$REPLAY_ID" > profile-report.json
```

CI hashes the emulator scripts, profile collector and replay launcher.
Changes to those files require a fresh baseline. External fixtures and
build flags outside those files still need review. The tool rejects
different workload and toolchain identities, missing cases and changed
metric sets. Run `python3 -B "$probe/test_profile_report.py"` for host
checks without hardware.
