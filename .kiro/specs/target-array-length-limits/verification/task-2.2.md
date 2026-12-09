# 2.2 固定長配列と集約型の統合検証

対象版は `c877a14bda2af11bb7b79cfe1a3febcfbd1c1160`。開始版は `956114dd53c25bd2a3f4214451b6f7822972d69a`。shunniitaが承認した設計のSHA-256を [spec.json](../spec.json) に記録した。タスクの承認は2026-11-22の進行委任に基づく。

## 実行結果

Windows x86_64 MSVC、rustc / Cargo 1.99.1、PowerShell 7.6.9、GCC 16.2.0、Clang 23.1.3で実行した。実行プロセスのPATHは `C:/msys64/ucrt64/bin` を先頭、Codexランタイムに同梱のPowerShellディレクトリをその直後に置いた。重い検証は直列に実行した。

| 検証 | 結果 |
|---|---|
| `cargo build` | 終了0。CLIを先にビルドした。 |
| `cargo test` | 終了0。1,586成功、失敗・無視0。 |
| `pwsh -NoProfile -File tests/run_compact.ps1` | 終了0。14段すべて成功。下表に各段の件数を示す。 |
| `python target/array-limits/compare-snapshot-bytes.py` | 終了0。標準スナップショットの122入力で、開始版と実装版のCLI標準出力が生バイトで一致。各出力の長さとSHA-256は `target/array-limits/snapshot-bytes.json`。 |
| `git diff --exit-code 956114d -- tests/snapshot/expected` | 終了0。期待ファイルに差分なし。 |
| `cargo fmt --check`、`git diff --check 956114d` | いずれも終了0。 |

`cargo build`、`cargo test`、標準検証の出力と終了値は `target/array-limits/` の `cargo-build.{log,exit}`、`cargo-test.{log,exit}`、`run-compact.{log,exit}`。標準検証の各段の原本は `target/test-logs/20261122T005205852Z-7473276b57874043a77798f5a1f17d61/`。

| 段 | 成功数 | 失敗 | 無視・スキップ | 終了コード |
|---|---:|---:|---:|---:|
| `rust` | 1,586 | 0 | 0 | 0 |
| `snapshot` | 122 | 0 | 0 | 0 |
| `arith` | 9,564 | 0 | 0 | 0 |
| `gcc-e2e` | 122 | 0 | 0 | 0 |
| `clang-e2e` | 122 | 0 | 0 | 0 |
| `gcc-e2e-o2` | 122 | 0 | 0 | 0 |
| `clang-e2e-o2` | 122 | 0 | 0 | 0 |
| `gcc-e2e-c23` | 1 | 0 | 0 | 0 |
| `clang-e2e-c23` | 1 | 0 | 0 | 0 |
| `contract` | 1 | 0 | 0 | 0 |
| `order-contract` | 140 | 0 | 0 | 0 |
| `order` | 4 | 0 | 0 | 0 |
| `float` | 18 | 0 | 0 | 0 |
| `float-release` | 47 | 0 | 0 | 0 |

開始版は `git archive 956114d Cargo.toml Cargo.lock src` を `target/array-limits/base-956114d/` へ展開し、そこで `cargo build --locked --target-dir` に同ディレクトリの `target` の絶対パスを渡してビルドした。両CLIをリポジトリルートから同じ入力パスで起動した。

## タスクと要件への対応

| タスク | 要件 | 証拠 |
|---|---|---|
| 1.1 | 1.1–1.4、2.1 | `finish_model` で通常・ジェネリックの両経路を検査する。既存の値包含順を使い、上限+1で飽和させる。違反位置はソース順に整列し、同じ範囲を1件にする。 |
| 1.2 | 1.1–1.4、2.1、3.2 | 新規9件でスカラー幅、積、集約型の和、具体化、非到達宣言、重複抑制、循環診断、CLIの出力を照合した。次元上限超過は既存のパーサーテストが照合する。 |
| 2.1 | 2.1、3.1 | [言語仕様書の配列宣言](../../../../docs/LANGUAGE_SPEC.md#配列宣言)を設計と照合した。サイズ下限の上限、各次元の上限、適用対象と時期、C処理系の判定範囲を記載した。 |
| 2.2 | 1.1–1.4、2.1–2.2、3.1–3.2 | 標準検証の結果を上表に記録した。生成Cの実行、値渡し・戻り値・添字、freestandingのヘッダー契約を既存テストで確認した。 |

### REDとGREEN

- `70c6386` にCLIテストだけを追加した状態で `cargo build` は終了0。`cargo test --test type_diagnostics oversized_array_reports_the_full_cli_diagnostic -- --exact` は終了101、0成功・1失敗。CLIが超過入力を終了0で受理した。原本は `target/array-limits/red-build.log` と `red-cli.log`。
- 検査の追加後、同じコマンドは終了0、1成功・失敗0。終了1、空の標準出力、位置・キャレットを含む標準エラー全文を照合した。原本は `target/array-limits/green-build.log` と `green-cli.log`。最終版の同じケースも `cargo-test.log` で成功を確認した。

## 認知的・循環的複雑度

`cccc 1.8.0` を使用。変更前と変更後で同じファイル・設定を使い、表とJSONはいずれも終了0。対象6ファイルで解析エラーは前後とも0。解析した関数数は734から759、認知的・循環的複雑度の合計は628 / 1241から658 / 1294。表は `target/array-limits/cccc-{before,after}.txt`、JSONは同名の `.json` に保存した。

```powershell
cccc --no-cache --table src/semantic.rs src/semantic/generic_types/instances/validation.rs src/semantic/generic_types/globals.rs tests/generic_types_contract.rs tests/modules.rs tests/type_diagnostics.rs
cccc --no-cache src/semantic.rs src/semantic/generic_types/instances/validation.rs src/semantic/generic_types/globals.rs tests/generic_types_contract.rs tests/modules.rs tests/type_diagnostics.rs
```

| 関数 | 変更前（認知 / 循環） | 変更後（認知 / 循環） |
|---|---:|---:|
| `analyze_for_compilation` | 6 / 7 | 6 / 7 |
| `analyze_generic_semantics` | 6 / 5 | 6 / 5 |
| `finish_model` | 0 / 1 | 0 / 1 |
| `resolve_globals` | 10 / 7 | 10 / 7 |
| `analyze_statements` | 56 / 26 | 56 / 26 |
| `freeze` | 1 / 2 | 1 / 2 |
| `finish_globals` | 3 / 3 | 3 / 3 |
| `object_size_lower_bound` | — | 2 / 10 |
| `object_field_sum` | — | 0 / 1 |
| `check_object_sizes` | — | 10 / 9 |
| `record_array_uses` | — | 3 / 3 |
| `assert_object_size_errors` | — | 0 / 1 |
| `object_size_array_boundaries_follow_c_representation_widths` | — | 5 / 4 |
| `object_size_struct_sums_and_enum_max_payload_include_only_value_bytes` | — | 8 / 5 |
| `object_size_checks_concrete_and_closed_array_uses` | — | 2 / 3 |
| その他の追加テスト6件 | — | 各0 / 1 |

## Review Verdict

- VERDICT: APPROVED
- TASK: 1.1、1.2、2.1、2.2
- MECHANICAL_RESULTS: テスト、差分、承認ハッシュ、対象境界を確認した。対象差分に未完了の印や埋め込み資格情報の追加はなかった。REDとGREENを確認した。
- FINDINGS: 対象範囲内に修正必須の指摘なし。標準スナップショットランナーは改行と末尾空白を正規化するため、開始版との生バイトの比較を追加した。
- SUMMARY: 委譲先コンテキスト内で、承認済み設計、実際の差分と検証ログを照合した。

## Validation Report

- DECISION: GO（ローカル技術検証）
- INTEGRATION: 通常経路が記録した配列型と、ジェネリックの具体化が記録した配列型は、同じ検査に届く。既存の意味検査に成功したときだけ検査を実行する。型モデルを公開する前に一時記録を取り出す。
- COVERAGE: 要件8件を上表のタスクへ対応付けた。
- DESIGN: C生成、出力保持、型の配置規則には変更がない。診断は既存の意味解析エラー経路で返す。
- OWNERSHIP: LOCAL
- BLOCKED_TASKS: なし。全4タスクを完了した。
- LIMITATIONS: 独立レビュー、GitHub Actions、ILP32での実行、大きな境界例のCビルドは未確認。
