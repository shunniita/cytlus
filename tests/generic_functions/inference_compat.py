"""型引数推論の導入前後で、生成Cと位置を含む診断をバイト単位で比べる。

python3 tests/generic_functions/inference_compat.py save <開始版cytlusc> <保存先> [--source-root <開始版の作業ツリー>]
python3 tests/generic_functions/inference_compat.py compare <cytlusc> <保存先> [--negative-control]
"""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
PROFILES = {"hosted": [], "freestanding": ["--freestanding"]}
OMITTED = b"error: generic function requires explicit type arguments"


def sources(root):
    return {
        path.relative_to(root).as_posix(): path.read_bytes()
        for path in sorted((root / "tests").rglob("*.cyt"))
    }


def hashes(files):
    return {name: sha256(data).hexdigest() for name, data in files.items()}


def explicit_entries(files):
    # checked_shifts/standalone.cyt のように、呼び出しが依存先だけにある場合も含める。
    entries = {name for name, data in files.items() if b"::<" in data}
    imports = {
        name: {
            Path(name).with_name(module.decode() + ".cyt").as_posix()
            for module in re.findall(rb"\bimport\s+(\w+)\s*;", data)
        }
        for name, data in files.items()
    }
    while True:
        more = {name for name, modules in imports.items() if modules & entries} - entries
        if not more:
            return entries
        entries.update(more)


def observe(compiler, inputs, entry, profile):
    result = subprocess.run(
        [compiler, *PROFILES[profile], entry], cwd=inputs, capture_output=True, timeout=30
    )
    if result.returncode == 0 and result.stdout and not result.stderr:
        return "accepted", result.stdout
    if (result.returncode == 1 and not result.stdout
            and result.stderr.startswith(b"error: ") and b" --> " in result.stderr):
        return "rejected", result.stderr
    raise ValueError(
        f"{entry} [{profile}] unexpected exit={result.returncode} "
        f"stdout={len(result.stdout)} bytes stderr={result.stderr[:300]!r}"
    )


def output_path(directory, entry, profile, status):
    suffix = {"accepted": ".c", "rejected": ".stderr"}[status]
    return directory / profile / (entry + suffix)


def capture(compiler, directory, files):
    explicit = explicit_entries(files)
    excluded = []
    observations = {}
    for entry in files:
        results = {p: observe(compiler, directory / "inputs", entry, p) for p in PROFILES}
        if any(OMITTED in data.splitlines() for status, data in results.values()
               if status == "rejected"):
            excluded.append(entry)
            continue
        for profile, (status, data) in results.items():
            if status == "accepted" and entry not in explicit:
                continue
            path = output_path(directory, entry, profile, status)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            observations.setdefault(entry, {})[profile] = status
    return observations, excluded


def save(compiler, directory, source_root):
    # cargo clean や作業ツリーの片付けで開始版の記録が消えないよう、リポジトリの外に置く
    if directory.is_relative_to(ROOT):
        raise ValueError("保存先はリポジトリの外を指定してください")
    # 後からテストが増えても同じ入力集合で作り直せるよう、開始版の作業ツリーから集められるようにする
    files = sources(source_root)
    commit = subprocess.run(["git", "-C", str(source_root), "rev-parse", "HEAD"],
                            capture_output=True, text=True, check=True).stdout.strip()
    directory.mkdir(parents=True, exist_ok=False)
    for entry, data in files.items():
        path = directory / "inputs" / entry
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    observations, excluded = capture(compiler, directory, files)
    count = sum(map(len, observations.values()))
    if not count:
        raise ValueError("比較対象がありません")
    manifest = {
        "compiler_sha256": sha256(compiler.read_bytes()).hexdigest(),
        "source_commit": commit,
        "inputs": hashes(files),
        "excluded": excluded,
        "observations": observations,
        "count": count,
    }
    (directory / "manifest.json").write_bytes((json.dumps(manifest, indent=2) + "\n").encode())
    print(f"saved inputs={len(files)} entries={len(observations)} observations={count} "
          f"excluded={len(excluded)} directory={directory}")


def first_difference(expected, actual):
    for i, (left, right) in enumerate(zip(expected, actual)):
        if left != right:
            return i
    return min(len(expected), len(actual))


def compare(compiler, directory, negative_control):
    manifest = json.loads((directory / "manifest.json").read_bytes())
    inputs = directory / "inputs"
    if hashes(sources(inputs)) != manifest["inputs"]:
        raise ValueError("保存した入力ファイルが変わっています")
    count = differences = 0
    for entry, profiles in manifest["observations"].items():
        for profile, status in profiles.items():
            expected = output_path(directory, entry, profile, status).read_bytes()
            if negative_control and count == 0:
                expected += b"\n"
            actual_status, actual = observe(compiler, inputs, entry, profile)
            count += 1
            if status != actual_status or expected != actual:
                differences += 1
                offset = first_difference(expected, actual)
                print(f"DIFF {entry} [{profile}] byte={offset} "
                      f"expected {status} {expected[offset:offset+80]!r} "
                      f"actual {actual_status} {actual[offset:offset+80]!r}", file=sys.stderr)
    if not count or count != manifest["count"]:
        raise ValueError("保存した観測の件数が一致しません")
    print(f"observations={count} matched={count - differences} differences={differences}")
    return int(differences != 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("save", "compare"))
    parser.add_argument("compiler", type=Path)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--negative-control", action="store_true",
                        help="比較時に最初の観測のコピーだけを変更する（不一致で終了コード1）")
    parser.add_argument("--source-root", type=Path, default=ROOT,
                        help="save で入力を集める作業ツリー（既定はこのスクリプトのリポジトリ）")
    args = parser.parse_args()
    compiler = args.compiler.resolve(strict=True)
    directory = args.directory.resolve()
    if args.mode == "compare":
        return compare(compiler, directory, args.negative_control)
    if args.negative_control:
        parser.error("--negative-control は compare 専用です")
    save(compiler, directory, args.source_root.resolve(strict=True))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, subprocess.TimeoutExpired) as error:
        sys.exit(f"ERROR: {error}")
