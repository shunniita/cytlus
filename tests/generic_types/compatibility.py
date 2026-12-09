import copy
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from datetime import datetime, timezone
import zipfile

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / 'target/generic-named-types/task-1'
MANIFEST = EVIDENCE / 'baseline.json'
TOOLS = {
    'cargo': Path.home() / '.cargo/bin/cargo.exe',
    'rustc': Path.home() / '.cargo/bin/rustc.exe',
    'gcc': Path('C:/msys64/ucrt64/bin/gcc.exe'),
    'clang': Path('C:/msys64/ucrt64/bin/clang.exe'),
    'cccc': Path.home() / '.local/bin/cccc.exe',
}
ENV = dict(os.environ, PATH='C:/msys64/ucrt64/bin;' + os.environ.get('PATH', ''), CARGO_INCREMENTAL='0')


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def relative(path):
    return Path(path).resolve().relative_to(ROOT).as_posix()


def save(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


def fresh(label):
    path = EVIDENCE / (label + '-' + datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ'))
    path.mkdir(parents=True, exist_ok=False)
    return path


def run(directory, label, arguments, timeout=120, cwd=ROOT):
    directory.mkdir(parents=True, exist_ok=True)
    command = [str(a) for a in arguments]
    record = {'argv': command, 'cwd': str(cwd), 'timeout_seconds': timeout,
              'started_utc': datetime.now(timezone.utc).isoformat(), 'error': None}
    try:
        result = subprocess.run(command, cwd=cwd, env=ENV, capture_output=True, timeout=timeout,
                                creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        stdout, stderr = result.stdout, result.stderr
        record['exit'] = result.returncode
    except (OSError, subprocess.TimeoutExpired) as error:
        stdout = getattr(error, 'stdout', None) or b''
        stderr = getattr(error, 'stderr', None) or b''
        record.update(exit=None, error=str(error))
    record['ended_utc'] = datetime.now(timezone.utc).isoformat()
    for name, data in [('stdout', stdout), ('stderr', stderr)]:
        path = directory / (label + '.' + name + '.log')
        path.write_bytes(data)
        record[name] = {'path': relative(path), 'sha256': digest(path)}
    save(directory / (label + '.command.json'), record)
    require(record['error'] is None, f'{label}: process start/timeout failure; see {directory}')
    return record, stdout, stderr


def equal_records(expected, actual):
    require(expected == actual, 'missing, reordered, or changed observations')


def check_files(entries):
    for entry in entries:
        require(digest(ROOT / entry['path']) == entry['sha256'], 'changed input: ' + entry['path'])


def observe(cases, compiler, directory):
    records = []
    for case in cases:
        folder = directory / case['id']
        result, stdout, stderr = run(folder, 'translate', [compiler, ROOT / case['input']])
        require(result['exit'] == (1 if case.get('reject') else 0), case['id'] + ': translate exit')
        records.append({'key': case['id'] + '/translate', 'exit': result['exit'],
                        'stdout': result['stdout']['sha256'], 'stderr': result['stderr']['sha256']})
        if case.get('reject'):
            require(not stdout and stderr, case['id'] + ': invalid rejection')
            require(re.search(case['reason'], stderr.decode('utf-8'), re.IGNORECASE) is not None,
                    case['id'] + ': rejection reason')
            continue
        require(stdout and not stderr, case['id'] + ': acceptance diagnostics')
        if case.get('snapshot'):
            expected = (ROOT / case['snapshot']).read_text(encoding='utf-8').rstrip()
            require(stdout.decode('utf-8').replace('\r\n', '\n').rstrip() == expected, case['id'] + ': snapshot mismatch')
        generated = folder / 'program.c'
        generated.write_bytes(stdout)
        for cc in ['gcc', 'clang']:
            for optimization in case.get('optimizations', ['O0']):
                lane = cc + '-' + optimization
                executable = folder / (lane + '.exe')
                args = [TOOLS[cc], generated, '-std=c11', '-' + optimization, '-pedantic-errors',
                        '-Werror=implicit-function-declaration', '-Werror=unused-function', '-Werror=parentheses']
                args += [ROOT / p for p in case.get('drivers', [])]
                build, _, _ = run(folder, lane + '-build', args + ['-o', executable])
                require(build['exit'] == 0, case['id'] + ': C build failed')
                result, out, err = run(folder, lane + '-runtime', [executable] + case.get('args', []), timeout=5)
                oracle = case['oracle']
                require(result['exit'] != 0 if oracle['exit'] == 'trap' else result['exit'] == oracle['exit'], case['id'] + ': runtime exit')
                if 'stdout' in oracle:
                    require(out.decode('utf-8').replace('\r\n', '\n') == oracle['stdout'], case['id'] + ': stdout oracle')
                if 'stderr' in oracle:
                    require(err.decode('utf-8') == oracle['stderr'], case['id'] + ': stderr oracle')
                records.append({'key': case['id'] + '/' + lane, 'exit': result['exit'],
                                'stdout': result['stdout']['sha256'], 'stderr': result['stderr']['sha256']})
    return records


def self_test():
    folder = fresh('negative-controls')
    record = [{'key': 'case/gcc', 'exit': 0, 'stdout': 'ok', 'stderr': ''}]
    equal_records(record, copy.deepcopy(record))
    mutations = [[], record + record, [{**record[0], 'key': 'other'}], [{**record[0], 'exit': 7}],
                 [{**record[0], 'stdout': 'bad'}], [{**record[0], 'stderr': 'bad'}]]
    for mutation in mutations:
        try:
            equal_records(record, mutation)
        except RuntimeError:
            pass
        else:
            raise RuntimeError('mutation was accepted')
    result, _, _ = run(folder, 'exit-seven', [sys.executable, '-c', 'raise SystemExit(7)'])
    require(result['exit'] == 7, 'nonzero exit lost')
    for label, args, timeout in [('missing', [folder / 'missing.exe'], 1),
                                 ('timeout', [sys.executable, '-c', 'import time; time.sleep(5)'], 0.1)]:
        try:
            run(folder, label, args, timeout=timeout)
        except RuntimeError:
            pass
        else:
            raise RuntimeError(label + ' accepted')
    probe = folder / 'hash-probe.txt'
    probe.write_bytes(b'original')
    entry = {'path': relative(probe), 'sha256': digest(probe)}
    check_files([entry])
    probe.write_bytes(b'changed')
    try:
        check_files([entry])
    except RuntimeError:
        pass
    else:
        raise RuntimeError('changed hash accepted')
    save(folder / 'result.json', {'passed': True, 'controls': 10})
    print('PASS 10 negative controls:', relative(folder))


def capture():
    require(not MANIFEST.exists(), 'baseline exists; capture never overwrites')
    folder = fresh('capture')
    head, output, _ = run(folder, 'head', ['git', 'rev-parse', 'HEAD'])
    require(head['exit'] == 0, 'git head failed')
    revision = output.decode().strip()
    status, output, _ = run(folder, 'status', ['git', 'status', '--porcelain'])
    require(status['exit'] == 0, 'git status failed')
    source_paths = [p for p in (ROOT / 'src').rglob('*.rs')] + [ROOT / 'Cargo.toml', ROOT / 'Cargo.lock']
    source_inputs = [{'path': relative(p), 'sha256': digest(p)} for p in sorted(source_paths)]
    committed = folder / 'committed-source.zip'
    result, _, _ = run(folder, 'archive', ['git', 'archive', '--format=zip', '-o', committed, revision, 'src', 'Cargo.toml', 'Cargo.lock'])
    require(result['exit'] == 0, 'git archive failed')
    archive = folder / 'source.zip'
    with zipfile.ZipFile(committed) as original, zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as exact:
        for entry in source_inputs:
            current = (ROOT / entry['path']).read_bytes()
            require(original.read(entry['path']).replace(b'\r\n', b'\n') == current.replace(b'\r\n', b'\n'),
                    'checkout differs from committed source: ' + entry['path'])
            exact.writestr(entry['path'], current)
    source = folder / 'source'
    with zipfile.ZipFile(archive) as package:
        for entry in package.infolist():
            require((source / entry.filename).resolve().is_relative_to(source.resolve()), 'archive path escaped')
        package.extractall(source)
    for entry in source_inputs:
        require(digest(source / entry['path']) == entry['sha256'], 'checkout differs from archived source')
    tools = {}
    for name, path in TOOLS.items():
        result, output, _ = run(folder, 'version-' + name, [path, '--version'])
        require(result['exit'] == 0, name + ': version failed')
        tools[name] = {'path': str(path), 'sha256': digest(path), 'version': output.decode('utf-8', errors='strict')}
        if name in {'cargo', 'rustc'}:
            result, output, _ = run(folder, 'resolved-' + name, [path.with_name('rustup.exe'), 'which', name])
            require(result['exit'] == 0, name + ': rustup resolution failed')
            resolved = Path(output.decode('utf-8').strip())
            tools[name].update(resolved_path=str(resolved), resolved_sha256=digest(resolved))
    result, _, _ = run(folder, 'build', [TOOLS['cargo'], 'build', '--locked', '--offline', '--bin', 'cytlusc', '--target-dir', folder / 'build'], timeout=300, cwd=source)
    require(result['exit'] == 0, 'isolated baseline build failed')
    compiler = folder / 'build/debug/cytlusc.exe'
    result, output, _ = run(folder, 'cccc-baseline', [TOOLS['cccc'], '--no-cache', '--lang', 'rust', 'src', 'tests'])
    require(result['exit'] == 0, 'cccc baseline failed')
    metrics = json.loads(output)
    require(metrics['summary']['file_count'] > 0 and metrics['summary']['function_count'] > 0 and metrics['summary']['parse_error_count'] == 0, 'cccc incomplete baseline')
    cases = []
    for path in sorted((ROOT / 'tests/e2e/cases').glob('*.cyt')):
        match = re.search(r'// expect: (\d+|trap)', path.read_text(encoding='utf-8'))
        require(match is not None, path.name + ': missing fixed oracle')
        sidecar = path.with_suffix('.c')
        cases.append({'id': 'corpus-' + path.stem, 'input': relative(path), 'snapshot': 'tests/snapshot/expected/' + path.stem + '.c',
                      'drivers': [relative(sidecar)] if sidecar.exists() else [], 'optimizations': ['O0', 'O2'],
                      'oracle': {'exit': 'trap' if match[1] == 'trap' else int(match[1])}})
    prior = ROOT / 'target/tagged-unions/task-1/manifest.json'
    require(prior.exists(), 'prior representative fixtures unavailable')
    old_cases = json.loads(prior.read_text(encoding='utf-8'))['cases']
    for case in old_cases:
        cases.append({**case, 'id': 'representative-' + case['id']})
    require(len(cases) == 134 and len(old_cases) == 12, 'baseline corpus/representative count changed')
    inputs = {relative(Path(__file__)), relative(prior)}
    for case in old_cases:
        inputs.update(relative(p) for p in (ROOT / case['input']).parent.rglob('*')
                      if p.is_file() and p.suffix in {'.cyt', '.c', '.h'})
    for case in cases:
        inputs.add(case['input'])
        inputs.update(case.get('drivers', []))
        if case.get('snapshot'):
            inputs.add(case['snapshot'])
    inputs = [{'path': p, 'sha256': digest(ROOT / p)} for p in sorted(inputs)]
    records = observe(cases, compiler, folder / 'observations')
    check_files(inputs)
    check_files(source_inputs)
    frozen = [{'path': relative(p), 'sha256': digest(p)} for p in [committed, archive, compiler]]
    configs = [p / name for p in [ROOT, *ROOT.parents] for name in ['cccc.toml', '.cccc.toml'] if (p / name).is_file()]
    save(MANIFEST, {'revision': revision, 'captured_utc': datetime.now(timezone.utc).isoformat(), 'source_inputs': source_inputs,
                    'inputs': inputs, 'frozen': frozen, 'tools': tools, 'compiler': relative(compiler), 'cases': cases, 'records': records,
                    'environment': {name: ENV.get(name) for name in ['PATH', 'CARGO_INCREMENTAL', 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS', 'RUSTUP_TOOLCHAIN']},
                    'cccc_settings': {'config_files': [{'path': str(p), 'sha256': digest(p)} for p in configs],
                                      'arguments': ['--no-cache', '--lang', 'rust', 'src', 'tests']},
                    'capture_directory': relative(folder), 'cccc_summary': metrics['summary']})
    print('PASS baseline:', len(cases), 'cases,', len(records), 'observations;', relative(MANIFEST))


def compare(compiler=None):
    manifest = json.loads(MANIFEST.read_text(encoding='utf-8'))
    check_files(manifest['inputs'])
    check_files(manifest['frozen'])
    for cc in ['gcc', 'clang']:
        require(digest(TOOLS[cc]) == manifest['tools'][cc]['sha256'], cc + ': tool changed')
    folder = fresh('compare')
    compiler = Path(compiler).resolve() if compiler else ROOT / manifest['compiler']
    actual = observe(manifest['cases'], compiler, folder / 'observations')
    equal_records(manifest['records'], actual)
    check_files(manifest['inputs'])
    save(folder / 'comparison.json', {'passed': True, 'compiler': str(compiler), 'sha256': digest(compiler), 'records': actual})
    print('PASS comparison:', len(actual), 'observations;', relative(folder))


if __name__ == '__main__':
    mode = sys.argv[1]
    if mode == 'self-test':
        self_test()
    elif mode == 'capture':
        capture()
    elif mode == 'compare':
        compare(sys.argv[2] if len(sys.argv) > 2 else None)
    else:
        raise SystemExit('usage: compatibility.py self-test|capture|compare [compiler]')
