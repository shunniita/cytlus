# allocator 検証記録

## 1.1 検証環境と開始版（2026-12-24）

開始版は `c744bdf`。PR #20 の統合 `e540ef5` と、その後の診断の重複の修正 `f3aeb93` を含む。Windows は作業ツリー、WSL は `git archive` の展開先で、それぞれ `cargo build --locked --bin cytlusc` を実行した。

証拠は `%USERPROFILE%/AI-Temp/work/allocator-impl-1798065489886/t11/` にあり、後続タスクでも使う。

| 保存物 | SHA-256 |
|---|---|
| `windows/cytlusc-start.exe` | `bc1083419727d395b838aeffb578bb6b8fbe9e0e85ed32d806a5bfe0bcdb2f77` |
| `wsl-ubuntu/cytlusc-start` | `f7c15c8fddc819febafb8a4289cc07d8de4ba1005a30f27857240011775fb733` |

| ツール | Windows 11 | WSL Ubuntu 26.04.1 |
|---|---|---|
| Rust / Cargo | 1.100.1 | 1.100.1 |
| Python | 3.14.7 | 3.14.4 |
| PowerShell | 7.7.1 | 7.7.0 |
| GCC | ucrt64 16.2.0 | 14.3.0 |
| Clang | ucrt64・clang64 23.1.6 | 18.1.8 |
| MSVC | 19.44.35230 | 対象外 |

正しい入力と、意図的に違反する入力の両方で検出器を確かめた。

| 構成 | AddressSanitizer | UndefinedBehaviorSanitizer |
|---|---|---|
| Windows clang64 Clang | 使える | 使える |
| Windows ucrt64 GCC・Clang | 使えない（ライブラリ不足） | GCC は使えない。Clang は正しい入力だけ動き、違反の検出には使えない |
| Windows MSVC | 使えない（`clang_rt.asan_static_runtime_thunk-x86_64.lib` がない） | 対象外 |
| WSL GCC・Clang | 使える | 使える |

両環境と両プロファイルで次を確かめた。

- 範囲の開始・終了で所有元を移動する式は、関数とメソッド、共有と可変の8通りすべてで `use of moved value` になる。
- 要素の可変借用と `.len` を同じ式に書いた3通りは受理され、hosted 版を GCC・Clang でビルドして終了値0になる。

Windows の `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --all-targets` は終了値0。試験が呼ぶ `python` には実体のある Python を PATH の先頭に置く必要がある。

## 1.2 既存入力の比較範囲（2026-12-24）

[固定比較](../../../tests/allocator/README.md)を追加した。開始版の記録 `tests/allocator/compat/start.json.gz` の SHA-256 は `1e47fc1917ce61adf939687a357183d4c6200f1c37b8517c19460d5ec3440b64`。

| 実行 | 結果 |
|---|---|
| 開始版との比較（Windows） | 13,588観測、差分0 |
| 開始版との比較（WSL、Linux 用の開始版） | 13,588観測、差分0 |
| 自己試験 | 追加した記録に45,338件、固定済みの記録に9,847件の欠測・終了値の変更・1バイトの変更を与え、すべて検出 |
