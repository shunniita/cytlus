"""Independent checks of the experiment's oracle. Run after run.py."""
from pathlib import Path
import os
import json
import shutil
import subprocess

os.chdir(Path(__file__).resolve().parent)
os.environ["PATH"] = str(Path(shutil.which("gcc")).parent) + os.pathsep + os.environ["PATH"]
work = Path("objects")
work.mkdir(exist_ok=True)
for name in ("TEMP", "TMP", "TMPDIR"):
    os.environ[name] = str(work.resolve())
source = Path("probe.c").read_text(encoding="utf8")
log = Path("evidence/controls.jsonl").open("w", encoding="utf8")
mutants = [
    ("allow resize during loan",3,0,"return v->lent ? BUSY : OK;", "return OK;",
     "CHECK(reserve(v, identity(), 2) == BUSY);"),
    ("publish capacity before success",3,1,"if (!expand(v, bytes)) return NO_SPACE;",
     "if (!expand(v, bytes)) { v->cap = n; return NO_SPACE; }","CHECK(v->len == 8 && v->cap == 8"),
    ("lose byte copy-back",2,0,"store_item(v, first + i, stage[i]);",
     "store_item(v, first + i, sample(0, 0));", "CHECK(loan(v, 0, 4, false) == (KIND"),
    ("wrong typed heap copy",3,1,"p[i] = v->ptr[i];","p[i] = sample(0, 0);",
     "CHECK(holds(v, i, 1));"),
    ("ignore typed pool offset",1,0,"return cytlus_alloc_storage_0 + index / sizeof(Item);",
     "return cytlus_alloc_storage_0 + (index ? 1 : 0);","CHECK(holds(v, i, 1));"),
    ("ignore owner on same capacity",3,0,
     "    enum Result r = permission(v, owner);\n    if (r != OK) return r;\n    size_t bytes;",
     "    if (n == v->cap) return OK;\n    enum Result r = permission(v, owner);\n    if (r != OK) return r;\n    size_t bytes;",
     "CHECK(reserve(v, &foreign, 0)")
]

def call(argv):
    p = subprocess.run([str(x) for x in argv], capture_output=True, text=True, timeout=45)
    print(json.dumps(dict(argv=p.args,code=p.returncode,stdout=p.stdout,stderr=p.stderr)),file=log)
    return p

def verify(cc, name, method, heap, before, after, expected):
    assert source.count(before)==1 and source.count(expected)==1
    edited = source.replace(before, after)
    line = edited[:edited.index(expected)].count("\n")+1
    test = work / "control.c"
    test.write_text(edited, encoding="utf8")
    gen = "hosted_A1.h" if method == 1 else "hosted.h"
    exe = work / "control.exe"
    p = call([cc,"-std=c99","-O2","-fstrict-aliasing","-pedantic-errors","-Wall","-Wextra","-Werror",
              "-I.", "-DKIND=1", "-DMETHOD="+str(method), "-DHEAP="+str(heap),
              '-DGENERATED="evidence/'+gen+'"', test, "driver.c", "-o", exe])
    assert p.returncode == 0, p.stderr
    result = call([exe])
    assert result.returncode == 1 and result.stderr.strip() == f"failed probe line {line}", result
    print(cc,name,line,"detected")

for compiler in ("gcc","clang"):
    for args in mutants:
        verify(compiler,*args)
