"""開始版と生成物を1バイト単位で比べる。固定済みの2,382観測に、その後に増えた入力を加える。

比較: python3 tests/allocator/compat.py <compiler> --published --scratch <dir>
自己試験: python3 tests/allocator/compat.py --self-test --scratch <dir>
記録（開始版で1回だけ。既存の記録は上書きしない）:
    python3 tests/allocator/compat.py <start-compiler> --scratch <dir> --capture
"""
import argparse
import gzip
import hashlib
import importlib.util
import json
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# 同名の compat.py が3つあるため、ファイルの位置で読み込む。
_spec = importlib.util.spec_from_file_location("frozen", ROOT / "tests/str_operations/compat.py")
frozen = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(frozen)
linkage = frozen.linkage

SUPPLEMENT = ROOT / "tests/allocator/compat/start.json.gz"
SUPPLEMENT_DIGEST = "735a040ac39f6c3d7c3705922dfe0b5a33e5a329cb562b23944bc1058ec1b4f3"
# 固定済みの比較がこの入力だけは一部の文字列しか見ないため、開始版の全バイトをこちらに持つ。
LOOSE = {key.split("|")[0] for key in frozen.STAGES["2.4"]}
NAMES = "tests/allocator/compat/names/"
# 同梱版の公開で意味が変わる入力。
PUBLISHED = (f"{NAMES}no_module/missing.cyt", f"{NAMES}no_module/missing_unused.cyt")
PROFILES = ("hosted", "freestanding")
FENCE = re.compile(r"^```cytlus\n(.*?)^```", re.S | re.M)
LITERAL = re.compile(r'r(#*)"(.*?)"\1|"((?:[^"\\]|\\.)*)"', re.S)
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", '"': '"', "\\": "\\", "'": "'"}


def text_of(path):
    return path.read_bytes().replace(b"\r\n", b"\n").decode("utf-8")


def unescape(body):
    def one(match):
        if match[1]:
            return chr(int(match[1].replace("_", ""), 16))
        if match[2]:
            return chr(int(match[2], 16))
        return "" if match[3][0] == "\n" else ESCAPES.get(match[3], match[3])

    return re.sub(r"\\(?:u\{([0-9a-fA-F_]+)\}|x([0-9a-fA-F]{2})|(\n\s*|.))", one, body)


def collect(old):
    """追跡中の入力、文書のコード例、Rust試験に埋め込まれた入力のうち、固定済みの記録にないもの。"""
    listed = subprocess.run(["git", "ls-files", "--cached", "--others", "--exclude-standard"],
                            cwd=ROOT, capture_output=True, check=True).stdout.decode().splitlines()
    files, roots, seen = {}, [], set(old["files"].values())
    for name in sorted(listed):
        if name.endswith(".cyt"):
            files[name] = text_of(ROOT / name)
            if old["files"].get(name) != files[name] or name in LOOSE:
                roots.append(name)
                seen.add(files[name])

    for name in sorted(LOOSE - files.keys()):
        files[name] = old["files"][name]
        roots.append(name)

    def add(kind, body):
        if body in seen:
            return
        seen.add(body)
        name = f"{kind}/{hashlib.sha256(body.encode()).hexdigest()[:16]}/main.cyt"
        files[name] = body
        roots.append(name)

    for name in sorted(listed):
        if name.endswith(".md") and (name.startswith("docs/") or name == "README.md"):
            for match in FENCE.finditer(text_of(ROOT / name)):
                add("documents", match[1])
        elif name.endswith(".rs"):
            for match in LITERAL.finditer(text_of(ROOT / name)):
                body = match[2] if match[2] is not None else unescape(match[3])
                if re.search(r"\bfn \w+\s*[<(]", body) and "{" in body:
                    add("embedded", body)
    return files, roots


def execute(compiler, inventory, scratch, jobs):
    keys = list(inventory["observations"])
    runner = frozen.ByteRunner(compiler, inventory, scratch)
    with ThreadPoolExecutor(jobs) as pool:
        return dict(zip(keys, pool.map(runner.run, keys)))


def encode(record):
    return {k: v.hex() if isinstance(v, bytes) else v for k, v in record.items()}


def decode(record):
    return {k: bytes.fromhex(v) if isinstance(v, str) else v for k, v in record.items()}


def load_supplement():
    body = SUPPLEMENT.read_bytes()
    if hashlib.sha256(body).hexdigest() != SUPPLEMENT_DIGEST:
        raise SystemExit("start.json.gz SHA256 differs")
    return json.loads(gzip.decompress(body))


def check(wanted, results, published):
    problems = [f"unexpected observation {key}" for key in results.keys() - wanted.keys()]
    for key, want in sorted(wanted.items()):
        if published and key.split("|")[0] in PUBLISHED:
            continue
        problems += [f"{key}: {error}" for error in frozen.differences(want, results.get(key))]
    return problems


def self_test(wanted):
    assert not check(wanted, dict(wanted), False)
    controls = 0
    for key, record in wanted.items():
        broken = [None, {**record, "exit": record["exit"] + 1}]
        for field in ("stdout", "stderr", "header"):
            value = record[field]
            if value is not None:
                broken.append({**record, field: bytes([value[0] ^ 1]) + value[1:] if value else b"X"})
        for got in broken:
            assert frozen.differences(record, got), key
            controls += 1
    first = next(iter(wanted))
    assert check(wanted, {k: v for k, v in wanted.items() if k != first}, False)
    assert check(wanted, {**wanted, "extra|hosted": wanted[first]}, False)
    for key in frozen.STAGES["2.4"]:
        changed = {**wanted[key], "stdout": wanted[key]["stdout"] + b"\n"}
        assert check(wanted, {**wanted, key: changed}, False) and check(wanted, {**wanted, key: changed}, True)
        controls += 2
    print(f"self-test PASS: {len(wanted)} records, {controls + 2} negative controls")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("compiler", nargs="?", type=Path)
    parser.add_argument("--scratch", required=True, type=Path)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--published", action="store_true", help="同梱版を提供するコンパイラを比べるときに付ける")
    parser.add_argument("--capture", action="store_true")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if hashlib.sha256(frozen.INVENTORY.read_bytes()).hexdigest() != frozen.DIGEST:
        parser.error("frozen inventory SHA256 differs")
    old = linkage.load_inventory(path=frozen.INVENTORY)
    args.scratch.mkdir(parents=True, exist_ok=True)
    if args.compiler is None and not args.self_test:
        parser.error("compiler is required")
    if args.capture:
        if SUPPLEMENT.exists():
            parser.error(f"{SUPPLEMENT} already exists")
        files, roots = collect(old)
        keys = [f"{root}|{profile}" for root in roots for profile in PROFILES]
        results = execute(args.compiler.resolve(), {"files": files, "observations": {key: {} for key in keys}},
                          args.scratch / "supplement", args.jobs)
        record = {"compiler_sha256": hashlib.sha256(args.compiler.read_bytes()).hexdigest(), "files": files,
                  "observations": {key: encode(value) for key, value in results.items()}}
        body = json.dumps(record, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode()
        SUPPLEMENT.write_bytes(gzip.compress(body, 9, mtime=0))
        print(f"captured {len(roots)} inputs, {len(keys)} observations")
        return 0
    supplement = load_supplement()
    wanted = {key: decode(value) for key, value in supplement["observations"].items()}
    if args.self_test:
        self_test(wanted)
        frozen.self_test(old)
        return 0
    compiler = args.compiler.resolve()
    results = execute(compiler, supplement, args.scratch / "supplement", args.jobs)
    failures = check(wanted, results, args.published)
    old_results = execute(compiler, old, args.scratch / "frozen", args.jobs)
    failures += frozen.check_all(old, old_results, "2.4")
    (args.scratch / "failures.json").write_text(json.dumps(failures, ensure_ascii=False, indent=1), "utf-8")
    for failure in failures[:40]:
        print(f"FAIL {failure}")
    print(f"{len(results)} supplement + {len(old_results)} frozen observations; {len(failures)} failures")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
