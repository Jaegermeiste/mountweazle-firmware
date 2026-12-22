# SPDX-License-Identifier: MIT
"""Syntax boundaries and preservation checks for the host formatter."""
import re

from tree_sitter import Language, Parser
import tree_sitter_c
import tree_sitter_rust

PARSERS = {rust: Parser(Language(grammar.language())) for rust, grammar in
           ((True, tree_sitter_rust), (False, tree_sitter_c))}


def parse(text, rust):
    data = text.encode()
    parser = PARSERS[rust]
    root = parser.parse(data).root_node
    if not rust and root.has_error and b"#define WINDOW __attribute__" in data:
        # Tree-sitter does not expand the SRAM probe's section attributes.
        # Mask only these annotations in the parser view, preserving offsets.
        attributes = rb'(?m)(?:^|(?<=^static ))WINDOW |__attribute__\(\(section\("[.\w]+"\)\)\)(?= =)'
        data = re.sub(attributes, lambda m: b" " * len(m[0]), data)
        root = parser.parse(data).root_node
    if root.has_error:
        node = root
        while bad := next((child for child in node.children if child.has_error), None):
            node = bad
        raise ValueError(f"cannot parse line {node.start_point.row + 1}")
    return root


# Capture the entire trailing note so even its internal spaces remain exact.
UNUSED_VARIANT = re.compile(
    r"// UNUSED: +([A-Za-z_]\w*) *= *(-?(?:0[xX][\da-fA-F_]+|\d[\d_]*)) *(,) *(//.*)?"
)


def signature(node):
    """Keep syntax, punctuation, literal contents and comments byte exact."""
    if node.type == "line_comment" and node.parent.type == "enum_variant_list":
        match = UNUSED_VARIANT.fullmatch(text(node))
        if match and (not node.prev_sibling or end_line(node.prev_sibling) < line_number(node)):
            return node.type, match.groups()
    if not node.child_count or node.type.endswith(("literal", "comment")):
        return node.type, node.text
    return node.type, tuple(map(signature, node.children))


def verify(original, result, rust):
    # Includes text outside the tree, e.g. C section annotations.
    if (
            re.sub(r"[ \t\r\n]", "", original) != re.sub(r"[ \t\r\n]", "", result)):
        raise ValueError("non-whitespace edit")
    if signature(parse(original, rust)) != signature(parse(result, rust)):
        raise ValueError("syntax, literal, comment or token changed")


def walk(node):
    """Visit named syntax without interpreting string or comment contents."""
    yield node
    if not node.type.endswith(("literal", "comment")):
        for child in node.named_children:
            yield from walk(child)


def text(node):
    return node.text.decode() if node else ""


def field(node, name):
    return node.child_by_field_name(name)


def line_number(node):
    return node.start_point.row


def end_line(node):
    return node.end_point.row - (node.end_point.column == 0)


def arguments(node):
    """Read argument boundaries from syntax, including nested commas."""
    if node.type == "call_expression":
        node = field(node, "arguments")
    if node.type == "macro_invocation":
        # Rust macros have token trees, not a universal argument grammar.
        # Only format familiar assertion calls with a valid expression list.
        if text(field(node, "macro")) not in ("assert_eq", "assert_ne", "debug_assert_eq"):
            return None
        probe = PARSERS[True].parse(b"f" + node.named_children[-1].text + b";").root_node
        if probe.has_error:
            return None
        node = next((part for part in walk(probe) if part.type == "arguments"), None)
        if node is None:
            return None
    if any(part.type in ("line_comment", "block_comment", "comment", "closure_expression")
           for part in node.named_children):
        return None
    return [text(part) for part in node.named_children]
