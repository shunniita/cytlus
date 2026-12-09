"""Reconstruct and freeze the Task 1 corpus from the pinned Git tree."""

import argparse
from collections import Counter
from itertools import batched
import json
from pathlib import Path, PurePosixPath
import re

from compat import INVENTORY, PROFILES, ROOT, START, digest
from match_patterns.freeze_inventory import STRINGS, git, rust_text as decode_rust_literal


CHECKED_SUITES = (
    "checked_addition", "checked_subtraction_negation", "checked_multiplication",
    "checked_division", "checked_remainder",
)
OPERATORS = ("<<", ">>")
CHECKED = re.compile(r"\bchecked_(?:add|sub|neg|mul|div|rem)\b")
PUBLIC_SHIFT = re.compile(r"\bchecked_(?:shl|shr)\b")
CYTLUS_TOKEN = re.compile(r'//[^\n]*|/\*[\s\S]*?(?:\*/|\Z)|"(?:\\.|[^"\\])*"|[A-Za-z_]\w*')
RELEVANT = re.compile(CHECKED.pattern + r"|<<|>>=?\s+(?=[\w(=-])")
PROGRAM = re.compile(r"\s*(?:(?://[^\n]*\n|#\[[^\n]*\]\s*)\s*)*(?:(?:pub|export)\s+)?(?:fn|const|import|enum|struct|extern)\b")
LITERAL = STRINGS.pattern
STRING_ROWS = re.compile(r"for \((?P<fields>\w+(?:, \w+)+)\) in \[(?P<rows>.*?)\] \{", re.S)


def at(source, offset):
    return source.count("\n", 0, offset) + 1


def source_text(path):
    text = git(ROOT, "show", f"{START}:{path}").decode("utf-8")
    return text.replace("\r\n", "\n") if path.endswith((".rs", ".md")) else text


def rust_text(match):
    escaped = match["escaped"]
    if escaped is not None and "\n" in escaped:
        # Rustの通常の文字列リテラルに含まれる実改行は、JSONではそのまま扱えない
        literal = re.sub(r"\\\n[ \t]*", "", escaped)
        return json.loads('"' + literal.replace("\n", r"\n") + '"')
    return decode_rust_literal(match)


def literals(source):
    return [rust_text(match) for match in STRINGS.finditer(source)]


def formats(source):
    for match in re.finditer(r"format!\(\s*(" + LITERAL + r")\s*,?\s*\)", source, re.S):
        yield match.start(), rust_text(match)


def string_rows(source, first_field):
    fields, rows = next(
        (match["fields"].split(", "), match["rows"]) for match in STRING_ROWS.finditer(source)
        if match["fields"].split(", ", 1)[0] == first_field
    )
    for values in batched(literals(rows), len(fields), strict=True):
        yield dict(zip(fields, values, strict=True))


def chunks(source):
    tests = list(re.finditer(r"(?m)^(?:    )?#\[test\]\n(?:    )?fn (\w+)", source))
    for match, end in zip(tests, [m.start() for m in tests[1:]] + [len(source)], strict=True):
        yield match.group(1), at(source, match.start()), source[match.start():end]


class Inventory:
    def __init__(self):
        self.entries = []
        self.exclusions = []

    def add(self, kind, origin, method, reason, entry, files, git_files=()):
        names = [name for name, text in files.items() if name.endswith(".cyt") and any(
            PUBLIC_SHIFT.fullmatch(token[0]) for token in CYTLUS_TOKEN.finditer(text)
        )]
        if names:
            self.exclude(origin, method, f"Uses the public checked shift name in {', '.join(names)}", entry)
            return
        self.entries.append(dict(
            kind=kind, origin=origin, method=method, reason=reason, entry=entry,
            files={
                name: dict(sha256=digest(text.encode("utf-8")), **(
                    {"source": name} if name in git_files else {"text": text}
                ))
                for name, text in sorted(files.items())
            },
        ))

    def exclude(self, origin, method, reason, entry):
        self.exclusions.append(dict(origin=origin, method=method, reason=reason, entry=entry))

    def single(self, kind, origin, method, reason, source, entry="main.cyt"):
        self.add(kind, origin, method, reason, entry, {entry: source})


def direct_inputs(inventory):
    tracked = git(ROOT, "ls-tree", "-r", "--name-only", START, "--", "tests", "examples").decode().splitlines()
    paths = [p for p in tracked if p.endswith(".cyt") and "/compat/" not in p
             and "/baseline/" not in p]
    sources = {path: source_text(path) for path in paths}
    sidecars = set(p for p in tracked if p.endswith(".c"))
    e2e = {path for path in sources if re.fullmatch(r"tests/e2e/cases/[^/]+\.cyt", path)}
    snapshots = {f"tests/e2e/cases/{PurePosixPath(p).stem}.cyt" for p in sidecars
                 if p.startswith("tests/snapshot/expected/")}
    if e2e != snapshots:
        raise ValueError("the E2E and snapshot sources diverged at the pinned revision")
    matrix = {f"tests/{suite}/matrix.cyt": f"tests/{suite}/run_matrix.ps1" for suite in CHECKED_SUITES}
    for path, source in sources.items():
        if path in e2e:
            kind = "e2e_snapshot"
            reason = "Shared input of tests/e2e/run_e2e.ps1 and tests/snapshot/run_snapshot.ps1"
        elif path in matrix:
            kind = "file"
            reason = f"Existing checked arithmetic matrix input from {matrix[path]}"
        elif CHECKED.search(source) or re.search(r"\s(?:<<|>>)\s*=?", source):
            kind = "file"
            reason = "Tracked input exercising a bare shift or an existing checked operation"
        else:
            continue
        support = set()
        add_imports(path, sources, support)
        support.discard(path)
        sibling_c = str(PurePosixPath(path).with_suffix(".c"))
        files = {name: sources[name] for name in (path, *sorted(support))}
        if sibling_c in sidecars:
            files[sibling_c] = source_text(sibling_c)
        if path in matrix:
            driver = str(PurePosixPath(path).with_name("driver.c"))
            files[driver] = source_text(driver)
        inventory.add(kind, path, "Pinned Git blobs at original relative paths", reason, path, files, files)


def add_imports(entry, sources, support):
    # 開始版の比較入力には、1行に複数のimport文を書いたケースがある
    for module in re.findall(r"\bimport\s+([A-Za-z_]\w*)\s*;", sources[entry]):
        name = str(PurePosixPath(entry).with_name(module + ".cyt"))
        if name != entry and name not in support and name in sources:
            support.add(name)
            add_imports(name, sources, support)


def checked_rust(inventory, suite):
    path = f"tests/{suite}.rs"
    source = source_text(path)
    for name, line, body in chunks(source):
        origin = f"{path}:{line} ({name})"
        if "let source = r" in body:
            match = re.search(r"let source = (" + LITERAL + ");", body, re.S)
            inventory.single("rust", origin, "Decode the Rust source literal", "Existing checked operation", rust_text(match))
        if "let mut " in body and "std" in body and "add_file(" in body and "format!(" not in body:
            files = {
                m[1]: rust_text(m)
                for m in re.finditer(r'add_file\(\s*"([a-z]+\.cyt)",\s*(' + LITERAL + r")\s*,?\s*\)", body, re.S)
            }
            inventory.add("rust", origin, "Decode the add_file literals in their original layout",
                          "Existing explicit module graph", "main.cyt", files)
        for _, template in formats(body):
            if not template.startswith("import std;") or "fn main()" not in template:
                continue
            field = next((field for field in ("expression", "declaration") if "{" + field + "}" in template), None)
            if field:
                for values in string_rows(body, field):
                    inventory.single("rust", origin, f"Expand format! for the test's {field} tuple",
                                     "Existing checked call diagnostic", template.format(**values))
        if "direct_import" in name:
            checked_imports(inventory, suite, origin, body)
    if suite == "checked_addition":
        match = re.search(r"const EXAMPLE: &str = (" + LITERAL + ");", source, re.S)
        inventory.single("rust", f"{path}:{at(source, match.start())}", "Decode EXAMPLE",
                         "Checked addition with the bundled Option", rust_text(match))


def checked_imports(inventory, suite, origin, body):
    reason = "Direct, indirect, and shadowed std import diagnostics"
    if suite == "checked_addition":
        source = next(text for text in literals(body) if text.startswith("fn main()"))
        counts = next(text for text in literals(body) if text.startswith("import std; pub fn count"))
        std = next(text for text in literals(body) if text.startswith("pub enum Option"))
        inventory.single("rust", origin, "Decode no_import", reason, source)
        inventory.add("rust", origin, "Expand root_without_std and decode counts.cyt", reason,
                      "main.cyt", {"main.cyt": f"import counts; {source}", "counts.cyt": counts})
        inventory.add("rust", origin, "Expand shadow and decode std.cyt", reason,
                      "local.cyt", {"local.cyt": f"import std; {source}", "std.cyt": std})
        return
    std = next(text for text in literals(body) if text.startswith("pub enum Option"))
    helper = next(text for text in literals(body) if text.startswith("import std; pub fn value"))
    if suite == "checked_subtraction_negation":
        template = next(template for _, template in formats(body) if "{call}" in template)
        inputs = [template.format(call=text) for text in literals(body) if CHECKED.match(text) and text.endswith(")")]
    else:
        inputs = [next(text for text in literals(body) if text.startswith("fn main()"))]
    for source in inputs:
        inventory.single("rust", origin, "Restore the body used without imports", reason, source)
        inventory.add("rust", origin, "Expand source for indirect import", reason,
                      "main.cyt", {"main.cyt": f"import helper; {source}", "helper.cyt": helper})
        inventory.add("rust", origin, "Expand source for local std", reason,
                      "main.cyt", {"main.cyt": f"import std; {source}", "std.cyt": std})


def shift_rust(inventory):
    for path, filename in {
        "tests/arithmetic_checks.rs": "test.cyt",
        "tests/bitwise_checks.rs": "test.cyt",
        "tests/compile_time_functions.rs": "declarations.cyt",
        "tests/freestanding_profile.rs": "t.cyt",
        "tests/compound_assignment.rs": "main.cyt",
        "tests/generic_types_contract.rs": "main.cyt",
        "tests/saturating/constants.rs": "bad.cyt",
        "src/parser.rs": "main.cyt",
        "src/semantic.rs": "main.cyt",
        "src/semantic/evaluation.rs": "main.cyt",
        "src/semantic/generic_types/functions/builtin_bounds_tests.rs": "main.cyt",
        "src/semantic/generic_types/functions/tests.rs": "main.cyt",
    }.items():
        source = source_text(path)
        for match in STRINGS.finditer(source):
            if not RELEVANT.search(match[0]):
                continue
            text = rust_text(match)
            if PROGRAM.match(text) and RELEVANT.search(text) and "{operator}" not in text:
                inventory.single("rust", f"{path}:{at(source, match.start())}",
                                 "Decode the Rust string literal", "Existing checked operation or shift case", text, filename)

    path = "tests/arithmetic_checks.rs"
    source = source_text(path)
    for offset, template in formats(source):
        if template.startswith("fn ") and "{operator}" in template:
            for operator in OPERATORS:
                inventory.single("rust", f"{path}:{at(source, offset)}",
                                 f"Expand format! with operator={operator}", "Existing lowering to cytlus_checked_shl/shr",
                                 template.format(operator=operator), "test.cyt")

    wrapping_cases(inventory)
    embedded_format_cases(inventory)
    parser_shift_cases(inventory)
    reserved_checked_add_cases(inventory)


def embedded_format_cases(inventory):
    cases = (
        ("src/checked_operations.rs", "only_calls_without_type_arguments_attach_checked_helpers",
         "call", ("checked_add::<i32>(1, 2)", "checked_add(1, 2)")),
        ("src/semantic/generic_types/functions/builtin_bounds_tests.rs", "ordering_guarantees_do_not_change_checked_integer_calls",
         "call", ("checked_add(1i8, 2i16)", "checked_neg(1u8)")),
        ("src/semantic/traits/arithmetic_bounds_tests/declarations.rs", "arithmetic_bounds_leave_other_numeric_restrictions_in_place",
         "expression", ("x << y", "checked_add(x, y)")),
        ("src/semantic/generic_types/functions/tests.rs", "opaque_values_cannot_supply_concrete_categories",
         "body", ("x << x;",)),
        ("tests/method_syntax.rs", "trait_signatures_and_impl_functions_reject_reserved_declaration_names",
         "name", ("checked_add",)),
    )
    for path, name, field, arguments in cases:
        line, body = next((line, body) for test, line, body in chunks(source_text(path)) if test == name)
        start, template = next((start, template) for start, template in formats(body)
                               if PROGRAM.match(template) and "{" + field + "}" in template)
        for argument in arguments:
            if argument not in literals(body):
                raise ValueError(f"missing source argument in {path}: {argument}")
            inventory.single("rust", f"{path}:{line + at(body, start) - 1}",
                             f"Expand format! with {field}={argument}", "Existing checked operation or shift case",
                             template.format(**{field: argument}))


def parser_shift_cases(inventory):
    path = "src/parser.rs"
    source = source_text(path)
    template = next(template for _, template in formats(source) if template.startswith("fn main() {{ let value = {source}"))
    for call in re.finditer(r"assert_let_shapes\(&\[(.*?)\]\);", source, re.S):
        rows = STRINGS.finditer(call[1])
        for expression, _ in batched(rows, 2, strict=True):
            text = rust_text(expression)
            if RELEVANT.search(text):
                line = at(source, call.start(1) + expression.start())
                inventory.single("rust", f"{path}:{line}", "Expand the assert_let_shapes input",
                                 "Existing parser shift precedence case", template.format(source=text))


def reserved_checked_add_cases(inventory):
    path = "tests/reserved_overflow_names.rs"
    source = source_text(path)
    for offset, template in formats(source):
        if not PROGRAM.match(template):
            continue
        program = template.format(name="checked_add", prefix="checked_")
        line = at(source, offset)
        filename = "reserved-overflow.cyt"
        if template == "fn {name}() {{}}\n":
            filename = "reserved-checked_add.cyt"
        inventory.single("negative", f"{path}:{line}", "Expand the checked_add reservation input",
                         "Existing checked operation name reservation", program, filename)


def wrapping_cases(inventory):
    path = "tests/wrapping_checks.rs"
    for name, line, body in chunks(source_text(path)):
        origin = f"{path}:{line} ({name})"
        if name == "diagnostic_contracts_prevent_c_generation":
            template = next(template for _, template in formats(body) if template.startswith("fn "))
            for row in string_rows(body, "expr"):
                expression = row["expr"]
                if expression.startswith("checked_shl("):
                    inventory.exclude(origin, f"Expand diagnostic input with {expression}",
                                      "Public checked_shl reservation control, to be replaced with checked_pow in Task 2.1",
                                      "wrapping.cyt")
                else:
                    inventory.single("negative", origin, f"Expand diagnostic input with {expression}",
                                     "Existing wrapping or reserved-name rejection",
                                     template.format(expr=expression), "wrapping.cyt")
        if name == "wrapping_calls_are_not_folded_and_keep_existing_checks":
            template = next(template for _, template in formats(body) if template.startswith("fn "))
            expression = next(text for text in literals(body) if " << " in text)
            inventory.single("rust", origin, "Expand the i8 shift tuple", "Existing shift and wrapping call",
                             template.format(ty="i8", expr=expression), "wrapping.cyt")

    inventory.exclude("src/semantic/typing.rs:8408 (unlisted_overflow_style_names_stay_undefined)",
                      'format!("{name}(1, 2)") with name=checked_shl',
                      "Public checked_shl reservation control, to be replaced with checked_pow in Task 2.1",
                      "checked_shl(1, 2)")


def runner_inputs(inventory):
    path = "tests/type_diagnostics.rs"
    for name, line, body in chunks(source_text(path)):
        if "shift" not in name:
            continue
        origin = f"{path}:{line} ({name})"
        templates = [template for _, template in formats(body)]
        for operator, stem in zip(("<<", ">>"), ("shl", "shr"), strict=True):
            for program, filename in shift_diagnostic_cases(name, templates, operator, stem):
                inventory.single("runner", origin, "Expand the format! rows written by run(source, stem)",
                                 "Existing CLI shift case", program, filename + ".cyt")
    compound_integer_runner(inventory)


def shift_diagnostic_cases(name, templates, operator, stem):
    source_lines = [t for t in templates if t.startswith("    ") and ";" in t]
    programs = [t for t in templates if PROGRAM.match(t)]
    stems = [t for t in templates if t.startswith("shift_")]
    if not programs:
        raise ValueError(f"no CLI templates recovered from {name}")
    if name == "compound_shift_assignments_reach_semantic_analysis":
        operator += "="
    values = dict(operator=operator, stem=stem)
    if name.startswith("aggregate_shift"):
        for program, case_name in zip(programs, ("struct", "array"), strict=True):
            yield program.format(**values), stems[0].format(case_name=case_name, **values)
        return
    if "float_shift" in name:
        for left, right, case_name in (
            ("1.0", "2.0", "float64"), ("1.0f32", "2.0f32", "float32"),
            ("1", "2.0", "mixed_right"), ("1.0", "2", "mixed_left"),
        ):
            line = source_lines[0].format(left=left, right=right, **values)
            yield programs[0].format(source_line=line), stems[0].format(case_name=case_name, **values)
        yield programs[1].format(source_line=source_lines[1].format(**values)), stems[1].format(**values)
        return
    rows = [dict(values, count=count) for count in (40, 50)] if "pending_shift_counts_default" in name else [values]
    for row in rows:
        if source_lines:
            row = dict(row, source_line=source_lines[0].format(**row))
        for program, filename in zip(programs, stems, strict=True):
            yield program.format(**row), filename.format(**row)


def compound_integer_runner(inventory):
    path = "tests/compound_assignment.rs"
    source = source_text(path)
    offset = source.index("fn run_integer_operators")
    function = source[offset:source.index("\nfn ", offset + 1)]
    steps = re.findall(r'\("([^"]+)", (\d+), (\d+)\)', function)
    initialize, apply = [template for _, template in formats(function)]
    start = next(text for text in literals(function) if text.startswith("fn main()"))
    end = next(text for text in literals(function) if text.startswith("return 0;"))
    for group in re.findall(r"run_integer_operators\(&\[(.*?)\]\)", source):
        types = literals(group)
        lines = [start]
        for index, ty in enumerate(types):
            lines.append(initialize.format(ty=ty))
            for step, (operator, operand, expected) in enumerate(steps, 1):
                lines.append(apply.format(ty=ty, operator=operator, operand=operand, expected=expected,
                                          failure=index * len(steps) + step))
        lines.append(end)
        inventory.single("runner", f"{path}:{at(source, offset)}",
                         f"Expand the integer operator loop with {', '.join(types)}", "Generated shift assignment input",
                         "".join(lines))


def guides(inventory):
    path = "docs/LANGUAGE_SPEC.md"
    source = source_text(path)
    for match in re.finditer(r"(?m)^```cytlus\n(.*?)^```[ \t]*$", source, re.S):
        program = match[1]
        if not RELEVANT.search(program):
            continue
        before = source[:match.start()]
        marker = re.search(r"<!-- compound-assignment-example: ([a-z0-9-]+) -->\n$", before)
        heading = re.findall(r"(?m)^#+ .+$", before)[-1]
        entry = f"{marker[1]}.cyt" if marker else "main.cyt"
        inventory.single("guide", f"{path}:{at(source, match.start())} ({heading})",
                         "Extract the complete Cytlus fence including its trailing newline",
                         "Existing guide example or rejection involving checked arithmetic or shifts", program, entry)


def freeze(destination):
    inventory = Inventory()
    direct_inputs(inventory)
    for suite in CHECKED_SUITES:
        checked_rust(inventory, suite)
    shift_rust(inventory)
    runner_inputs(inventory)
    guides(inventory)
    inventory.single("filter_control", "Task 1.3", "Literal fixture", "Public names occur only in comments",
                     "// checked_shl(1, 2);\n/* checked_shr(1, 2); */\nfn main() -> i32 { return 42; }\n")
    inventory.single("filter_control", "Task 1.3", "Literal fixture", "Public names occur only inside identifiers",
                     "fn my_checked_shl() -> i32 { return 42; }\nfn main() -> i32 { let checked_shr_value = my_checked_shl(); return checked_shr_value; }\n")
    counts = dict(sorted(Counter(entry["kind"] for entry in inventory.entries).items()))
    data = dict(start_commit=START, profiles=PROFILES, counts=counts, entries=inventory.entries, exclusions=inventory.exclusions)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with destination.open("x", encoding="utf-8", newline="\n") as output:
        output.write(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
    print(f"{sum(counts.values())} inputs: {counts}; {len(inventory.exclusions)} excluded")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=INVENTORY)
    freeze(parser.parse_args().output)
