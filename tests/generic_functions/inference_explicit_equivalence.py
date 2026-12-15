"""Compare inferred and explicit generic calls without building or changing fixtures.

From the repository root, run (the output directory must not exist):
    python3 -B tests/generic_functions/inference_explicit_equivalence.py \
        target/debug/cytlusc.exe /path/to/new-equivalence-results
Add --negative-control to change one explicit type argument, or
--negative-control-mixed to substitute the inferred conflict for the explicit
mismatch. Each control must independently fail in both profiles.
Both profiles, generated inputs, compiler outputs and commands are saved there.
Type arguments below come from fixture declarations and values, never generated C.
"""

import argparse
from datetime import datetime, timezone
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / 'tests/generic_functions'
PROFILES = {'hosted': [], 'freestanding': ['--freestanding']}
FUNCTION_TYPES = re.compile(r'::<[^<>\n]+>(?=\()')
ACCEPTED = {
    'matrix_support.first': ['T', 'i32'],
    'id': ['T', 'T', 'T', 'i32', 'i32'],
    'first': ['i32', 'i32', 'f64', 'i32'],
    'row': ['u8', 'u8'], 'concrete': ['i32'], 'forward': ['i32'],
    'mark': ['i32', 'i32'], 'std.min': ['u8', 'i32'],
    'std.unwrap_or': ['u8'], 'std.swap': ['i32'], 'std.max': ['u8'],
}
REJECTED = {
    'bound': {'add': ['bool']},
    'generic_literal': {'first': ['T', 'T', 'T'], 'mismatch': ['u8'],
                        'range': ['u8'], 'shift': ['u8']},
    'length': {'row': ['u8']},
    'move': {'id': ['[T; 1]'], 'outer': ['Owned']},
    'range': {'std.max': ['u8'], 'many': ['u8']},
    'shape': {'pair': ['u8'], 'see': ['u8', 'u8'], 'value': ['u8'],
              'option': ['u8']},
    'type_arguments': {'id': ['c_int', '(i32, i32)', '[(i32, i32); 1]']},
}
MIXED = 'inference_rejected_callable.cyt'
# Only these exact type syntax ranges may correspond to the inferred callee.
TYPE_DIAGNOSTICS = {
    'inference_rejected_move.cyt': {('id', '[T; 1]'): '[T; 1]'},
    'inference_rejected_type_arguments.cyt': {
        ('id', 'c_int'): 'c_int', ('id', '(i32, i32)'): '(i32, i32)',
        ('id', '[(i32, i32); 1]'): '(i32, i32)',
    },
}
DIAGNOSTIC = re.compile(
    r'error: ([^\n]+)\n +--> ([^\n]+):(\d+):(\d+)\n +\|\n'
    r' *(\d+) \| ([^\n]*)\n +\| ( *)(\^+)\n\n')
REQUEST = re.compile(r'requested at ([^\s()]+\.cyt):(\d+):(\d+)')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def insert_types(source, plan):
    edits = []
    for callee, types in plan.items():
        matches = list(re.finditer(r'(?<![\w.])' + re.escape(callee) + r'(?=\()', source))
        require(len(matches) == len(types), f'{callee}: call inventory changed')
        for match, type_args in zip(matches, types):
            edits.append({'start': match.start(), 'end': match.end(),
                          'callee': callee, 'types': type_args,
                          'text': '::<' + type_args + '>'})
    edits.sort(key=lambda edit: edit['end'])
    explicit, cursor, offset = '', 0, 0
    for edit in edits:
        explicit += source[cursor:edit['end']] + edit['text']
        edit['explicit_start'] = edit['end'] + offset
        offset += len(edit['text'])
        cursor = edit['end']
    return explicit + source[cursor:], edits


def strip_types(source):
    edits = []
    inferred, cursor = '', 0
    for match in FUNCTION_TYPES.finditer(source):
        prefix = source[:match.start()]
        callee = re.search(r'[\w.]+$', prefix)
        require(callee is not None, 'missing explicit callee')
        inferred += source[cursor:match.start()]
        edits.append((callee[0], match[0][3:-1]))
        cursor = match.end()
    inferred += source[cursor:]
    return inferred, edits


def make_cases():
    cases = {}
    matrix = (FIXTURES / 'matrix.cyt').read_text(encoding='utf-8')
    inferred, removed = strip_types(matrix)
    require(len(removed) == 18, 'matrix must transform all 18 function calls')
    plan = {}
    for callee, types in removed:
        plan.setdefault(callee, []).append(types)
    explicit, edits = insert_types(inferred, plan)
    require(explicit == matrix, 'matrix reconstruction changed constructors or other source')
    cases['matrix.cyt'] = (inferred, explicit, edits, None)
    source, removed = strip_types((FIXTURES / 'inference_accepted.cyt').read_text(encoding='utf-8'))
    require(removed == [('id', 'i32')], 'accepted explicit call inventory changed')
    explicit, edits = insert_types(source, ACCEPTED)
    cases['inference_accepted.cyt'] = (source, explicit, edits, None)
    oracle = json.loads((FIXTURES / 'inference/rejections.json').read_text(encoding='utf-8'))
    determined = [case for case in oracle if case['type_arguments_determined']]
    expected = {'inference_rejected_' + key + '.cyt' for key in REJECTED}
    require(len(determined) == 7 and {case['source'] for case in determined} == expected,
            'determined rejection inventory changed')
    mixed = [case for case in oracle if case['source'] == MIXED]
    require(len(mixed) == 1 and mixed[0]['type_arguments_determined'] is False,
            'mixed rejection inventory changed')
    for case in determined:
        name = case['source']
        source = (FIXTURES / name).read_text(encoding='utf-8')
        key = name.removeprefix('inference_rejected_').removesuffix('.cyt')
        explicit, edits = insert_types(source, REJECTED[key])
        cases[name] = (source, explicit, edits, case['diagnostics'])
    source = (FIXTURES / MIXED).read_text(encoding='utf-8')
    explicit, edits = insert_types(source, {'many': ['u8', 'u8', 'u8']})
    cases[MIXED] = (source, explicit, edits, mixed[0]['diagnostics'])
    require(all(edits for _, _, edits, _ in cases.values()), 'empty transformation')
    return cases


def position(source, line, column):
    lines = source.splitlines(keepends=True)
    require(1 <= line <= len(lines) and 1 <= column <= len(lines[line - 1].rstrip('\n')),
            f'invalid source position {line}:{column}')
    return sum(map(len, lines[:line - 1])) + column - 1


def line_column(source, offset):
    return source.count('\n', 0, offset) + 1, offset - source.rfind('\n', 0, offset)


def inferred_span(name, case, line, column, width):
    inferred, explicit, edits, _ = case
    start = position(explicit, line, column)
    end = start + width
    offset = 0
    for edit in edits:
        left = edit['explicit_start']
        right = left + len(edit['text'])
        if start >= right:
            offset += len(edit['text'])
            continue
        if end <= left:
            break
        syntax = TYPE_DIAGNOSTICS.get(name, {}).get((edit['callee'], edit['types']))
        require(syntax is not None, f'{name}: unexpected diagnostic overlaps inserted type arguments')
        syntax_start = left + 3 + edit['types'].index(syntax)
        require((start, end) == (syntax_start, syntax_start + len(syntax)),
                f'{name}: incorrect type syntax diagnostic span {line}:{column} width={width}')
        # Qualified calls are not used for type-syntax diagnostics in these fixtures.
        return (*line_column(inferred, edit['start']), len(edit['callee']))
    return (*line_column(inferred, start - offset), width)


def normalize_message(message, name, case, explicit):
    def requested(match):
        require(match[1] == name, 'unexpected requested-at file: ' + match[1])
        line, column = int(match[2]), int(match[3])
        if explicit:
            line, column, _ = inferred_span(name, case, line, column, 1)
        else:
            position(case[0], line, column)
        return f'requested at {name}:{line}:{column}'
    return REQUEST.sub(requested, message)


def check_type_syntax_span(name, case, index, line, column, width):
    require(index < len(case[3]), name + ': extra explicit diagnostic')
    expected_line, expected_column, _ = case[3][index]
    for edit in case[2]:
        syntax = TYPE_DIAGNOSTICS.get(name, {}).get((edit['callee'], edit['types']))
        if syntax is None or (expected_line, expected_column) != line_column(case[0], edit['start']):
            continue
        start = edit['explicit_start'] + 3 + edit['types'].index(syntax)
        require((line, column, width) == (*line_column(case[1], start), len(syntax)),
                name + ': diagnostic must underline the exact explicit type syntax')


def diagnostics(stderr, name, case, explicit):
    text = stderr.decode('utf-8').replace('\r\n', '\n')
    source = case[1 if explicit else 0]
    found, cursor = [], 0
    for match in DIAGNOSTIC.finditer(text):
        require(match.start() == cursor, f'{name}: unparsed diagnostic output')
        message, file, line, column, shown_line, excerpt, indent, marks = match.groups()
        line, column = int(line), int(column)
        require(file == name and int(shown_line) == line, f'{name}: incorrect diagnostic file/line')
        require(excerpt == source.splitlines()[line - 1], f'{name}: incorrect source excerpt')
        require(len(indent) == column - 1 and column - 1 + len(marks) <= len(excerpt),
                f'{name}: incorrect underline location/width')
        position(source, line, column)
        width = len(marks)
        if explicit:
            check_type_syntax_span(name, case, len(found), line, column, width)
            if name == 'inference_rejected_bound.cyt':
                # Legacy explicit bounds underline the entire call, not its type.
                # Keep both widths fixed; do not generalize this compatibility case.
                call = 'add::<bool>(true, false)'
                require(message == '`bool` does not satisfy built-in bound `Add`'
                        and (line, column, width) == (2, 13, len(call))
                        and excerpt[column - 1:column - 1 + width] == call,
                        name + ': explicit bound diagnostic span changed')
                width = len('add')
            else:
                line, column, width = inferred_span(name, case, line, column, width)
        found.append((normalize_message(message, name, case, explicit), file, line, column, width))
        cursor = match.end()
    require(found and cursor == len(text), f'{name}: empty or unparsed diagnostic output')
    return found


def compile_case(compiler, out, variant, profile, name):
    directory = out / 'inputs' / variant
    command = [str(compiler), *PROFILES[profile], name]
    started = datetime.now(timezone.utc).isoformat()
    before = time.monotonic()
    result = subprocess.run(command, cwd=directory, capture_output=True, timeout=60)
    log_name = variant + '-' + profile + '-' + name
    (out / (log_name + '.stdout')).write_bytes(result.stdout)
    (out / (log_name + '.stderr')).write_bytes(result.stderr)
    record = {'arguments': command, 'cwd': str(directory), 'started_utc': started,
              'seconds': time.monotonic() - before, 'exit': result.returncode}
    with (out / 'commands.jsonl').open('a', encoding='utf-8') as log:
        log.write(json.dumps(record) + '\n')
    return result


def compare(name, case, left, right, negative_control_mixed=False):
    if case[3] is None:
        require(left.returncode == right.returncode == 0 and left.stdout and right.stdout
                and not left.stderr and not right.stderr, name + ': expected acceptance with nonempty C')
        require(left.stdout == right.stdout, name + ': generated C bytes differ')
        return 0
    require(left.returncode == right.returncode == 1 and not left.stdout and not right.stdout,
            name + ': expected rejection exit 1 and no C from either variant')
    inferred = diagnostics(left.stderr, name, case, False)
    explicit = diagnostics(right.stderr, name, case, True)
    expected = [(reason.replace('@source@', name), name, line, column)
                for line, column, reason in case[3]]
    if name == 'inference_rejected_bound.cyt':
        require(len(inferred) == 1 and inferred[0][4] == len('add'),
                name + ': inferred bound diagnostic width changed')
    require([item[:4] for item in inferred] == expected,
            name + ': inferred diagnostics differ from fixed oracle: ' + repr(inferred))
    expected_explicit = inferred.copy()
    if name == MIXED:
        # Only the second call conflicts. Both spans use the original source coordinates.
        require(len(inferred) == len(explicit) == 4 and inferred[2][2:] == (5, 18, len('1u8')),
                name + ': inferred conflict span changed')
        expected_explicit[2] = ('expected `u8`, found `Unit`', name, 5, 10, len('unit()'))
        if negative_control_mixed:
            explicit[2] = inferred[2]
    require(expected_explicit == explicit, name + ': diagnostic text/position/width/order/count mismatch: '
            + repr({'inferred': inferred, 'explicit': explicit}))
    return len(inferred)


def run(compiler, out, negative_control, negative_control_mixed=False):
    out.mkdir(parents=True, exist_ok=False)
    cases = make_cases()
    if negative_control:
        name = 'inference_accepted.cyt'
        inferred, explicit, edits, oracle = cases[name]
        old = 'concrete::<i32>(42, 255)'
        require(explicit.count(old) == 1, 'negative control call inventory changed')
        explicit = explicit.replace(old, 'concrete::<i64>(42, 255)', 1)
        cases[name] = (inferred, explicit, edits, oracle)
    support = (FIXTURES / 'matrix_support.cyt').read_bytes()
    inputs = {}
    for index, variant in enumerate(('inferred', 'explicit')):
        directory = out / 'inputs' / variant
        directory.mkdir(parents=True)
        (directory / 'matrix_support.cyt').write_bytes(support)
        for name, case in cases.items():
            data = case[index].encode('utf-8')
            (directory / name).write_bytes(data)
            inputs[variant + '/' + name] = sha256(data).hexdigest()
        inputs[variant + '/matrix_support.cyt'] = sha256(support).hexdigest()
    revision = subprocess.run(['git', '-c', 'safe.directory=' + ROOT.as_posix(),
                               'rev-parse', 'HEAD'], cwd=ROOT, capture_output=True, check=True,
                              text=True).stdout.strip()
    manifest = {'source_revision': revision, 'compiler': str(compiler),
                'compiler_sha256': sha256(compiler.read_bytes()).hexdigest(),
                'negative_control': negative_control, 'inputs_sha256': inputs,
                'negative_control_mixed': negative_control_mixed,
                'transformed_calls': {name: len(case[2]) for name, case in cases.items()}}
    (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n', encoding='utf-8')
    observations = []
    try:
        for profile in PROFILES:
            for name, case in cases.items():
                left = compile_case(compiler, out, 'inferred', profile, name)
                right = compile_case(compiler, out, 'explicit', profile, name)
                record = {'source': name, 'profile': profile}
                try:
                    record.update(diagnostics=compare(name, case, left, right, negative_control_mixed),
                                  passed=True)
                except ValueError as error:
                    record.update(passed=False, error=str(error))
                    print('MISMATCH: ' + str(error), file=sys.stderr)
                observations.append(record)
        require(len(observations) == 20, 'incomplete comparison matrix')
        require(all(record['passed'] for record in observations), 'one or more comparisons differ')
        print(f'PASS equivalence cases={len(cases)} comparisons={len(observations)} '
              f'compiler_invocations={len(observations) * 2} logs={out}')
    finally:
        (out / 'results.json').write_text(json.dumps(observations, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('compiler', type=Path)
    parser.add_argument('output', type=Path)
    controls = parser.add_mutually_exclusive_group()
    controls.add_argument('--negative-control', action='store_true')
    controls.add_argument('--negative-control-mixed', action='store_true')
    args = parser.parse_args()
    try:
        run(args.compiler.resolve(), args.output.resolve(), args.negative_control,
            args.negative_control_mixed)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print('FAIL equivalence: ' + str(error), file=sys.stderr)
        sys.exit(1)
