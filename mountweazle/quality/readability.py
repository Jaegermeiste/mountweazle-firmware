# SPDX-License-Identifier: MIT
"""Check or apply the MountWeazle host formatter."""
import argparse
from pathlib import Path
import re
import subprocess

from column_layout import LIMIT, Row, layout
from enum_layout import align_enum
from source_structure import arguments, end_line, field, line_number, parse, text, verify, walk

ROOT = Path(__file__).resolve().parents[1]
ITEMS = {"const_item", "static_item", "type_item"}
FIELDS = {"field_declaration", "field_initializer", "parameter", "const_parameter", "type_parameter"}
COMPARE = {"==", "!=", "<", ">", ">=", "<="}


def sources():
    for directory in ("crates/at32-crc/src", "crates/core/src", "crates/core/tests", "crates/core/examples",
                      "probes", "quality"):
        for path in sorted((ROOT / directory).rglob("*")):
            if path.suffix in (".rs", ".c", ".h") and "target" not in path.relative_to(ROOT).parts:
                yield path


def spaced(value):
    return value + " " if value else ""


def at(node, line):
    """Tree-sitter columns count UTF-8 bytes, not Python characters."""
    return len(line.encode()[:node.start_point.column].decode())


def declaration(node, body):
    name = field(node, "name") or field(node, "pattern")
    equals = node.child_by_field_name("value")
    keyword = node.type.split("_")[0]
    if keyword == "type":
        equals = field(node, "type")
    if not name or not equals or text(name) == "_" or line_number(name) != line_number(node):
        return
    visibility = text(node.children[0]) if node.children[0].type == "visibility_modifier" else ""
    mutable = "mut" if any(child.type == "mutable_specifier" for child in node.children) else ""
    kind = text(field(node, "type")) if keyword != "type" else ""
    header = f"{spaced(visibility)}{keyword} {spaced(mutable)}{text(name)}"
    annotation = ": " + kind if kind else ""
    # Leave generics, inline comments and split headers intact.
    if not body.startswith(header + annotation + " ="):
        return
    value = body[len(header + annotation + " ="):].lstrip()
    return [spaced(visibility), spaced(keyword), spaced(mutable), text(name), annotation, " = ", value]


def sequence(node, body):
    parts = arguments(node)
    if not parts or len(parts) < 2 or not body.endswith(("),", "],")):
        return
    cells = [body[0]] + [part + ", " for part in parts[:-1]]
    if parts[-1].startswith('"'):
        return cells + [parts[-1], body[-2:]]
    if re.fullmatch(r"-?(?:0x[\da-fA-F_]+|\d[\d_]*)(?:[ui]\d+)?", parts[-1]):
        return cells + [parts[-1], body[-2:]]
    return cells + [parts[-1] + body[-2:]]


def call(node, body):
    name = text(field(node, "function") or field(node, "macro"))
    function = field(node, "function")
    if function and function.type == "field_expression":
        receiver = field(function, "value")
        if receiver and receiver.type == "index_expression" and body.endswith(";"):
            base = text(receiver.named_children[0])
            method = text(field(function, "field"))
            tail = body[len(text(receiver)):].lstrip()
            if tail.startswith("."):
                return ("indexed", base, method), [text(receiver), tail]
    parts = arguments(node)
    if not parts or not body.endswith((");", ")?;")):
        return
    if node.type == "macro_invocation":
        name += "!"
    if not body.startswith(name):
        return
    # Only align calls on the same receiver. Never split on a comma in
    # a closure, string, generic type or nested call.
    suffix = ")?;" if body.endswith(")?;") else ");"
    family = name.rpartition(".")[0] or name
    return family, [name, "("] + [part + ", " for part in parts[:-1]] + [parts[-1] + suffix]


def comparison(node, expression):
    operator = field(node, "operator")
    left = text(field(node, "left"))
    if text(operator) in COMPARE and expression.startswith(left):
        return [left + " ", text(operator) + " ", expression[len(left):].lstrip()[len(text(operator)):].lstrip()]
    return [expression, "", ""]


def conditions(node, lines):
    condition = field(node, "condition")
    start = line_number(node)
    if not condition or condition.type != "binary_expression":
        return
    indent = " " * node.start_point.column
    operator = text(field(condition, "operator"))
    if line_number(condition) == end_line(condition):
        if operator in COMPARE and lines[start].startswith(indent + "if "):
            cells = comparison(condition, lines[start][len(indent) + 3:])
            # The expression statement is the child of the enclosing block.
            yield Row(start, node.parent.parent.id, "guard", indent + "if ", cells, end_line(node))
        return
    if operator not in ("||", "&&"):
        return
    terms = []
    while text(field(condition, "operator")) == operator:
        terms.append(field(condition, "right"))
        condition = field(condition, "left")
    terms.append(condition)
    terms.reverse()
    if any(line_number(term) != end_line(term)
           or line_number(term) != start + index
           or text(field(term, "operator")) in ("||", "&&")
           for index, term in enumerate(terms)):
        return
    if lines[start:start + len(terms)] != [
            indent + ("if " if i == 0 else "    " + operator + " ") + text(term)
            for i, term in enumerate(terms)]:
        return
    for index, term in enumerate(terms):
        lead = "if " if index == 0 else "    " + operator + " "
        yield Row(start + index, node.id, "chain", indent,
                  [lead] + comparison(term, text(term)), start + index)


def alternatives(root, lines, original):
    """Reserve the pipe column only inside actual named Rust patterns."""
    edits = {}
    for node in walk(root):
        if node.type != "or_pattern" or node.parent.type == "or_pattern":
            continue
        if line_number(node) == end_line(node) or not re.fullmatch(r"[A-Z0-9_ |\n]+", text(node)):
            continue
        if node.parent.type == "slice_pattern":
            edits[line_number(node)] = ["  " + lines[line_number(node)]]
            continue
        if node.parent.type != "match_pattern":
            continue
        block = node.parent.parent.parent
        arms = [child for child in block.named_children if child.type == "match_arm"]
        if not arms or line_number(arms[0]) in edits:
            continue
        patterns = []
        for arm in arms:
            pattern = text(field(arm, "pattern"))
            if not re.fullmatch(r"[A-Z0-9_ |\n]+(?: if !?\w+)?", pattern):
                break
            arrow = next(child for child in arm.children if child.type == "=>")
            if line_number(arrow) != end_line(arm):
                break
            line = original[line_number(arrow)]
            indent = " " * arm.start_point.column
            names = re.split(r"\s*\|\s*", pattern)
            rows = [indent + ("| " if i else "  ") + name for i, name in enumerate(names)]
            patterns.append((arm, rows, line[at(arrow, line):]))
        else:
            width = max(len(rows[-1]) for _, rows, _ in patterns)
            if all(width + 1 + len(tail) <= LIMIT for _, _, tail in patterns):
                for arm, rows, tail in patterns:
                    rows[-1] = rows[-1].ljust(width) + " " + tail
                    edits[line_number(arm)] = rows
                    for index in range(line_number(arm) + 1, end_line(arm) + 1):
                        edits[index] = []
    return [row for i, line in enumerate(lines) for row in edits.get(i, [line])]


def recognize(node, lines, rust):
    start = line_number(node)
    if not node.parent or start >= len(lines):
        return
    line = lines[start]
    indent = line[:at(node, line)]
    if indent.strip():
        return
    body = line[len(indent):]
    kind = node.type
    if kind == "if_expression" and rust:
        yield from conditions(node, lines)
        return
    if kind == "macro_invocation" and text(field(node, "macro")) == "dictionary":
        # A token tree has no field names. Only this macro owns the row schema.
        for index in range(start + 1, end_line(node)):
            match = re.fullmatch(r"( *)(\w+) *= *(0x[\da-fA-F_]+|[\d_]+), *(\w+), *(\w+;)", lines[index])
            if match:
                pad, name, number, domain, level = match.groups()
                yield Row(index, node.id, "event", pad, [name + " ", "= ", number + ", ", domain + ", ", level], index)
        return

    cells = None
    family = ""
    scope = node.parent
    if kind in ITEMS or kind == "let_declaration":
        cells = declaration(node, body)
        kind = "item" if kind in ITEMS else "local"
    elif rust and kind in FIELDS:
        colon = next((child for child in node.children if child.type == ":"), None)
        if colon and line_number(colon) == start:
            split = at(colon, line) - len(indent)
            visibility = text(node.children[0]) if node.children[0].type == "visibility_modifier" else ""
            name = body[len(visibility):split].strip()
            cells = [spaced(visibility), name, body[split:]]
            kind = "field"
    elif kind == "match_arm" and start == end_line(node):
        arrow = next(child for child in node.children if child.type == "=>")
        split = at(arrow, line) - len(indent)
        cells = [body[:split].rstrip() + " ", body[split:]]
        kind = "arm"
    elif kind in ("tuple_expression", "array_expression") and start == end_line(node):
        if scope.type == "array_expression":
            cells = sequence(node, body)
    elif kind in ("assignment_expression", "compound_assignment_expr") and scope.type == "expression_statement":
        left, right = field(node, "left"), field(node, "right")
        if left and right and line_number(right) == start:
            split = at(right, line) - len(indent)
            cells = [text(left) + " ", body[len(text(left)):split].strip() + " ", body[split:]]
            scope = scope.parent
    elif kind in ("call_expression", "macro_invocation") and start == end_line(node):
        if scope.type in ("expression_statement", "try_expression"):
            parsed = call(node, body)
            if parsed:
                family, cells = parsed
                kind = "indexed" if isinstance(family, tuple) else "call"
                scope = scope.parent.parent if scope.type == "try_expression" else scope.parent
    elif kind in ("field_declaration", "declaration", "preproc_def") and not rust and start == end_line(node):
        pivot = field(node, "value" if kind == "preproc_def" else "declarator")
        if pivot and pivot.type != "function_declarator" and not body.endswith("\\"):
            split = at(pivot, line) - len(indent)
            cells = [body[:split].rstrip() + " ", body[split:]]
    if cells and not any("\n" in value for value in cells):
        yield Row(start, scope.id, kind, indent, cells, end_line(node), family)


def indent_calls(source):
    """Anchor wrapped arguments and method chains to the formatted RHS."""
    lines = source.split("\n")
    for node in walk(parse(source, True)):
        if node.type == "let_declaration":
            value = field(node, "value")
        elif node.type == "assignment_expression":
            value = field(node, "right")
        else:
            continue
        start, end = line_number(node), end_line(node)
        if not value or line_number(value) != start or end_line(value) != end or start == end:
            continue
        call = value
        while call.type in ("try_expression", "await_expression"):
            call = call.named_children[0]
        if call.type != "call_expression":
            continue
        header = lines[start]
        base = len(header) - len(header.lstrip())
        if base != at(node, header) or any(
                part.type.endswith(("literal", "comment")) and line_number(part) != end_line(part)
                for part in walk(value)):
            continue
        column = at(value, header)
        tail = lines[start + 1:end + 1]
        # Rustfmt already indents the children one level relative to the
        # statement. Shift the whole subtree, including its closing delimiter.
        first = next((line for line in tail if line.strip()), "")
        if len(first) - len(first.lstrip()) >= column + 4:
            continue
        shift = column - base
        if any(len(line) + shift > LIMIT for line in tail):
            shift = 4
            if any(len(line) + shift > LIMIT for line in tail):
                continue
            lines[start] = header[:column].rstrip() + "\n" + " " * (base + shift) + header[column:]
        lines[start + 1:end + 1] = [" " * shift + line if line else "" for line in tail]
    return "\n".join(lines)


def columns(source, rust=True):
    root = parse(source, rust)
    lines = source.split("\n")
    rows = []
    for node in walk(root):
        if node.type in ("enum_variant_list", "enumerator_list"):
            align_enum(node, lines)
        else:
            rows.extend(recognize(node, lines, rust))
    layout(lines, [row for row in rows if row.kind != "indexed"])
    layout(lines, [row for row in rows if row.kind == "indexed"])
    if rust:
        return indent_calls("\n".join(alternatives(root, lines, source.split("\n"))))
    return "\n".join(lines)


def missing_breaks(source, rust):
    """Inspect definition siblings, including any leading docs or attributes."""
    definitions = {"function_item", "struct_item", "enum_item", "impl_item", "trait_item",
                   "union_item", "mod_item", "function_definition", "macro_definition"}
    for node in walk(parse(source, rust)):
        if node.type not in definitions | ITEMS:
            continue
        first = node
        previous = first.prev_named_sibling
        while previous and previous.type in ("attribute_item", "line_comment", "block_comment", "comment"):
            if end_line(previous) + 1 != line_number(first):
                break
            first, previous = previous, previous.prev_named_sibling
        if (previous and previous.type in definitions and text(previous).endswith("}")
                and end_line(previous) + 1 == line_number(first)):
            yield line_number(first)


def block_kind(node):
    """Recognize a multiline control step without descending into its body."""
    if node.type == "match_arm":
        return "arm" if line_number(node) != end_line(node) else None
    if node.type == "expression_statement":
        node = node.named_children[0]
    if node.type in ("let_declaration", "assignment_expression"):
        node = field(node, "value" if node.type == "let_declaration" else "right")
    if not node or line_number(node) == end_line(node):
        return None
    if node.type in ("if_expression", "match_expression", "for_expression",
                     "while_expression", "loop_expression", "block"):
        return node.type
    return None


def separate_steps(source):
    """Separate siblings only. Keep comments and attributes with their step."""
    lines = source.split("\n")
    breaks = set()
    for parent in walk(parse(source, True)):
        if parent.type not in ("block", "match_block"):
            continue
        previous = previous_kind = first = None
        for node in parent.named_children:
            if node.type in ("line_comment", "block_comment", "attribute_item"):
                if previous and line_number(node) == end_line(previous):
                    previous = node  # Trailing comment belongs to the previous step.
                elif first is None:
                    first = node
                continue
            kind = block_kind(node)
            start = line_number(first or node)
            if previous and (kind or previous_kind) and end_line(previous) + 1 == start:
                breaks.add(start)
            previous, previous_kind, first = node, kind, None
    for index in breaks:
        lines[index] = "\n" + lines[index]
    return "\n".join(lines)


def format_once(source, rust):
    if rust:
        result = subprocess.run(
            ["rustfmt", "--edition", "2024", "--config", "skip_children=true"],
            input=source, text=True, capture_output=True, cwd=ROOT / "crates/core",
        )
        if result.returncode:
            raise ValueError(result.stderr.strip())
        source = separate_steps(result.stdout)
    return columns(source, rust)


def checked(source, rust):
    expected = format_once(source, rust)
    verify(source, expected, rust)
    if format_once(expected, rust) != expected:
        raise ValueError("second formatting pass changed the output")
    return expected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="apply verified formatting in place")
    args = parser.parse_args()
    pending = {}
    failed = False
    for path in sources():
        source = path.read_text(encoding="utf-8")
        rust = path.suffix == ".rs"
        clang_only = not rust and ("m0-link" in path.parts or path.parent.name == "quality")
        try:
            expected = source if clang_only else checked(source, rust)
            for index in missing_breaks(expected, rust):
                print(f"{path.relative_to(ROOT)}:{index + 1}: separate definitions with a blank line")
                failed = True
            if expected != source:
                pending[path] = expected
        except ValueError as error:
            print(f"{path.relative_to(ROOT)}: {error}")
            failed = True
    if failed:
        raise SystemExit(1)
    if pending and not args.write:
        for path in pending:
            print(f"{path.relative_to(ROOT)}: run readability.py --write")
        raise SystemExit(1)
    for path, expected in pending.items():
        path.write_text(expected, encoding="utf-8")


if __name__ == "__main__":
    main()
