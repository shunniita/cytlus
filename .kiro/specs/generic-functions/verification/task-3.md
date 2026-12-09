# Task 3 汎用関数の宣言時検査

開始版は `682e747321f191afa0d38f260eed9d7444f2f9cd`。実装版は `490a59189f51177b0408087b175ab3362eaae33b`。要件、設計、タスク計画の内容を [spec.json](../spec.json) の承認済み SHA-256 と照合した。UTF-8、LF で計算し、タスク計画のチェックは未完了に正規化した。

## 要件とテスト

| タスク | テストした振る舞い |
|---|---|
| 3.1 | 型と値の名前空間、型仮引数による型名の隠蔽、重複、予約名との衝突、`main<T>`、`#[export]`、非公開型を格納しない型引数に含む公開署名を照合した。 |
| 3.2 | 未使用の宣言で固定サイズ上限、配列の move 要素、値位置の `Unit` を検査した。schema の膨張と値包含循環を診断し、別の型を使う式の誤りも報告した。 |
| 3.3 | `T` と `U` の不一致、全経路の返却、演算・条件・cast・アクセス・match の型制約、型引数と値引数、置換署名によるリテラルの型付けを照合した。未使用の本体からの閉じた呼び出しを一時型表で検査し、置換署名と値引数の独立した誤りを確認した。明示型引数付きの `checked_add` は補助モジュールを要求しない。 |
| 3.4 | `Phantom<T>` の copy、`Box<T>` や `[T; N]` と格納値の move、配列要素の値読み取り・代入、`[x, x]`、フィールド更新、所有・観察 match を検査した。`std.Option<T>` と `std.Result<T, E>` も使用した。 |
| 3.5 | 共有・可変参照と配列要素の貸出し、競合、境界、参照の保存・返却、参照先の持ち出しと置換、defer 内の汎用呼び出し、copy フィールドを読む defer による元の束縛の保護を検査した。 |

Task 3.4 は値仮引数からのフィールド更新も検証対象に挙げる。値仮引数は既存の言語仕様で不変なので、値仮引数からの更新は可変性違反を期待した。可変ローカルと可変参照では、copy フィールドの更新と move しうるフィールドの拒否を確認した。

公開入口は宣言時のエラーを元位置で返す。検査を通った汎用宣言や呼び出しには既存の暫定診断を返す。具体化と C 生成は Task 4 以降の作業単位に属する。

## 検証結果

Windows x86_64 MSVC、rustc 1.100.0、PowerShell 7.7.0、GCC 16.2.0、Clang 23.1.3。PowerShell は Task 2 の記録に従いワークツリー外から起動した。Git の開始版と候補版へTask 2 のワークツリー上の同一ファイルパスを渡した。

| 検証 | 結果 |
|---|---|
| RED `cargo test --locked --lib generic_function_body_checks_do_not_require_an_instance` | 終了 101。開始版では `T` と `U` の不一致の代わりに暫定診断が返った。ログは `target/task-3/red.log`。 |
| RED `cargo test --locked --lib call_targets_are_discovered_after_their_context_types_are_known` | 終了 101。配列リテラルの内側の呼び出しが欠け、辺が期待2件に対して1件だった。ログは `target/task-3/red-nested-calls.log`。 |
| Rust テスト | 終了 0。標準検証の `cargo test --all-targets --no-fail-fast` で 1,609 件成功、失敗・無視 0。別途の `cargo test --locked --doc` も終了 0。 |
| `cargo test --locked --lib semantic::generic_types::functions::tests` | 終了 0。宣言時検査の13テストを追試。標準検証後に追加したケースでは `Option` の構築、`Result` の match、網羅性、move と参照の競合、move 後の defer 登録、可変借用の権限を照合した。 |
| `cargo clippy --all-targets --locked -- -D warnings` と `cargo fmt --check` | ともに終了 0。Clippy の警告 0。 |
| `python3 tests/generic_types/docs.py` | 終了 0。受理 5、拒否 13、コードブロック 19。 |
| `tests/generic_functions/compare_baseline.ps1` | 終了 0。210 入力 × 2 プロファイル × 3 入口で 1,260 観測。受理 1,178、拒否 82。生成 C、診断のバイト列、終了状態の差分 0。 |
| `tests/e2e/compare_baseline.ps1` | 終了 0。122 入力 × 2 構成で 244 実行。終了状態、タイムアウトの有無、標準出力の差分 0。 |
| `pwsh -NoProfile -File tests/run_compact.ps1` | 単独で実行し、終了 0。14 段が成功。失敗・無視・スキップ 0。 |

最初の `cargo test` は GCC を起動する既存の4テストで失敗した。MSYS2 UCRT64 を PATH の先頭側に置くと、GCC の `cc1` と Clang が起動できることを確認した。標準検証の中断した分は `target/task-3/run-compact-host-slow.log` と `run-compact-before-nested-call-fix.log` にある。終了コードと各コマンドのログは `target/task-3/`、最終版の標準検証の各段のログは `target/test-logs/20261122T135741337Z-45e8e9dc09dc4e6793ea2a9be932da39/` にある。

基準版 CLI と API ドライバーは Task 1 の `d28c18cdabb6100a41961345f99b7becaddf1eb0` を使用した。バイナリの SHA-256 は Task 2 の基準版 manifest と照合した。候補版は同じ API ドライバーのソースをリンクした。入力ファイルのハッシュ、コマンドの出力と終了状態は Task 2 の `target/task-2/baseline-fast/manifest.json` と今回の `target/task-3/candidate/manifest.json` に記録した。

## 認知的・循環的複雑度

`cccc 1.8.0 --no-cache --table` と JSON 出力を使用した。変更前後の共通16ファイルは解析エラー0。関数・クロージャは 2,150 → 2,190、認知的複雑度の合計は 2,707 → 2,799、循環的複雑度の合計は 4,501 → 4,606。追加2ファイルは関数・クロージャ31件、合計28 / 55、解析エラー0。全関数の値は `target/task-3/cccc-{before,after,new}.{txt,json}` にある。

| 処理 | 変更前 認知的 / 循環的 | 変更後 認知的 / 循環的 |
|---|---:|---:|
| `parse_constructor` | 25 / 12 | 19 / 10 |
| `parse_explicit_function_call` | — | 2 / 3 |
| `collect_functions` | 22 / 17 | 24 / 18 |
| `check_object_sizes` | 10 / 9 | 13 / 11 |
| `type_call` | 24 / 19 | 27 / 21 |
| `call_signature` | — | 1 / 6 |
| `collect_calls` | — | 7 / 6 |
| `prepare_calls` | — | 3 / 3 |
| `resolve_callee` | 14 / 15 | 20 / 20 |
| `resolve_qualified_callee` | 5 / 6 | 8 / 7 |
| `check_assignment` | 7 / 7 | 10 / 8 |
| `resolve_pattern_enum` | 12 / 10 | 14 / 12 |

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.1–3.5
- MECHANICAL_RESULTS:
  - Tests: PASS。上表の実行ログを確認した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 期待型が別の呼び出しに依存する位置で、汎用呼び出しの辺が欠けていた。回帰テストで解消を確認した。
- REMEDIATION: 新しく解決した呼び出し先がなくなるまで、置換署名を補って本体を検査する。
- SUMMARY: タスク計画の指定に従い、元位置、名前の隠蔽、型表の分離、既存の参照・所有規則との接続をインラインで確認した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 3.1–3.5 の完了
- EVIDENCE: 実装版の差分、承認済みの要件・設計・タスク計画、上表の検証結果。標準検証後のコード差分はテストケースの追加のみ。
- GAPS: レビューはインライン方式。具体化と汎用関数の C 生成を含む受入確認は後続タスクの範囲。
