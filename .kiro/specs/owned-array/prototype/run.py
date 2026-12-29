"""Reproduce the C99 experiment with a local cytlusc binary, gcc, clang and nm."""
import csv
import itertools
import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
os.chdir(HERE)
os.environ["PATH"] = str(Path(shutil.which("gcc")).parent) + os.pathsep + os.environ["PATH"]
OUT = HERE / "evidence"
OUT.mkdir(exist_ok=True)
WORK = HERE / "objects"
WORK.mkdir(exist_ok=True)
for env in ("TEMP", "TMP", "TMPDIR"):
    os.environ[env] = str(WORK)
LOG = (OUT / "commands.jsonl").open("w", encoding="utf8")
CY = str(Path(sys.argv[1]).resolve()) if len(sys.argv)>1 else str(HERE / "build/debug/cytlusc.exe")
FLAGS = ["-std=c99", "-pedantic-errors", "-Wall", "-Wextra", "-Werror", "-fstrict-aliasing"]

def invoke(*args, status=0):
    args = [str(x) for x in args]
    r = subprocess.run(args, text=True, encoding="utf8", errors="replace",
                       capture_output=True, timeout=90)
    print(json.dumps(dict(argv=args, code=r.returncode, stdout=r.stdout, stderr=r.stderr),
                     ensure_ascii=False), file=LOG, flush=True)
    if r.returncode != status:
        print(" ".join(args), r.returncode, r.stderr[:1800], r.stdout[-400:])
        raise RuntimeError("unexpected exit")
    return r

def replace_one(s, needle, change):
    assert s.count(needle) == 1, needle
    return s.replace(needle, change)

def prepare():
    for cc in ("gcc", "clang", "nm"):
        print(invoke(cc, "--version").stdout.splitlines()[0])
    for mode in ("hosted", "free"):
        flags = ["--freestanding"] if mode=="free" else []
        source = invoke(CY, *flags, "fixture.cyt").stdout
        (OUT / f"{mode}.h").write_text(source, encoding="utf8")
        for k, t in enumerate(("i32", "f64", "Row"), 1):
            typed = replace_one(source, "static uint8_t cytlus_alloc_storage_0[256];",
                                f"static {t} cytlus_alloc_storage_0[256 / sizeof({t})];")
            typed = replace_one(typed, ".cytlus_alloc_base = cytlus_alloc_storage_0,",
                                ".cytlus_alloc_base = (unsigned char *)&cytlus_alloc_storage_0,")
            (OUT / f"{mode}_A{k}.h").write_text(typed, encoding="utf8")
    heap = invoke(CY, "heap.cyt").stdout
    (OUT / "heap.h").write_text(heap, encoding="utf8")
    assert heap.count(" malloc(")==2 and heap.count(" realloc(")==1
    heap = heap.replace(" malloc(", " trial_alloc(").replace(" realloc(", " trial_resize(")
    (OUT / "heap_injected.h").write_text(heap, encoding="utf8")
    for mode in ("hosted","free"):
        flags = [] if mode == "hosted" else ["--freestanding"]
        for name, needle in (("conflict","overlapping reference arguments are not allowed when either is mutable"), ("overlap","overlapping reference arguments are not allowed when either is mutable"), ("generic","slice element types cannot depend on type parameters"),
                             ("move","reference argument overlaps a move in another argument of the same call"),
                             ("free","reference argument overlaps a move in another argument of the same call"),
                             ("resize","place overlaps a mutable reference call in the same full expression")):
            bad = invoke(CY, *flags, name + ".cyt", status=1)
            assert not bad.stdout and bad.stderr.count("error:")==1 and needle in bad.stderr.lower(), bad.stderr
    bad = invoke(CY, "--freestanding", "heap.cyt", status=1)
    assert not bad.stdout and "Heap" in bad.stderr

def build(cc, opt, mode, k, method, heap):
    suffix = "heap" if heap else "fixed"
    key = f"{cc}-{opt}-{mode}-{k}-{method}-{suffix}"
    gen = f"{mode}.h"
    if method == 1:
        gen = f"{mode}_A{k}.h"
    if method == 2 and heap:
        gen = "heap_injected.h"
    flags = ["-ffreestanding"] if mode=="free" else []
    obj = WORK / "probe.o"
    exe = WORK / "run.exe"
    invoke(cc, *FLAGS, "-"+opt, *flags, "-DKIND="+str(k), "-DMETHOD="+str(method),
           "-DHEAP="+str(heap), '-DGENERATED="evidence/'+gen+'"', "-c", "probe.c", "-o", obj)
    if mode == "free":
        undef = invoke("nm", "-u", obj).stdout
        assert not re.search(r"\b_?(malloc|realloc|calloc|free|printf|abort|puts)\b", undef), undef
        with (OUT/"undefined.txt").open("a", encoding="utf8") as f:
            print(key, undef.strip().replace("\n", " | "), file=f)
    invoke(cc, obj, WORK / "driver.o", "-o", exe)
    return exe

def observe(exe, n, kind, method):
    lines = invoke(exe, n).stdout.splitlines()
    first, *data = lines
    assert first.startswith("layout ") and len(data) == (5 if n>1 else 1)
    width, owner, high, calls, _, shift, pad = map(int,first.split()[1:])
    assert (width,pad) == ((4,4),(8,4),(16,4))[kind-1]
    times = []
    for line in data:
        tag, count, checksum, moved, sec = line.split()
        assert tag == "cycles" and int(count)==n
        assert int(checksum) == 36*n + (24 if kind==1 else 4)*n*(n+1)//2
        expected = 24 * width if method==2 else 0
        assert int(moved) == n*expected
        times.append(float(sec))
    return dict(item=width, handle=owner, bytes_marker=high, calls=calls,
                relocation=shift-1, transfer_per_pair=expected, rounds=n,
                median_ms=round(statistics.median(times)*1000,3) if n>1 else "",
                measurements_ms=" ".join(str(round(t*1000,3)) for t in times) if n>1 else "")

def cases():
    for mode, k in itertools.product(("hosted","free"), range(1,4)):
        for method in (1,2,3):
            yield mode, k, method, 0
        if mode == "hosted":
            for method in (2,3):
                yield mode, k, method, 1

def main():
    prepare()
    (OUT/"undefined.txt").write_text("", encoding="utf8")
    writer = None
    count = 0
    with (OUT/"results.csv").open("w", newline="", encoding="utf8") as f:
        for cc, opt in itertools.product(("gcc","clang"), ("O0","O2")):
            invoke(cc, *FLAGS, "-"+opt, "-c", "driver.c", "-o", WORK/"driver.o")
            for mode, k, method, heap in cases():
                exe = build(cc, opt, mode, k, method, heap)
                n = 5000000 if opt=="O2" and mode=="hosted" and not heap else 1
                row = dict(cc=cc, opt=opt, profile=mode, item_type=("i32","f64","Row")[k-1],
                           method="ABC"[method-1], storage="heap" if heap else "fixed")
                row.update(observe(exe, n, k, method))
                if writer is None:
                    writer = csv.DictWriter(f, fieldnames=row.keys())
                    writer.writeheader()
                writer.writerow(row)
                f.flush()
                count += 1
            print(cc,opt,count,flush=True)
    assert count==96
    print("PASS", count)

if __name__ == "__main__":
    main()
