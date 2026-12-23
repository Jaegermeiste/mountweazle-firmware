# SPDX-License-Identifier: MIT
"""Check the exact Windows Search patches offline. Never access the registry."""
import argparse
import hashlib
from pathlib import Path
from xml.etree import ElementTree

HERE = Path(__file__).resolve().parent
POLICY = r"SOFTWARE\Policies\Microsoft\Windows\Windows Search\PreventIndexingCertainPaths"
HEADER = "REGEDIT4"
SUFFIX = "_Windows_Search_Exclusion_For_Drives_A+B.reg"
ROOTS = (r"A:\\", r"B:\\")  # Registry Editor escapes a path separator twice.


def check_template(path):
    raw = path.read_bytes()
    # Windows templates may declare "unicode" for BOM-marked UTF-16.
    codec = "utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
    xml = raw.decode(codec).split("?>", 1)[-1]
    for policy in ElementTree.fromstring(xml).iter():
        if policy.get("name") == "PreventIndexingCertainPaths_1" and policy.get("class") == "Machine":
            for item in policy.iter():
                if (item.tag.split("}")[-1] == "list" and item.get("key") == POLICY
                        and not item.get("valuePrefix") and item.get("explicitValue", "false") == "false"):
                    return
    raise ValueError("unexpected Search.admx machine policy list")


def expected(undo):
    lines = [HEADER, "", f"[HKEY_LOCAL_MACHINE\\{POLICY}]"]
    for root in ROOTS:
        data = "-" if undo else f'"{root}"'
        lines.append(f'"{root}"={data}')
    return ("\r\n".join(lines) + "\r\n\r\n").encode("ascii")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--admx", type=Path, help="optional local Windows Search.admx")
    args = parser.parse_args()
    if args.admx:
        check_template(args.admx)
    for filename, undo in (("Apply" + SUFFIX, False), ("Revert" + SUFFIX, True)):
        payload = (HERE / filename).read_bytes()
        if payload != expected(undo):
            raise ValueError(f"Unexpected contents in {filename}")
        print(hashlib.sha256(payload).hexdigest(), filename)
