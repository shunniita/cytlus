"""Run handwritten sequencing shapes; this does not validate Cyan implementation."""
import hashlib, json, subprocess
from pathlib import Path
from datetime import datetime, timezone
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
OUT = ROOT / 'target/test-logs' / ('evaluation-order-design-' + datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ'))
OUT.mkdir(parents=True, exist_ok=False)
source = HERE / 'sequencing.c'
records = []
for cc in ('gcc', 'clang'):
    version = subprocess.run([cc, '--version'], capture_output=True, text=True, check=True).stdout.splitlines()[0]
    for std in ('c99', 'c11', 'c17', 'c23'):
        for opt in ('O0', 'O2'):
            stem = f'{cc}-{std}-{opt}'
            exe = OUT / stem
            cmd = [cc, f'-std={std}', f'-{opt}', '-pedantic-errors', '-Wall', '-Wextra', '-Werror', str(source), '-o', str(exe)]
            built = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
            run = subprocess.run([str(exe)], capture_output=True, text=True, timeout=5) if built.returncode == 0 else None
            item = dict(compiler=version, command=cmd, build_exit=built.returncode, build_stdout=built.stdout, build_stderr=built.stderr,
                        run_exit=run.returncode if run else None, run_stdout=run.stdout if run else None, run_stderr=run.stderr if run else None)
            spin_ok = False
            spin_detail = 'build failed'
            if run:
                try:
                    stopped = subprocess.run([str(exe), 'spin'], capture_output=True, text=True, timeout=0.25)
                    spin_detail = f'unexpected return {stopped.returncode}'
                except subprocess.TimeoutExpired as error:
                    stderr = error.stderr or b''
                    if isinstance(stderr, bytes): stderr = stderr.decode()
                    spin_ok = stderr == 'entered dynamic loop\n'
                    spin_detail = 'timeout after entry marker' if spin_ok else 'timeout without expected marker'
            item['dynamic_loop'] = spin_detail
            item['passed'] = bool(run and run.returncode == 0 and run.stdout == 'PASS 13 sequencing probes\n' and spin_ok)
            records.append(item)
            (OUT / (stem + '.json')).write_text(json.dumps(item, indent=2) + '\n')
summary = dict(source_sha256=hashlib.sha256(source.read_bytes()).hexdigest(), scope='Handwritten C design probes only', records=records, passed=sum(r['passed'] for r in records), total=len(records))
(OUT / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
print(json.dumps(dict(log=str(OUT / 'summary.json'), passed=summary['passed'], total=summary['total'])))
raise SystemExit(0 if all(r['passed'] for r in records) else 1)
