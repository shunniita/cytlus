#!/usr/bin/env python3
"""Manual Task 2.3 Linux/glibc test; never called by CI.

Run in WSL: python3 tests/io_print/run_float_exhaustive.py --pilot --jobs 12
Then use --run with the same --log-dir. Successful fixed shards are resumed
only when all source, compiler, binary, libc and execution fingerprints match.
--verify requires every one of the 512 nonoverlapping shards (exactly 2**32).
"""
import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import threading
import time

ROOT = Path(__file__).resolve().parents[2]
FLAGS = ['-std=c99', '-O3', '-Wall', '-Wextra', '-Werror']
TOTAL = 1 << 32
SHARDS = 512
SIZE = TOTAL // SHARDS
LOG_LOCK = threading.Lock()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def atomic_json(path, data):
    temporary = path.with_suffix('.tmp')
    temporary.write_text(json.dumps(data, indent=2) + '\n', encoding='utf-8')
    temporary.replace(path)


def command(args, directory):
    proc = subprocess.run([str(a) for a in args], capture_output=True, text=True)
    with LOG_LOCK, (directory / 'commands.jsonl').open('a', encoding='utf-8') as log:
        log.write(json.dumps(dict(command=[str(a) for a in args], exit=proc.returncode,
                                 stdout=proc.stdout, stderr=proc.stderr)) + '\n')
    if proc.returncode:
        raise RuntimeError(f'{args}: exit={proc.returncode}: {proc.stderr}')
    return proc.stdout


def build(directory):
    runtime = (ROOT / 'src/codegen/io_runtime.c').read_bytes()
    sections = []
    for name in ('float_digits', 'write_f32'):
        begin = f'/* cytlus-io:begin {name} */'.encode()
        end = f'/* cytlus-io:end {name} */'.encode()
        if runtime.count(begin) != 1 or runtime.count(end) != 1:
            raise RuntimeError(f'ambiguous/missing runtime fragment {name}')
        sections.append(runtime.split(begin)[1].split(end)[0])
    extracted = b'\n'.join(sections)
    header = directory / 'float_runtime.h'
    header.write_bytes(extracted)
    source = ROOT / 'tests/io_print/float_exhaustive.c'
    binary = directory / 'float_exhaustive'
    compiler = command(['gcc', '--version'], directory)
    libc = command(['getconf', 'GNU_LIBC_VERSION'], directory).strip()
    libc_path = Path(command(['gcc', '-print-file-name=libc.so.6'], directory).strip()).resolve()
    command(['gcc', *FLAGS, '-I', directory, source, '-o', binary, '-lm'], directory)
    fingerprint = dict(runtime_sha256=digest(extracted), harness_sha256=digest(source.read_bytes()),
                       runner_sha256=digest(Path(__file__).read_bytes()), binary_sha256=digest(binary.read_bytes()),
                       libc=libc, libc_sha256=digest(libc_path.read_bytes()), compiler=compiler,
                       flags=FLAGS, machine=platform.machine(), system=platform.platform(),
                       python=platform.python_version(), shards=SHARDS, total=TOTAL,
                       oracle='glibc-strtof/FE_TONEAREST/normalized-coefficient-coarser-neighbors-v1')
    return binary, fingerprint


def validate_result(result, start, end, fingerprint):
    if result.get('fingerprint') != fingerprint:
        raise RuntimeError('stale/mismatched result fingerprint')
    if result.get('start') != start or result.get('end') != end or result.get('count') != end - start:
        raise RuntimeError('incorrect shard interval/count')
    if result.get('failures') != 0 or result.get('exit') != 0:
        raise RuntimeError('failed shard cannot be resumed')
    if sum(result.get(k, -TOTAL) for k in ('finite', 'nan', 'infinity')) != end - start:
        raise RuntimeError('inconsistent classification count')
    if result.get('seconds', 0) <= 0:
        raise RuntimeError('missing elapsed time')


def execute(binary, start, end, directory, fingerprint):
    result = json.loads(command([binary, start, end], directory))
    result.update(fingerprint=fingerprint, exit=0)
    validate_result(result, start, end, fingerprint)
    return result


def coverage(results, fingerprint):
    if len(results) != SHARDS:
        raise RuntimeError(f'missing shards: {len(results)}/{SHARDS}')
    for index, result in enumerate(sorted(results, key=lambda r: r['start'])):
        validate_result(result, index * SIZE, (index + 1) * SIZE, fingerprint)
    counts = {key: sum(result[key] for result in results) for key in ('count', 'finite', 'nan', 'infinity', 'failures')}
    if counts != dict(count=TOTAL, finite=4278190080, nan=16777214, infinity=2, failures=0):
        raise RuntimeError(f'wrong complete classification totals: {counts}')
    return counts


def controls(binary, directory, fingerprint):
    command([binary, '--self-test'], directory)
    result = execute(binary, 0, 32, directory, fingerprint)
    bad = dict(result, fingerprint={})
    for label, action in (
        ('stale fingerprint', lambda: validate_result(bad, 0, 32, fingerprint)),
        ('gap', lambda: coverage([result], fingerprint)),
        ('overlap', lambda: coverage([result] * SHARDS, fingerprint)),
        ('wrong interval', lambda: validate_result(result, 1, 33, fingerprint)),
    ):
        try:
            action()
        except RuntimeError:
            print(f'PASS negative control: {label}', flush=True)
        else:
            raise RuntimeError(f'missed negative control: {label}')


def load_results(directory, fingerprint):
    results = {}
    for path in (directory / 'shards').glob('*.json'):
        index = int(path.stem)
        if not 0 <= index < SHARDS or index in results:
            raise RuntimeError('unexpected/duplicate shard')
        result = json.loads(path.read_text())
        validate_result(result, index * SIZE, (index + 1) * SIZE, fingerprint)
        results[index] = result
    return results


def pilot(binary, directory, fingerprint, jobs):
    # Every sign/exponent stratum, half at its lower edge and half at midpoint.
    intervals = [(i * SIZE + offset, i * SIZE + offset + 16384)
                 for i in range(SHARDS) for offset in (0, SIZE // 2)]
    before = time.monotonic()
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        results = list(pool.map(lambda pair: execute(binary, *pair, directory, fingerprint), intervals))
    seconds = time.monotonic() - before
    count = sum(r['count'] for r in results)
    report = dict(count=count, seconds=seconds, jobs=jobs, estimated_full_seconds=seconds * TOTAL / count,
                  fingerprint=fingerprint, sampling='16384 values at start and midpoint of each of 512 sign/exponent strata',
                  results=results)
    atomic_json(directory / 'pilot.json', report)
    print(f'PILOT {count} values / {seconds:.3f}s; full estimate {report["estimated_full_seconds"] / 60:.1f} minutes at {jobs} jobs', flush=True)


def run(binary, directory, fingerprint, jobs):
    results = load_results(directory, fingerprint)
    pending = [i for i in range(SHARDS) if i not in results]
    before = time.monotonic()
    print(f'FULL resume={len(results)}/{SHARDS}; pending={len(pending)}; jobs={jobs}', flush=True)
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        futures = {pool.submit(execute, binary, i * SIZE, (i + 1) * SIZE, directory, fingerprint): i for i in pending}
        for future in as_completed(futures):
            index = futures[future]
            result = future.result()
            atomic_json(directory / 'shards' / f'{index:03d}.json', result)
            results[index] = result
            print(f'PASS shard={index:03d} done={len(results)}/{SHARDS} count={sum(r["count"] for r in results.values())} elapsed={time.monotonic() - before:.1f}s', flush=True)
    counts = coverage(list(results.values()), fingerprint)
    summary = dict(counts=counts, fingerprint=fingerprint, jobs=jobs, seconds_this_invocation=time.monotonic() - before,
                   shard_cpu_seconds=sum(r['seconds'] for r in results.values()), shards=SHARDS)
    atomic_json(directory / 'summary.json', summary)
    print('PASS FULL ' + json.dumps(counts), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--log-dir', type=Path, default=ROOT / 'target/test-logs/io-print-float/all32')
    parser.add_argument('--jobs', type=int, default=12)
    group = parser.add_mutually_exclusive_group(required=True)
    for name in ('self-test', 'pilot', 'run', 'verify'):
        group.add_argument('--' + name, action='store_true')
    args = parser.parse_args()
    if platform.system() != 'Linux' or not 1 <= args.jobs <= (os.cpu_count() or 1):
        parser.error('requires Linux and 1 <= jobs <= logical CPUs')
    directory = args.log_dir.resolve()
    (directory / 'shards').mkdir(parents=True, exist_ok=True)
    binary, fingerprint = build(directory)
    manifest = directory / 'manifest.json'
    if manifest.exists() and json.loads(manifest.read_text()) != fingerprint:
        raise RuntimeError('manifest fingerprint mismatch; use a separate log directory')
    atomic_json(manifest, fingerprint)
    controls(binary, directory, fingerprint)
    if args.pilot:
        pilot(binary, directory, fingerprint, args.jobs)
    elif args.run:
        report = json.loads((directory / 'pilot.json').read_text())
        if report['fingerprint'] != fingerprint or report['jobs'] != args.jobs:
            raise RuntimeError('matching pilot required before full run')
        run(binary, directory, fingerprint, args.jobs)
    elif args.verify:
        print('PASS coverage ' + json.dumps(coverage(list(load_results(directory, fingerprint).values()), fingerprint)), flush=True)


if __name__ == '__main__':
    main()
