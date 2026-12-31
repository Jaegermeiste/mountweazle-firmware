# SPDX-License-Identifier: MIT
"""Small regressions for the layout pass following rustfmt."""
import re
import unittest
from unittest.mock import patch

from readability import ROOT, checked, columns, missing_breaks, separate_steps, sources
from source_structure import field, line_number, parse, verify, walk


def fragment(body, prefix="fn test() {", suffix="}"):
    source = prefix + "\n" + body + "\n" + suffix
    result = columns(source)
    verify(source, result, True)
    return result[len(prefix) + 1:-len(suffix) - 1]


def table(body):
    return fragment(body, "const DATA: &[u8] = &[", "];")

CORE = ROOT / "crates/core/src"


class EnumLayout(unittest.TestCase):
    def test_mixed_table_expected_columns(self):
        source = """#[rustfmt::skip]
enum Key {
    Valid=1, // present
    // UNUSED: Longer=23, // still  inactive
    // UNUSED: 24-25 reserved
    // Keep  spacing = here
    #[cfg(test)]
    A = -2, // last
}
"""
        expected = """#[rustfmt::skip]
enum Key {
               Valid  =  1, // present
    // UNUSED: Longer = 23, // still  inactive
    // UNUSED: 24-25 reserved
    // Keep  spacing = here
    #[cfg(test)]
               A      = -2, // last
}
"""
        self.assertEqual(checked(source, True), expected)
        self.assertEqual(checked(expected, True), expected)

    def test_c_and_plain_rust_discriminants(self):
        rust = "enum Kind {\n    A = 1,\n    Longer = 12,\n}\n"
        expected = "enum Kind {\n    A      =  1,\n    Longer = 12,\n}\n"
        self.assertEqual(checked(rust, True), expected)
        c = "enum {\n    A=1,\n    Longer=12,\n    End = Longer + 1\n};\n"
        expected = "enum {\n    A      =  1,\n    Longer = 12,\n    End    = Longer + 1\n};\n"
        self.assertEqual(checked(c, False), expected)

    def test_implicit_values_preserve_explicit_columns(self):
        for rust, end in ((True, "}"), (False, "};")):
            source = "enum Result {\n    Started = 1,\n    Busy,\n    OK = 0x42,\n" + end + "\n"
            expected = source.replace("OK =", "OK      =")
            self.assertEqual(checked(source, rust), expected)
            self.assertEqual(checked(expected, rust), expected)

    def test_comment_safety_and_boundaries(self):
        source = """// UNUSED: Outer=2,
enum Flag {
    Active = 0,
    // UNUSED: Off = 1, // note  here
    // UNUSED: 0x02-0xff reserved
    Payload(u8),
    Other,
}
"""
        result = columns(source)
        verify(source, result, True)
        for before, after in [("Outer=", "Outer ="), ("note  here", "note here"),
                              ("0xff reserved", "0xff  reserved"), ("Off", "O ff")]:
            with self.assertRaises(ValueError):
                verify(source, source.replace(before, after), True)
        self.assertIn("    Payload(u8),\n    Other,", result)
        self.assertTrue(result.startswith("// UNUSED: Outer=2,"))

    def test_long_note_never_suppresses_the_table(self):
        note = "// " + "a" * 100
        source = "enum E {\n    A = 1, " + note + "\n    Longer = 2,\n}\n"
        self.assertIn("    A      = 1, " + note, columns(source))
        with self.assertRaisesRegex(ValueError, "shorter row"):
            columns(source.replace("Longer", "X" * 100))

    def test_catalogue_repairs_and_preserves_layout(self):
        # Read independent column positions from the real registries. Corrupt
        # both active and inactive padding so a no-op formatter cannot pass.
        source = (CORE / "sense.rs").read_text()
        for name in ("SenseKey", "Asc", "Ascq"):
            with self.subTest(name=name):
                body = source.split("pub enum " + name + " {")[1].split("}")[0]
                rows = list(re.finditer(
                    r"^(?: +(?:// UNUSED: +)?)(\w+) +(=) +(\w+)(,)(?: +(//.*))?$",
                    body, re.MULTILINE))
                self.assertEqual(len(rows), body.count("="))
                self.assertGreater(len(rows), 1)
                for part in (1, 2, 4, 5):
                    positions = {row.start(part) - row.start() for row in rows if row[part]}
                    self.assertLessEqual(len(positions), 1, (part, positions))
                damaged = re.sub(r" += +", "=", body)
                self.assertNotEqual(damaged, body)
                fixture = "#[rustfmt::skip]\npub enum " + name + " {" + body + "}\n"
                self.assertEqual(checked(fixture.replace(body, damaged), True), fixture)
                self.assertEqual(checked(fixture, True), fixture)

    def test_project_discriminant_positions(self):
        # Independently inspect source positions, without the layout recognizer.
        for path in sources():
            rust = path.suffix == ".rs"
            source = path.read_text()
            for node in walk(parse(source, rust)):
                if node.type not in ("enum_variant_list", "enumerator_list"):
                    continue
                if node.start_point.row == node.end_point.row:
                    continue
                operators = [token.start_point.column for entry in node.named_children
                             if field(entry, "value") for token in entry.children if token.type == "="]
                self.assertLessEqual(len(set(operators)), 1, (path, line_number(node) + 1, operators))


class ManualTables(unittest.TestCase):
    """Assert the actual columns of hand-maintained tables outside enum syntax."""

    def test_macro_columns(self):
        for filename, start, separator, fields in [
                ("sense.rs", "conditions!", "=>", 4), ("events.rs", "dictionary!", "=", 3)]:
            body = (CORE / filename).read_text().split(start + " {")[1].split("}")[0]
            rows = [line for line in body.splitlines() if separator in line]
            self.assertGreater(len(rows), 1)
            self.assertEqual(len({line.index(separator) for line in rows}), 1)
            columns = {tuple(m.end() for m in re.finditer(r"(?:=>|=|,) +", line.split('"')[0]))
                       for line in rows}
            self.assertEqual(len(columns), 1, filename)
            self.assertEqual(len(columns.pop()), fields)

    def test_levels_and_usb_descriptors(self):
        levels = (CORE / "console.rs").read_text().split("const LEVELS:")[1].split("];")[0]
        labels = [(line.index('"'), line.rindex(")")) for line in levels.splitlines()
                  if "Severity::" in line]
        self.assertGreater(len(labels), 1)
        self.assertEqual(len(set(labels)), 1)
        config = (CORE / "native_usb.rs").read_text().split("DIAGNOSTIC_CONFIG:")[1].split("];")[0]
        for prefix in ("9, 4,", "7, 5,"):
            rows = [line for line in config.splitlines() if line.strip().startswith(prefix)]
            self.assertGreater(len(rows), 1)
            # Endpoint and interface identifiers vary in length. Compare
            # the fields after the identifier up to the final packet/label.
            boundaries = {tuple(m.start() for m in re.finditer(",", line.split("//")[0]))[3:-1]
                          for line in rows}
            self.assertEqual(len(boundaries), 1, prefix)


class Readability(unittest.TestCase):
    def test_tuple_and_array_tables(self):
        text = '(READ, 8),\n(LONGER, 12),\n\n[1, 0x80],\n[10, 0],'
        expected = '(READ,    8),\n(LONGER, 12),\n\n[ 1, 0x80],\n[10,    0],'
        self.assertEqual(table(text), expected)
        self.assertEqual(table(expected), expected)
        nested = '(f(1, 2), "a,b"),\n(x, "c d"),'
        self.assertEqual(table(nested), nested.replace('x, ', 'x,       '))
        for separate in ["(a, b),\n(long, b, c),", "[a, b],\n(long, c),",
                         "(a, b),\n\n(long, c),"]:
            self.assertEqual(table(separate), separate)

    def test_c_definitions(self):
        text = "#define A 1\n#define MASK 0x80\n#define F(x) (x)\n#define B 2\n"
        self.assertEqual(columns(text, rust=False), text.replace("A 1", "A    1"))

    def test_local_bindings(self):
        text = "let a = 1;\nlet mut banana = 3127;\n\nlet b = 8;\n"
        self.assertEqual(columns(text), "let     a      =    1;\nlet mut banana = 3127;\n\nlet b = 8;\n")

    def test_visibility_and_types(self):
        text = "const X: u8 = 1;\npub const LONG: usize = X as usize;"
        self.assertEqual(columns(text), "    const X   : u8    = 1;\npub const LONG: usize = X as usize;")

    def test_documented_constants(self):
        source = ("pub const STREAM_BYTES: u32 = 128;\n\n"
                  "/// Start of the arena.\npub const BASE: u32 = STREAM_BYTES;\n"
                  "/// Available bytes.\npub const CAPACITY: usize = 42;")
        expected = ("pub const STREAM_BYTES: u32   = 128;\n\n"
                    "/// Start of the arena.\npub const BASE        : u32   = STREAM_BYTES;\n"
                    "/// Available bytes.\npub const CAPACITY    : usize = 42;")
        self.assertEqual(columns(source), expected)
        self.assertEqual(columns(expected), expected)
        self.assertEqual(columns("const A: u8 = 1;\n\nconst LONG: u8 = 2;"),
                         "const A   : u8 = 1;\n\nconst LONG: u8 = 2;")

    def test_wrapped_initializer(self):
        source = ('const FILE: &[u8; 11] = b"CONFIRM TXT";\npub const MSG: &[u8] =\n'
                  '    b"Do not change  this.\\r\\n";\nconst LONGER: u8 = 1;')
        expected = ('    const FILE  : &[u8; 11] = b"CONFIRM TXT";\npub const MSG   : &[u8]     =\n'
                    '    b"Do not change  this.\\r\\n";\n    const LONGER: u8        = 1;')
        self.assertEqual(columns(source), expected)

    def test_numeric_subgroups(self):
        text = "const A: u8 = 6;\nconst B: u8 = 12;\n\n// Commands\nconst READ: u8 = 0x28;"
        expected = "const A   : u8 =  6;\nconst B   : u8 = 12;\n\n// Commands\nconst READ: u8 = 0x28;"
        self.assertEqual(columns(text), expected)

    def test_aliases_share_item_columns(self):
        source = ("pub const PACKET: usize = 64;\npub type Rx = Ticket<1>;\n\n"
                  "pub type InTicket = Ticket<2>;\n\nconst CLEAR: u8 = 1;\nlet x = 3;")
        expected = ("pub const PACKET  : usize = 64;\npub type  Rx              = Ticket<1>;\n\n"
                    "pub type  InTicket        = Ticket<2>;\n\n    const CLEAR   : u8    = 1;\nlet x = 3;")
        self.assertEqual(columns(source), expected)
        self.assertEqual(columns(expected), expected)

    def test_conditions(self):
        source = "if a != FIRST\n    || second != NEXT\n    || !fits()\n{\n}"
        self.assertEqual(fragment(source),
                         "if      a      != FIRST\n    ||  second != NEXT\n    || !fits()\n{\n}")
        mixed = source.replace("|| !", "&& !")
        self.assertEqual(fragment(mixed), mixed)

    def test_prefixes_and_subtraction(self):
        source = "if !layout.bad()\n    || layout.valid()\n{\n}"
        result = fragment(source).splitlines()
        self.assertEqual(result[0].index("layout"), result[1].index("layout"))
        self.assertEqual(fragment("let a = -4;\nlet b = 7;"), "let a = -4;\nlet b =  7;")
        self.assertEqual(fragment("a = -delta;\nb = left - right;"),
                         "a = -delta;\nb =  left - right;")
        self.assertEqual(table("(-10, 1),\n(2, -3),"), "(-10,  1),\n(  2, -3),")

    def test_literals_and_comments(self):
        body = "\nlet a = 1;\nlet banana = 2;\nif x\n    || y\n{\n}\n"
        for opening, closing in [('"', '"'), ('br##"', '"##')]:
            source = 'let data = ' + opening + body + closing + ';'
            self.assertEqual(fragment(source), source)
        comment = "/* outer /* inner */" + body + "*/"
        self.assertEqual(fragment(comment), comment)

    def test_const_generic_parameters(self):
        for header, end in [("pub struct Pools<", ">;"), ("impl<", "> Pools {}"), ("fn open<", ">() {}")]:
            source = "    const CRITICAL_PAGES: usize,\n    const PAGE_BYTES: usize,"
            self.assertEqual(fragment(source, header, end), source.replace("PAGE_BYTES:", "PAGE_BYTES    :"))

    def test_fields_and_parameters(self):
        for start, end in [("fn plan(", ") {}"), ("struct Plan {", "}"), ("fn f() { Plan {", "} }")]:
            source = "    id: u8,\n    sectors: usize,"
            self.assertEqual(fragment(source, start, end), source.replace("id:", "id     :"))
        source = "    pub a: u8,\n    /// Kept with the field.\n    hidden: u32,"
        expected = source.replace("a:", "a     :").replace("    hidden:", "        hidden:")
        self.assertEqual(fragment(source, "struct Data {", "}"), expected)

    def test_assignments_and_match_arms(self):
        source = "self.id = 1;\nself.active = true;\nmatch input {\nX => one(),\nLong => two(),\n}"
        self.assertEqual(fragment(source), source.replace("id =", "id     =").replace("X =>", "X    =>"))

    def test_event_dictionary(self):
        source = "    Ready = 1, Usb, Info;\n    Retry = 0x102, Journal, Warning;"
        expected = "    Ready =     1, Usb,     Info;\n    Retry = 0x102, Journal, Warning;"
        self.assertEqual(fragment(source, "dictionary! {"), expected)
        self.assertEqual(fragment(source, "other! {"), source)

    def test_opcode_alternatives(self):
        source = ("    READY\n    | READ => SIX,\n    WRITE if !ufi => TEN,\n"
                  "    // Keep this comment.\n    FORMAT | SEND => TWELVE,\n    _ => error,")
        expected = ("      READY\n    | READ          => SIX,\n      WRITE if !ufi => TEN,\n"
                    "    // Keep this comment.\n      FORMAT\n    | SEND          => TWELVE,\n"
                    "      _             => error,")
        self.assertEqual(fragment(source, "fn f() { match code {", "} }"), expected)
        self.assertEqual(fragment("    READ\n    | WRITE,", "fn f() { match code { [", "..] => {} } }"),
                         "      READ\n    | WRITE,")
        expression = "    MASK\n    | FLAG;"
        self.assertEqual(fragment(expression), expression)

    def test_method_parentheses(self):
        body = "port.read(x);\nport.write(y);"
        self.assertEqual(fragment(body), body.replace("read(", "read ("))

    def test_call_arguments(self):
        text = 'send("a,b", a);\nsend(pair(1, 2), b);'
        self.assertEqual(fragment(text), text.replace('", a', '",      a'))
        for text in ["send(a, b);\n\nsend(long, c);", "send(a, b);\nsend(long);",
                     "send(a, b);\nsend(|x, y| x + y, c);"]:
            self.assertEqual(fragment(text), text)

    def test_chain_shares_comparison_column_across_long_operands(self):
        body = ("if incoming != context\n    || number(submission, BOOT) != boot\n"
                "    || number(submission, CONFIG) != active_generation\n{\n}")
        rows = fragment(body).splitlines()
        self.assertEqual({row.index("!=") for row in rows[:3]}, {rows[2].index("!=")})

    def test_adjacent_guards(self):
        text = "if a == 0 {\n    return;\n}\nif long == 0 {\n    return;\n}"
        self.assertEqual(fragment(text), text.replace("a ==", "a    =="))
        separate = text.replace("}\nif", "}\n\nif")
        self.assertEqual(fragment(separate), separate.replace("a ==", "a    =="))
        unrelated = text.replace("}\nif", "}\n// Next stage\nif")
        self.assertEqual(fragment(unrelated), unrelated)

    def test_wrapped_calls_follow_aligned_initializers(self):
        body = ("    let short = volume\n        .staged_file(request)\n        .map_err(error)?;\n"
                "    let submission_bytes = prepare_receipt(\n        request,\n        image,\n    )?;")
        result = fragment(body)
        rows = result.splitlines()
        parent = rows[0].index("volume")
        self.assertEqual(rows[3].index("prepare_receipt"), parent)
        for index in (1, 2, 4, 5):
            self.assertEqual(len(rows[index]) - len(rows[index].lstrip()), parent + 4)
        self.assertEqual(rows[6], " " * parent + ")?;")
        self.assertEqual(fragment(result), result)

    def test_wide_call_moves_below_equals(self):
        body = "    let submission_bytes = prepare(\n        " + "x" * 80 + ",\n    );"
        result = fragment(body)
        self.assertIn("=\n        prepare(\n            x", result)
        self.assertTrue(result.endswith("\n        );"))
        self.assertEqual(fragment(result), result)

    def test_indexed_receivers(self):
        body = ('out[..4].copy_from_slice(b"MWBK");\nout[HEADER..end].copy_from_slice(data);\n'
                'let crc = checksum(out);\nout[end..].copy_from_slice(&crc);')
        result = fragment(body)
        dots = [line.index(".copy_from_slice") for line in result.splitlines() if ".copy" in line]
        self.assertEqual(dots, [len("out[HEADER..end]")] * 3)
        self.assertEqual(fragment(body.replace("out[end..]", "other[end..]")).splitlines()[-1],
                         "other[end..].copy_from_slice(&crc);")

    def test_c_fields(self):
        source = "struct Gate {\n    bool valid;\n    uint32_t ticks;\n};\n"
        self.assertEqual(columns(source, rust=False), source.replace("bool ", "bool     "))

    def test_definition_boundary(self):
        self.assertEqual(list(missing_breaks("fn a() {}\n/// Purpose\n#[test]\nfn b() {}", True)), [1])
        self.assertEqual(list(missing_breaks("void a(void) {}\nstatic void b(void) {}", False)), [1])
        self.assertEqual(list(missing_breaks("fn a() {}\n\nimpl State {}", True)), [])
        self.assertEqual(list(missing_breaks("fn a() {\nif ready {}\nlet flag = true;\n}", True)), [])

    def test_control_steps_and_match_arms(self):
        expected = """fn read() {
    clear();

    match lba {
        0 => {
            fill();

            for field in fields {
                write(field);
            }

            finish();
        }

        1 => {
            read();

            if ready {
                send();
            }
        }

        2 => stop(),
        _ => {}
    }

    Ok(())
}
"""
        source = expected.replace("\n\n", "\n")
        self.assertEqual(separate_steps(source), expected)
        self.assertEqual(separate_steps(expected), expected)
        self.assertEqual(checked(source, True), expected)

    def test_control_comments_and_else(self):
        source = ("fn f() {\n    step(); // Done\n    // Check readiness\n"
                  "    if ready {\n        run();\n    } else {\n        wait();\n    }\n}")
        self.assertEqual(separate_steps(source), source.replace("Done\n", "Done\n\n"))

    def test_layout_budget(self):
        source = "const SHORT: usize = " + "X" * 74 + ";\nconst VERY_LONG_IDENTIFIER: usize = 20;\n"
        result = checked(source, True)
        self.assertTrue(all(len(line) <= 100 for line in result.splitlines()))
        self.assertEqual(checked(result, True), result)

    def test_mixed_values(self):
        source = "let x = 1;\nlet y = 123;\nlet z = other();"
        self.assertEqual(fragment(source), source.replace("= 1;", "=   1;"))

    def test_syntax_boundaries(self):
        source = 'send(g::<A, B>(1), a);\nsend(x, b);'
        self.assertEqual(fragment(source), source.replace("x, b", "x,            b"))
        with self.assertRaises(ValueError):
            columns("pub fn broken(")

    def test_reject_changes(self):
        for source, altered in [('const S: &str = "a b";', 'const S: &str = "ab";'),
                                ('// a b', '// ab'), ('fn a() {}', 'fn b() {}')]:
            with self.assertRaises(ValueError):
                verify(source, altered, True)
        with patch("readability.format_once", side_effect=["fn a() {}", "fn a() { }"]):
            with self.assertRaisesRegex(ValueError, "second formatting"):
                checked("fn a() {}", True)

if __name__ == "__main__":
    unittest.main()
