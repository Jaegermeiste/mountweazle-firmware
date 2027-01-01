# Choosing a drive profile and understanding startup

**Preview for Greaseweazle V4.1.** There’s no everyday MountWeazle release
to install yet. Leave your board and settings as they are. This page
explains what to look for when a release supports your drive.

## Which profile should I pick?

A profile tells the board how your **drive** works. Think of it as the
drive’s instruction card. The disk you put in it has its own format.
Changing the profile won’t turn a 720 KB disk into a 1.44 MB disk.

1. Find the model number on the drive or in its manual. If you need to
   open the case, read [Hardware setup](Hardware-setup) first. Turn off
   and disconnect power before touching cables or jumpers.
2. Look for that model and revision in the profiles supplied with your
   release. If there’s no match, [ask for help](Getting-help). Don’t
   guess at speeds or choose a profile just because the disk fits.
3. Check where the drive connects. On a standard twisted PC ribbon,
   the usual A position is at the end and B is before the twist.
   The settings can swap the roles. Windows chooses the letters you see.

![On a standard ribbon, follow the cable from the board to B, then the twist, then A.](https://raw.githubusercontent.com/wiki/Jaegermeiste/mountweazle-firmware/images/hardware-ribbon.svg)

### What if both drives share one plug?

A combo drive like the TEAC FD-505 has two disk slots but one ribbon
plug. Small removable links called jumpers can change which slot answers
to A or B. Take a photo of the label and jumper positions before changing
anything. Check the guide for your exact model. The plug alone can’t tell
you which slot will be A.

```mermaid
flowchart LR
    C[One ribbon plug] --> D[Combo drive]
    D --> L[5¼-inch slot]
    D --> S[3½-inch slot]
```

## Why does one drive start first?

The board checks itself first. If it’s safe to continue, the drives take
turns starting so they don’t both need a burst of power at once.

```mermaid
flowchart TD
    C[Board checks itself] --> D{Safe to move?}
    D -->|No| S[Leave motors off and read the status]
    D -->|Yes| A[Check drive A if fitted]
    A --> W[Wait for the first startup to finish safely]
    W --> B[Check drive B if fitted and safe]
```

You might hear the first drive keep spinning while the second starts.
A pause between starts is expected. A drive light can stay on while the
drive is selected. Lights vary by model, so don’t use one to decide
whether a write finished or a disk is safe to remove.

## Why does the drive buzz?

The head is the part that reads the disk. Its starting line is called
track zero. With **Classic**, the drive checks that starting point,
moves the head away and then brings it back in smaller steps near home.
You may hear two short buzzes and a few softer clicks. The sound varies
by drive. The check does not write to the disk.

Choose a setting for each drive in its existing section of CONFIG.INI.
For example, keep the familiar startup on A and use a shorter check on B.

```ini
[drive_a]
post_seek=Classic

[drive_b]
post_seek=Minimal
```

Keep the other lines in those sections. If you leave the setting out,
that drive uses Classic. **Minimal** still finds home and checks the
motor. **Disabled** skips automatic movement for that drive. It will
need a separate home operation before it can read a disk.

With an empty drive you may still hear the head move. The board needs
a disk to check how fast it spins. An unavailable speed by itself
doesn’t mean the drive is broken.

**Stop if you hear repeated hard knocks or grinding.** Stop using the
drive and power down safely before inspecting it. Don’t keep retrying
or change the timing to make the warning go away.

## Only one drive responds

1. Check **This PC** in the main Explorer window. A floppy can be missing
   from the sidebar. [Find your drives](Finding-floppy-drives-in-Explorer).
2. Check the active setup in **ACTIVE.INI** on **MOUNTWEAZLE**, the board’s
   settings disk. Is each drive listed once with its own connection and
   name? If you can’t see that disk, see [Understanding settings](Understanding-settings).
3. Read **STATUS.TXT** for the board’s checks. Look in **REPORTS** for
   **STATS.TXT** for each drive and **MEDIA.TXT** for disk readings.
   These files show one moment in time. Compare the boot and snapshot
   numbers before comparing results.
4. A missing speed reading can mean there’s no disk, or the board can’t
   tell when a turn finishes. It doesn’t prove the drive is broken.
   A fault limited to one drive can leave the other available. If the
   board reports a shared fault, stop using both.

| You see | What it means |
|---|---|
| PASS | This check succeeded. |
| SKIP | This check didn’t run. |
| NA or a dash | A check or value is unavailable, or a detail was kept private. A measured zero appears as 0. |
| WARN | Read the detail before continuing. A pattern across several disks is a clue. It can’t tell you the cause by itself. |
| FAIL | Stop using the affected drive and [get help](Getting-help). |

In **STATUS.TXT**, **Role** means A or B and **Unit** is the connection
number. **ProfileWrite** says whether the profile describes a drive that
can write. **Matched** says whether the board has matching checks for
that drive and setup. Even two yes answers don’t grant permission to
write to a disk. Leave write protection in place.

## What if my profile is rejected?

The board checks the settings and profiles together. A bad change leaves
the previous working set in place if there is one. Read **REPORTS/CONFIG.ERR**
and check the profile name, both connection numbers and the individual
drive names. If there’s no working setup, stop and see [Settings help](Settings-help).

<details>
<summary>Which settings go where?</summary>

These are examples for schema 2. No new switches are needed for the
startup checks or lights. Use only the profiles and timing limits supplied
for your model.

| File and section | Example | How to choose |
|---|---|---|
| CONFIG.INI, [drive_a] or [drive_b] | post_seek=Classic | Optional. Choose Classic, Minimal or Disabled for that drive. |
| CONFIG.INI, [drive_a] or [drive_b] | physical_unit=1 | Required. Choose 0 or 1 for the connection. Don’t reuse the other drive’s number. |
| Same section | instance_id=left | Required. Use a unique name with letters, digits, dashes or underscores. Give a replacement a new name so it won’t inherit the old drive’s history. |
| Same section | profile=bench | Required. Use the supplied profile name without .INI. For this example the file is BENCH.INI. See [profile names](Understanding-settings). |
| Profile file | head_settle_ms=12 | Required. The wait after the head moves, in thousandths of a second. The number shown is an example. Use the value supplied for your model. |
| CONFIG.INI, [drive_a.overrides] or [drive_b.overrides] | head_settle_ms=12 | Optional. Normally absent. A supported value here changes the wait for this drive only. Remove the override to use the profile again. |

[Back up the working set](Settings-backups) first. Save the complete
set and follow your release’s activation steps. Check ACTIVE.INI at the
next safe startup. To undo a change, restore the previous set together.
Don’t force a restart by pulling the USB cable.

</details>

[Hardware setup](Hardware-setup) · [Settings help](Settings-help) · [Home](Home)
