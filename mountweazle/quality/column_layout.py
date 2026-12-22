# SPDX-License-Identifier: MIT
"""Layout policy. The recognizer supplies cells with separators attached."""
from dataclasses import dataclass, replace
from itertools import groupby
import re

LIMIT = 100
MAX_EXTRA_PADDING = 16
NUMBER = re.compile(r"-?(?:0x[\da-fA-F_]+|\d[\d_]*)(?:[ui]\d+)?[,;]? *")


@dataclass
class Row:
    line: int
    scope: int
    kind: str
    indent: str
    cells: list[str]
    end: int
    family: str | tuple = ""

    def follows(self, previous, lines):
        if (self.scope, self.kind, self.indent, self.family, len(self.cells)) != (
                previous.scope, previous.kind, previous.indent, previous.family, len(previous.cells)):
            return False
        gap = lines[previous.end + 1:self.line]
        # A single blank line separates control steps, even between guards.
        if self.kind == "guard" and gap == [""]:
            return True
        if self.kind == "indexed" and len(gap) == 1:
            # A checksum or derived size may separate the last two writes.
            return gap[0].startswith(self.indent + "let ") and gap[0].endswith(";")
        if self.kind in ("item", "field", "arm", "parameter"):
            return all(line.lstrip().startswith("//") or
                       (self.kind == "item" and not line.strip()) for line in gap)
        return not gap


def runs(rows, linked):
    group = []
    for row in rows:
        if group and not linked(row, group[-1]):
            yield group
            group = []
        group.append(row)
    if group:
        yield group


PREFIX = re.compile(r"^(?:!(?!=)|-(?!>)|[&*](?![=&]))+")


def align_operands(rows):
    """A unary sign stays attached to its operand. Never pad inside a token."""
    for index in range(len(rows[0].cells)):
        def category(row):
            cell = row.cells[index]
            if NUMBER.fullmatch(cell):
                if row.kind in ("tuple_expression", "array_expression", "event"):
                    return "number"
                return "hex" if "0x" in cell else "decimal"
            return "text"

        for kind, part in groupby(rows, category):
            part = list(part)
            if kind == "text":
                row = part[0]
                # Indentation is not an operand. Avoid shifting a statement
                # starting with a dereference relative to its siblings.
                if index == 0 and row.kind != "guard":
                    continue
                if row.kind in ("item", "local", "field") and index != len(row.cells) - 1:
                    continue
                prefixes = [PREFIX.match(row.cells[index]) for row in part]
                width = max((m.end() for m in prefixes if m), default=0)
                if width:
                    for row, prefix in zip(part, prefixes, strict=True):
                        row.cells[index] = " " * (width - (prefix.end() if prefix else 0)) + row.cells[index]
                continue
            for run in runs(part, lambda row, prev: row.line == prev.line + 1):
                width = max(len(row.cells[index]) for row in run)
                for row in run:
                    row.cells[index] = row.cells[index].rjust(width)


def render(rows):
    rows = [replace(row, cells=row.cells.copy()) for row in rows]
    align_operands(rows)
    # One boolean expression shares a comparison column up to the line
    # limit. Only independent guards need a separate padding cap.
    if rows[0].kind in ("chain", "guard"):
        lengths = [len(row.cells[-3]) for row in rows if row.cells[-2]]
        limit = min(lengths, default=0) + MAX_EXTRA_PADDING
        for row in rows:
            if not row.cells[-2] or (row.kind == "guard" and len(row.cells[-3]) > limit):
                row.cells[-3:] = ["".join(row.cells[-3:])]
    widths = [0] * max(len(row.cells) for row in rows)
    for row in rows:
        for i, cell in enumerate(row.cells[:-1]):
            widths[i] = max(widths[i], len(cell))
    for row in rows:
        cells = [cell.ljust(widths[i]) if i < len(row.cells) - 1
                 else cell for i, cell in enumerate(row.cells)]
        line = row.indent + "".join(cells).rstrip()
        if row.kind in ("item", "local") and len(line) > LIMIT and cells[-1]:
            # Keep the header columns when the initializer fits on its own.
            line = row.indent + "".join(cells[:-1]).rstrip() + "\n" + row.indent + "    " + cells[-1].lstrip()
        yield line


def layout(lines, rows):
    """Never introduce overflow. A wide row splits a table into smaller runs."""
    for group in runs(rows, lambda row, prev: row.follows(prev, lines)):
        pending = [group]
        while pending:
            block = pending.pop()
            if len(block) < 2:
                continue
            result = list(render(block))
            for index, line in enumerate(result):
                if any(len(part.expandtabs(4)) > LIMIT for part in line.splitlines()):
                    pending.extend((block[:index], block[index + 1:]))
                    break
            else:
                for row, line in zip(block, result, strict=True):
                    lines[row.line] = line
