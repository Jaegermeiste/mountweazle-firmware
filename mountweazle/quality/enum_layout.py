# SPDX-License-Identifier: MIT
"""One table per enum, including documented inactive Rust variants."""
from dataclasses import dataclass
from itertools import groupby
import re

from column_layout import LIMIT
from source_structure import UNUSED_VARIANT, end_line, field, line_number, text

MARKER = "// UNUSED: "


@dataclass(frozen=True)
class Variant:
    index: int
    inactive: bool
    name: str
    value: str
    comma: str
    comment: str


def variant(node, line):
    """Use syntax for real values. Only the explicit UNUSED convention is text."""
    if node.type == "line_comment":
        match = UNUSED_VARIANT.fullmatch(line.lstrip())
        if match and text(node) == line.lstrip():
            return Variant(line_number(node), True, *match.groups(default=""))
        return None
    name, value = field(node, "name"), field(node, "value")
    if not name or not value or line_number(node) != end_line(node):
        return None
    if not line.lstrip().startswith(text(node)):
        return None
    # Leave inline attributes, intervening comments and multi-entry lines intact.
    if not re.fullmatch(re.escape(text(name)) + r"\s*=\s*" + re.escape(text(value)), text(node)):
        return None
    suffix = line.lstrip()[len(text(node)):]
    match = re.fullmatch(r"\s*(,?)\s*(//.*)?", suffix)
    if match:
        return Variant(line_number(node), False, text(name), text(value), *match.groups(default=""))
    return None


def number_kind(row):
    if re.fullmatch(r"-?0[xX][\da-fA-F_]+", row.value):
        return "hex"
    if re.fullmatch(r"-?\d[\d_]*", row.value):
        return "decimal"
    return None


def align_group(rows, indent, lines):
    if len(rows) < 2:
        return
    marker_width = len(MARKER) if any(row.inactive for row in rows) else 0
    name_width = max(len(row.name) for row in rows)
    output = {}
    for kind, values in groupby(rows, number_kind):
        values = list(values)
        width = max(len(row.value) for row in values) if kind else 0
        for row in values:
            marker = MARKER if row.inactive else " " * marker_width
            output[row.index] = (indent + marker + row.name.ljust(name_width) + " = "
                                 + row.value.rjust(width) + row.comma)
    # Keep registry notes intact, even when a note alone pushes a row
    # over the guideline. Never silently accept an unaligned wide table.
    if any(len(line.expandtabs(4)) > LIMIT for line in output.values()):
        raise ValueError(f"enum at line {rows[0].index + 1} needs a shorter row")
    comment_at = max((len(output[row.index]) for row in rows if row.comment), default=0) + 1
    for row in rows:
        if row.comment:
            output[row.index] = output[row.index].ljust(comment_at) + row.comment
    for index, line in output.items():
        lines[index] = line


def align_enum(node, lines):
    if line_number(node) == end_line(node):
        return
    header = lines[line_number(node)]
    indent = " " * (len(header) - len(header.lstrip()) + 4)
    rows = []
    for child in node.named_children:
        row = variant(child, lines[line_number(child)])
        if row:
            rows.append(row)
        elif child.type in ("enumerator", "enum_variant") and not field(child, "value"):
            # Implicit values occupy no column but belong to the same enum.
            continue
        elif child.type not in ("line_comment", "block_comment", "comment", "attribute_item"):
            align_group(rows, indent, lines)
            rows = []
    align_group(rows, indent, lines)
