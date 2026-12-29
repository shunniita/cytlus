"""Check the Cytlus examples in docs/TRAITS.md and docs/STD.md."""
import argparse
from dataclasses import dataclass
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

support = Path(__file__).resolve().parents[1] / 'test_support'
sys.path.insert(0, str(support))
from cargo_artifact import cytlusc_executable

root = Path(__file__).resolve().parents[2]
support_files = {
    'qualified-call': {'support.cyt': 'counter-trait'},
    'module_names': {'east.cyt': 'module_names-east', 'west.cyt': 'module_names-west'},
    'associated-import': {'support.cyt': 'associated-import-support'},
    'associated-private-function': {'support.cyt': 'associated-private-function-support'},
}
support_blocks = {name for files in support_files.values() for name in files.values()}
warnings = ['-pedantic-errors', '-Werror=implicit-function-declaration', '-Werror=unused-function',
            '-Werror=parentheses', '-Werror=unused-label', '-Wall', '-Wextra', '-Werror']
profiles = ('freestanding', 'hosted')
detailed_diagnostic = re.compile(
    r'(?P<reason>error: [^\n]+)\n'
    r' +--> (?P<filename>[a-z0-9_-]+\.cyt):(?P<line>[1-9][0-9]*):[1-9][0-9]*\n'
    r' +\|\n(?P=line) \| (?P<source>[^\n]*)\n +\| +\^+'
)


@dataclass(frozen=True)
class DocumentExamples:
    label: str
    required_accepted: str
    required_rejected: tuple[str, ...]
    detailed_prefixes: tuple[str, ...]
    stage_prefix: str
    marker_prefix: str = ''
    diagnostic_ranges: Path | None = None


traits_examples = DocumentExamples(
    label='traits',
    required_accepted='iterator-for-introduction',
    required_rejected=('iterator-for-missing-next', 'iterator-for-immutable-source', 'iterator-for-refutable-pattern'),
    detailed_prefixes=('associated-', 'arithmetic-bounds-', 'iterator-for-'),
    stage_prefix='associated-',
)
std_examples = DocumentExamples(
    label='std',
    required_accepted='std-core-introduction',
    required_rejected=('std-core-unresolved-type-args', 'std-core-inference-conflict',
                       'std-core-numeric-conflict', 'std-core-ord-bound',
                       'std-core-move-swap', 'std-core-overlapping-borrows'),
    detailed_prefixes=('std-core-',),
    stage_prefix='',
    marker_prefix='std-core-',
    diagnostic_ranges=root / 'tests/std_core_functions/docs/expected-diagnostics.json',
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_diagnostic_display(expected, text, directory, prefix, *, exact):
    rendered = []
    for diagnostic in expected:
        path = directory / diagnostic['filename']
        require(path.is_file(), f'{prefix}: unknown diagnostic source {path.name!r}')
        lines = path.read_text(encoding='utf-8').split('\n')
        line = int(diagnostic['line'])
        require(line <= len(lines) and lines[line - 1] == diagnostic['source'],
                f'{prefix}: diagnostic source differs from {path.name}:{line}')
        filename_start, filename_end = diagnostic.span('filename')
        rendered.append(diagnostic[0][:filename_start] + path.as_posix() + diagnostic[0][filename_end:])
    expected_text = '\n\n'.join(rendered)
    if os.name == 'nt':
        # The CLI entry and resolved imports can use different path separators.
        text = re.sub(r'^ +--> [^\n]+', lambda location: location[0].replace('\\', '/'), text, flags=re.M)
    actual = text if exact else text.rstrip('\n')
    if exact:
        expected_text += '\n\n'
    require(actual == expected_text,
            f'{prefix}: expected diagnostic display\n{expected_text}\ngot\n{text}')
    return [diagnostic['reason'] for diagnostic in expected]


def check_diagnostics(expected, stderr, directory, prefix, settings):
    text = stderr.decode('utf-8').replace('\r\n', '\n')
    if prefix.startswith(settings.detailed_prefixes):
        return check_diagnostic_display(expected, text, directory, prefix,
                                        exact=settings.diagnostic_ranges is not None)

    actual = re.findall(r'^(error:[^\n]*)(?:\n --> ([^\n]+))?', text, re.M)
    reasons = [reason for reason, _ in actual]
    expected_reasons = [reason for reason, _, _, _ in expected]
    require(reasons == expected_reasons,
            f'{prefix}: expected diagnostics {expected_reasons!r}, got {reasons!r}')
    for (_, filename, line, column), (_, location) in zip(expected, actual, strict=True):
        if filename:
            expected_location = f'{directory / filename}:{line}:{column}'
            require(location == expected_location,
                    f'{prefix}: expected diagnostic location {expected_location!r}, got {location!r}')
    return reasons


def read_examples(document, settings):
    text = document.read_text(encoding='utf-8')
    examples = list(re.finditer(r'^<!-- traits-example: ([a-z0-9_-]+) -->\n```cytlus\n(.*?)^```$', text, re.M | re.S))
    blocks = {example[1]: example[2] for example in examples}
    # io-example blocks are hosted-only and check stdout, so tests/io_print/docs.py owns them.
    # allocator-example blocks need leak checks and C callers, so tests/allocator/docs.py owns them.
    # The bytes example in STD.md is executed by tests/owned_string/docs.py via tests/owned_string.rs.
    owned_bytes = re.findall(r'^<!-- owned-string-example: bytes -->\n```cytlus$', text, re.M)
    require(len(owned_bytes) == text.count('<!-- owned-string-example:') == int(settings is std_examples),
            'expected the owned string bytes example only in STD.md')
    # owned-array-example blocks need release checks and C callers, so tests/owned_array/docs.py owns them.
    owned_arrays = re.findall(r'^<!-- owned-array-example: [a-z-]+ -->\n```cytlus$', text, re.M)
    require(len(owned_arrays) == text.count('<!-- owned-array-example:')
            and bool(owned_arrays) == (settings is std_examples),
            'expected marked owned array examples only in STD.md')
    require(examples and len(examples) == len(blocks) == text.count('<!-- traits-example:')
            == len(re.findall(r'^```cytlus\b', text, re.M)) - text.count('<!-- io-example:')
            - text.count('<!-- allocator-example:') - len(owned_bytes) - len(owned_arrays),
            'expected one unique traits-example marker for each Cytlus block')
    require(all(name.startswith(settings.marker_prefix) for name in blocks),
            f'{document.name}: each example ID must begin with {settings.marker_prefix}')
    for name, files in support_files.items():
        group = {name, *files.values()}
        require(not (group & blocks.keys()) or group <= blocks.keys(), f'{name}: missing module example blocks')

    accepted = {}
    rejected = {}
    for example in examples:
        name = example[1]
        if name in support_blocks:
            continue
        outcome = re.match(r'\n\n(?:終了コードは([0-9]+)です。|```text\n(.*?)\n```)(?=\n|$)',
                           text[example.end():], re.S)
        require(outcome is not None, f'{name}: missing expected exit code or diagnostics')
        if outcome[1] is not None:
            accepted[name] = int(outcome[1])
        elif name.startswith(settings.detailed_prefixes):
            diagnostics = [detailed_diagnostic.fullmatch(block) for block in outcome[2].split('\n\n')]
            require(all(diagnostics), f'{name}: expected diagnostic locations, source lines and caret ranges')
            rejected[name] = diagnostics
        else:
            diagnostics = re.findall(r'^(error: [^\n]+)(?:\n --> ([a-z0-9_-]+\.cyt):([1-9][0-9]*):([1-9][0-9]*))?$',
                                     outcome[2], re.M)
            require(diagnostics and len(outcome[2].splitlines()) == sum(1 + bool(file) for _, file, _, _ in diagnostics),
                    f'{name}: expected error lines with optional diagnostic locations')
            rejected[name] = diagnostics
    require(settings.required_accepted in accepted,
            f'{settings.required_accepted}: expected a required accepted example')
    for name in settings.required_rejected:
        require(name in rejected, f'{name}: expected a required rejected example')
    return blocks, accepted, rejected


def stage_example(out, name, blocks):
    directory = out / name
    directory.mkdir(parents=True)
    files = {'main.cyt': name, **support_files.get(name, {})}
    for filename, block in files.items():
        (directory / filename).write_text(blocks[block], encoding='utf-8', newline='\n')
    return directory / 'main.cyt'


def read_diagnostic_ranges(path, rejected):
    expected = json.loads(path.read_text(encoding='utf-8'))
    require(expected.keys() == rejected.keys(), f'{path}: expected ranges for each rejected example')
    for name, by_profile in expected.items():
        require(by_profile.keys() == set(profiles), f'{path}: {name}: expected ranges for both profiles')
    return expected


def check_observer(result, expected_ranges, reasons, directory, prefix):
    require(result.returncode == 0 and not result.stderr,
            f'{prefix}: diagnostic observer exited {result.returncode}: {result.stderr!r}')
    expected = ['rejected', [
        [reason.removeprefix('error: '), str(directory / filename), start, end]
        for reason, (filename, start, end) in zip(reasons, expected_ranges, strict=True)
    ]]
    actual = json.loads(result.stdout)
    require(actual == expected, f'{prefix}: expected observer diagnostics {expected!r}, got {actual!r}')


def check_examples(document, blocks, accepted, rejected, settings, compiler=None, observer=None):
    suffix = '.exe' if os.name == 'nt' else ''
    out = root / f'target/test-logs/{settings.label}-docs' / datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    out.mkdir(parents=True)
    environment = {'python': sys.version, 'executable': sys.executable, 'path': os.environ.get('PATH'), 'cwd': str(root)}
    (out / 'environment.json').write_text(json.dumps(environment, indent=2), encoding='utf-8')
    commands = []

    def run(name, arguments, timeout=60):
        arguments = [str(arg) for arg in arguments]
        result = subprocess.run(arguments, cwd=root, capture_output=True, timeout=timeout)
        (out / (name + '.stdout')).write_bytes(result.stdout)
        (out / (name + '.stderr')).write_bytes(result.stderr)
        commands.append({'name': name, 'arguments': arguments, 'working_directory': str(root), 'exit': result.returncode})
        (out / 'commands.json').write_text(json.dumps(commands, indent=2), encoding='utf-8')
        return result

    if compiler is None:
        build = run('cargo-build', ['cargo', 'build', '--quiet', '--message-format=json-render-diagnostics'], timeout=180)
        require(build.returncode == 0, f'cargo build failed: {build.stderr!r}')
        compiler = cytlusc_executable(build.stdout)
    else:
        compiler = compiler.resolve(strict=True)
        require(compiler.is_file(), f'compiler is not a file: {compiler}')
    tools = {}
    if accepted:
        for name in ('gcc', 'clang'):
            executable = shutil.which(name)
            require(executable is not None, f'{name}: executable not found on PATH')
            tools[name] = Path(executable).resolve()
    legacy_handler = root / 'tests/freestanding/handler.c'
    matrix_handler = root / 'tests/traits/matrix/handler.c'
    inputs = [Path(__file__).resolve(), support / 'cargo_artifact.py', compiler, document,
              legacy_handler, matrix_handler, *tools.values()]
    expected_ranges = None
    if settings.diagnostic_ranges is not None:
        observer = observer.resolve(strict=True)
        require(observer.is_file(), f'diagnostic observer is not a file: {observer}')
        expected_ranges = read_diagnostic_ranges(settings.diagnostic_ranges, rejected)
        inputs.extend([observer, settings.diagnostic_ranges])
    hashes = {str(path): hashlib.sha256(path.read_bytes()).hexdigest() for path in inputs}
    (out / 'input-hashes.json').write_text(json.dumps(hashes, indent=2), encoding='utf-8')

    for name, executable in tools.items():
        version = run(name + '-version', [executable, '--version'])
        require(version.returncode == 0 and not version.stderr, f'{name} --version failed: {version.stderr!r}')

    results = []
    for name in blocks:
        if name not in accepted and name not in rejected:
            continue
        source = stage_example(out, name, blocks)
        for profile in profiles:
            prefix = name + '-' + profile
            args = ['--freestanding'] if profile == 'freestanding' else []
            transpile = run(prefix + '-transpile', [compiler, *args, source])
            if name in rejected:
                require(transpile.returncode == 1 and not transpile.stdout, f'{prefix}: expected rejection without generated C')
                diagnostic_lines = check_diagnostics(rejected[name], transpile.stderr, source.parent, prefix, settings)
                if expected_ranges is not None:
                    observed = run(prefix + '-observer', [observer, *args, source])
                    check_observer(observed, expected_ranges[name][profile], diagnostic_lines, source.parent, prefix)
                results.append({'example': name, 'profile': profile, 'diagnostics': diagnostic_lines})
                continue
            require(transpile.returncode == 0 and transpile.stdout and not transpile.stderr,
                    f'{prefix}: transpilation failed: {transpile.stderr!r}')
            generated = out / (prefix + '.c')
            generated.write_bytes(transpile.stdout)
            handler = matrix_handler if expected_ranges is not None or name.startswith('associated-') else legacy_handler
            for cc, executable in tools.items():
                label = prefix + '-' + cc
                flags = ['-std=c11', *warnings]
                source_to_link = generated
                helper_args = []
                if profile == 'freestanding':
                    source_to_link = out / (label + '.o')
                    compiled = run(label + '-object', [executable, *flags, '-ffreestanding', '-fno-builtin', '-c', generated, '-o', source_to_link])
                    require(compiled.returncode == 0 and not compiled.stderr, f'{label}: compile failed: {compiled.stderr!r}')
                    helper_args = [handler]
                program = out / (label + suffix)
                built = run(label + '-link', [executable, *flags, source_to_link, *helper_args, '-o', program])
                require(built.returncode == 0 and not built.stderr, f'{label}: link failed: {built.stderr!r}')
                result = run(label + '-run', [program])
                require(result.returncode == accepted[name] and not result.stderr,
                        f'{label}: expected exit {accepted[name]}, got {result.returncode}: {result.stderr!r}; logs: {out}')
                results.append({'example': name, 'profile': profile, 'compiler': cc, 'exit': result.returncode})

    summary = {'accepted_examples': len(accepted), 'rejected_examples': len(rejected), 'results': results, 'commands': commands}
    (out / 'results.json').write_text(json.dumps(summary, indent=2), encoding='utf-8')
    if accepted:
        print(f'PASS {settings.label} docs: {len(accepted)} accepted examples, {len(accepted) * 4} executions; {len(rejected)} rejected examples in both profiles; logs: {out}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--document', type=Path, default=root / 'docs/TRAITS.md')
    parser.add_argument('--compiler', type=Path, metavar='PATH',
                        help='use a built Cytlus compiler instead of building with Cargo')
    parser.add_argument('--diagnostics', type=Path, metavar='PATH',
                        help='use the diagnostic observer from the same build as --compiler for STD.md')
    parser.add_argument('--stage-examples', type=Path, metavar='DIRECTORY',
                        help='extract the accepted examples selected for the document and print their JSON manifest')
    args = parser.parse_args()
    document = args.document.resolve()
    settings = std_examples if document.name == 'STD.md' else traits_examples
    if settings.diagnostic_ranges is not None and (args.compiler is None or args.diagnostics is None):
        parser.error('STD.md requires --compiler and --diagnostics from the same build')
    blocks, accepted, rejected = read_examples(document, settings)
    if args.stage_examples is None:
        check_examples(document, blocks, accepted, rejected, settings, args.compiler, args.diagnostics)
        return

    if settings.diagnostic_ranges is not None:
        check_examples(document, blocks, {}, rejected, settings, args.compiler, args.diagnostics)
    out = args.stage_examples.resolve()
    manifest = []
    for name, expected_exit in accepted.items():
        if name.startswith(settings.stage_prefix):
            entry = stage_example(out, name, blocks).relative_to(out).as_posix()
            manifest.append({'id': name, 'entry': entry, 'expected_exit': expected_exit})
    require(manifest, 'no accepted associated-function examples to stage')
    print(json.dumps(manifest, indent=2))


if __name__ == '__main__':
    main()
