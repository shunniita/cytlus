# allocator 検証記録

## 1.1 検証環境と開始版（2026-12-24）

開始版は `c744bdf`。PR #20 の統合 `e540ef5` と、その後の診断の重複の修正 `f3aeb93` を含む。Windows は作業ツリーで、WSL は `git archive c744bdf` を展開した `~/src/alloc-start2` で、それぞれ `cargo build --locked --bin cytlusc` を実行した。

証拠は `%USERPROFILE%/AI-Temp/work/allocator-impl-1798065489886/t11/` にあり、後続タスクでも使う。

| 保存物 | SHA-256 |
|---|---|
| `windows/cytlusc-start.exe` | `bc1083419727d395b838aeffb578bb6b8fbe9e0e85ed32d806a5bfe0bcdb2f77` |
| `wsl-ubuntu/archive/cytlusc-start` | `dc23af16fea41a8c66feda3ac49afcfcb156fd9723694c8a8efc4413a4b64c2c` |

WSL の版は2回続けて作り直し、同じハッシュになることを確かめた。`wsl-ubuntu/` 直下の `cytlusc-start` は、別の処理が作業ツリーから作った版で上書きされたため使わない。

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

[固定比較](../../../tests/allocator/README.md)を追加した。開始版の記録 `tests/allocator/compat/start.json.gz` は `51c7ff0` の入力を Windows の開始版に渡して作り、比較の前に SHA-256 を照合する。値は `735a040ac39f6c3d7c3705922dfe0b5a33e5a329cb562b23944bc1058ec1b4f3`。

| 実行 | 結果 |
|---|---|
| 開始版との比較（Windows） | 13,590観測、差分0 |
| 開始版との比較（WSL、Linux 用の開始版） | 13,590観測、差分0 |
| 自己試験 | 追加した記録に45,350件、固定済みの記録に9,847件の欠測・終了値の変更・1バイトの変更を与え、すべて検出 |

固定済みの比較は `STD/007.cyt` の2観測だけを一部の文字列で判定する。この入力は開始版の全バイトも追加の記録に入れた。ログは `t12/` にある。
