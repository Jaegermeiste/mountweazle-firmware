# How to ask your computer to skip a disk when searching

A **search indexer** is a program that makes a list of your files and
where to find them. It helps you search quickly. It can also keep a disk
busy after you close a file.

![The indexer lists Cats.txt and its location so you can find it later.](../../wiki/media/search-indexer.svg)

**Your computer decides what gets searched.** MountWeazle can leave a
hint on its settings disk, but your computer can ignore it. If you want
to skip a disk, **check the search settings on each computer you use**
and change them if needed.

**Just trying to unplug your drive?** You usually don’t need to change
any settings. Save your files, close the windows showing the disk and
choose **Eject**. If it’s busy, wait about 30 seconds and try again.
Keep the cable connected until your computer says it’s safe to unplug.

![A busy disk stays connected. Unplug only after the computer confirms removal.](../../wiki/media/safe-eject.svg)

Skipping a disk in search can make its files harder to find. You can
still open the disk yourself. Other programs can still use it, including
antivirus software. These settings won’t protect your disk from writes.

## Windows 11

A `.reg` file changes settings that Windows remembers. **Apply** asks
Windows Search to skip **both A: and B:** for everyone on this PC.
**Revert** removes both rules. Other locations stay on the list.

The letters matter. A floppy on H: won’t be affected. If you use A:
for another drive later, the rule will apply to that drive too.
Changing search settings cannot guarantee that a drive will eject sooner.

**Before downloading, check whether A: or B: is already excluded.**
The files can’t tell who added a rule. If either one is already there,
skip the pair. If someone else manages your PC, ask them first.

### Where do I check?

1. Open the Start menu, type **Registry Editor** and open it.
2. Paste the following path into the address bar at the top and press Enter.

   `HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Microsoft\Windows\Windows Search\PreventIndexingCertainPaths`

3. Look on the right under **Name** and **Data** for `A:\` or `B:\`.
   You can leave unrelated paths alone. If the folder doesn’t exist,
   the Apply file can create it. If either rule is there or
   you can’t read the settings, stop here.
4. Take a screenshot of the current list. Also open **Indexing Options →
   Modify** and record your selections. You may need to select those
   locations again after you undo the change.

### Apply or undo the change

1. Open the [Apply file](Apply_Windows_Search_Exclusion_For_Drives_A+B.reg)
   and [Revert file](Revert_Windows_Search_Exclusion_For_Drives_A+B.reg)
   from the same project version. Choose **Download raw file** for each.
   Open them in Notepad to compare them with the examples below.
2. To apply, double-click the file beginning with **Apply** and approve
   the Windows prompts. Check that both entries now appear in Registry
   Editor and that your other entries are still there.
3. To undo both, compare the list with your screenshot. Only double-click
   **Revert** if you added both rules and they still match the example.
   Recheck your search selections afterward.

**Only need to undo one rule?** If your screenshot confirms you added
that rule, right-click just its name in the **right-hand pane** of
Registry Editor and choose **Delete**. Leave the folder on the left
alone. If a rule has changed or you’re unsure who added it, leave it in place.

<details>
<summary>What should the two downloads contain?</summary>

The Apply file adds a separate entry for each drive.

```reg
REGEDIT4

[HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Microsoft\Windows\Windows Search\PreventIndexingCertainPaths]
"A:\\"="A:\\"
"B:\\"="B:\\"
```

The Revert file removes only the two named entries. The folder can
remain empty.

```reg
REGEDIT4

[HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Microsoft\Windows\Windows Search\PreventIndexingCertainPaths]
"A:\\"=-
"B:\\"=-
```

</details>

<details>
<summary>Technical details for people reviewing the Windows files</summary>

### Why REGEDIT4?

Both files use plain ASCII with Windows line endings. The registry paths
and drive letters need only ASCII, so you can inspect the actual download
in a text editor or Git diff before approving any changes.

### Why one policy?

The installed Windows Search computer policy **Prevent indexing certain
paths** is the enforced list. **Default excluded paths** permits user
overrides. Writing both makes rollback ambiguous. This project leaves the
internal crawl manager rules, per-user settings, service startup and
[all-removable-drive policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-search#disableremovabledriveindexing)
alone. To inspect the exact ASCII files and their hashes offline, run
`python verify.py --admx C:\Windows\PolicyDefinitions\Search.admx`
from this directory. The checker does not import policies.

</details>

## Linux

Click the disk in your file manager. The folder that opens is where
Linux shows the disk’s files. Check that you’ve chosen the right folder
before changing anything. Another disk might use that folder later.

### GNOME

**LocalSearch** is GNOME’s search indexer. Check **Settings → Search**.
If the disk is listed, turn off its location. Turn it back on to undo.
If it’s already missing from the list, you can leave things alone.

### KDE Plasma

**Baloo** is KDE’s search indexer. In **System Settings**, look for
[File Search](https://docs.kde.org/stable5/en/plasma-desktop/kcontrol/baloo/baloo.pdf).
If the disk’s folder is included, add just that folder to the list to
skip. To undo, remove only the exclusion you added.

<details>
<summary>Optional terminal commands for Baloo 6</summary>

Open the disk in Dolphin, KDE’s file manager. Press **Ctrl+L** and
copy the full folder path. It should start with a slash. Use the disk’s
own folder, never the folder that holds all your drives.

First check the existing exclusions. If the disk’s folder is already
covered, stop here.

```sh
balooctl6 config list excludeFolders
```

To add the disk’s folder, run this in Bash. Paste the full folder
path when prompted and press Enter.

```bash
read -r -p "Disk folder: " disk_folder && balooctl6 config add excludeFolders "$disk_folder"
```

To undo just that change, use the same folder path when prompted.

```bash
read -r -p "Disk folder: " disk_folder && balooctl6 config remove excludeFolders "$disk_folder"
```

</details>

## macOS

**Spotlight** is your Mac’s search tool. Follow
[Apple’s instructions](https://support.apple.com/guide/mac-help/mchl1bb43b84/mac)
to add your disk to the Spotlight Privacy list. If it’s already there,
leave it alone. To undo, remove just the disk you added. Finder can still
create hidden files.
