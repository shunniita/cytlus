# Task 1 生成 C の比較基準と関数 ID 単位の出力管理

開始版は `d28c18cdabb6100a41961345f99b7becaddf1eb0`。採取・比較手順は `72bfa416c476e735435355e898c7f8b669cdfdfc`、検証した実装版は `15b19ebd44b4662959cbd6b1e202f411e49b33c5`。要件・設計・タスク計画の承認済み SHA-256 は [spec.json](../spec.json) と一致した。タスク完了のチェックは承認ハッシュの算出規則に従って未チェックに戻して照合した。

## 検証結果

Windows x86_64 MSVC、rustc 1.100.0、PowerShell 7.6.9、GCC 16.2.0、Clang 23.1.3 を使用した。MSYS2 UCRT64 と同梱の PowerShell を PATH の先頭に置いた。

| 検証 | 結果 |
|---|---|
| `cargo build --locked` | 開始版・実装版とも終了 0。各版に独立した `CARGO_TARGET_DIR` を指定した。 |
| `cargo test` | 終了 0。1,588 成功、失敗・無視 0。 |
| `cargo clippy --all-targets` | 終了 0。警告 0。 |
| `cargo fmt --check`、`rustfmt --edition 2024 --check tests/generic_functions/api.rs` | ともに終了 0。 |
| `tests/generic_functions/compare_baseline.ps1` | 終了 0。210 入力 × 2 プロファイル × 3 入口で 1,260 観測。受理 1,178、拒否 82、差分 0。自己比較に成功。末尾空白・末尾改行・観測欠落の対照をすべて拒否。 |
| `tests/e2e/compare_baseline.ps1` | 終了 0。122 入力 × 2 構成で 244 実行。終了状態・タイムアウト有無・標準出力の差分 0。 |
| `pwsh -NoProfile -File tests/run_compact.ps1` | 終了 0。14 段すべて成功。失敗・無視・スキップ 0。段別の成功数を下表に示す。 |
| `git diff --check d28c18c` | 終了 0。既存のスナップショットに差分なし。 |

初回の `cargo test` では、GCC を使う既存の C コンパイルテスト 4 件が標準エラーなしで終了 1 になった。サンドボックス外で `cargo test` を完走した。E2E の実行比較と標準検証では、`TMP` と `TEMP` を `target/generic-functions/tmp` に設定した。

| 標準検証の段 | 成功数 |
|---|---:|
| rust | 1,588 |
| snapshot | 122 |
| arith | 9,564 |
| gcc-e2e、clang-e2e、gcc-e2e-o2、clang-e2e-o2 | 各 122 |
| gcc-e2e-c23、clang-e2e-c23 | 各 1 |
| contract | 1 |
| order-contract | 140 |
| order | 4 |
| float | 18 |
| float-release | 47 |

## 比較方法

1. 実装前の作業ツリーにおいて `CARGO_TARGET_DIR=target/generic-functions/baseline` で `cargo build --locked` を実行し、開始版の CLI と公開ライブラリを保存した。実装版は `target/generic-functions/candidate` に同じ設定でビルドした。
2. 両版で同じ [API ドライバー](../../../../tests/generic_functions/api.rs) を `rustc --edition 2024 tests/generic_functions/api.rs --extern cytlus=<各版のdebug/libcytlus.rlib> -L dependency=<各版のdebug/deps> -o <各版のapi.exe>` でリンクした。
3. [比較スクリプト](../../../../tests/generic_functions/compare_baseline.ps1) に `-Compiler`、`-ApiDriver`、`-LogDirectory`、`-Revision` を渡した。開始版は `-CheckComparison`、実装版は `-BaselineManifest <開始版のmanifest.json>` を追加した。開始版で追跡されていた `.cyt` 208 件に受理・拒否例各 1 件を加え、両版に同じ絶対パスを渡した。
4. CLI、`compile_with_profile`、`compile_program` の標準出力・標準エラーを `CapturedCommand.psm1` の UTF-8 ログへ採取した。生成 C や診断の改行と末尾空白を保持し、終了コードと両ログの SHA-256 に加え、各ログのバイト列を直接比較した。API の拒否結果は診断の順序と Span を記録し、複数ファイルの API は元ファイル・行・列の表示も照合した。
5. `tests/e2e/compare_baseline.ps1 -BaselineExe <開始版CLI> -CurrentExe <実装版CLI> -LogDirectory target/generic-functions/e2e` を GCC C11 `-O0` と Clang C11 `-O2` で実行した。

版と実行ファイルの SHA-256、入力の一覧と SHA-256、観測結果は `target/generic-functions/{baseline,candidate}/verified/manifest.json` に保存した。ビルド・検証のログと終了コードは `target/generic-functions/` 以下の各 `.log` と `.exit` にある。E2E の実行比較は `e2e/compare.json`、標準検証の段別ログは `target/test-logs/20261122T112039297Z-7c421596deed4534bfea4daca3eb603c/` にある。

| 版 | CLI の SHA-256 | API ドライバーの SHA-256 |
|---|---|---|
| 開始版 | `E1252D25DBD24A9515823E75045CACC0D1F2C61689214A95A820C7F2A5830A03` | `EC8D2D3159B605C1FD8D2081AC02D6459941F4816CDD54C606667F5E058C7BDD` |
| 実装版 | `031D057C585F67FD8B257B40953D9EA0902B3A43B18A689560237F96A9E09CB4` | `4104C670D6E7CFCD0443E711E927A9DD76C8951214CB7BB2643598A8DA21C8F9` |

## タスクと要件への対応

| タスク | 要件 | 証拠 |
|---|---|---|
| 1.1 | 8.4、9.4 | 追跡済みの C 生成入力と、比較・シフト・名前付き型の構築・`std` の型と組み込み演算を含む受理例・拒否例で出力を照合した。 |
| 1.2 | 7.4、8.3、8.4 | `ValidatedProgram` が ID で署名、通常関数の本体、extern 宣言を参照する。C 名収集と生成に同じ列挙を使う。通常関数と extern の併存、固定 C 名とローカル名の衝突は `tests/modules/cases/c_name_global_clash/main.cyt` などの基準比較で照合した。 |
| 1.3 | 2.2、5.3、7.4、8.4 | `CNames` の一時名・戻り値名と `CodeGenerator` の現在関数に ID を使う。共通の本体 Span を与えた二つの ID のスロットと宣言が独立することを直接テストした。既存の評価順と defer の検証も通過した。 |
| 1.4 | 7.4、8.4 | 境界検査・文字列・演算ヘルパー・評価計画の使用を関数 ID と Span で扱う。共有 Span の片方だけを保持したときは片方の評価計画の出力で検査を通過し、両方を保持したときはもう一方の出力漏れを検出する。既存の保持起点と単一ソース経路を基準比較で照合した。 |

## 認知的・循環的複雑度

`cccc 1.8.0 --no-cache --table` と JSON 出力を変更前後に実行した。対象は既存 Rust ファイル 10 件と新規 API ドライバー 1 件。解析エラー 0。集計は 1,410 → 1,452 関数・クロージャ、認知的複雑度 1,654 → 1,653、循環的複雑度 2,687 → 2,738。新規ドライバーを除く実装版の合計は 1,648 / 2,726。新規関数で最大の認知的複雑度は API ドライバーの `main` の 5。前後の全関数は `target/generic-functions/cccc-{before,after}.{txt,json}` に保存した。

| 処理 | 変更前 | 変更後 |
|---|---:|---:|
| `CNames::build` | 40 / 24 | 40 / 24 |
| `allocate_evaluation_temps` | 19 / 8 | 19 / 8 |
| `planned_temp_sites` | 4 / 4 | 3 / 3 |
| `allocate_function_names` | 8 / 6 | 8 / 6 |
| `collect_module_nested_spellings` | 11 / 8 | 11 / 8 |
| `collect_and_allocate_fixed_names` | 15 / 9 | 15 / 9 |
| `allocate_ordinary_names` | 13 / 10 | 13 / 10 |
| `allocate_all_nested_names` | 11 / 8 | 11 / 8 |
| `allocate_module_names` | 0 / 1 | 0 / 1 |
| `source_declarations` | 4 / 5 | 4 / 5 |
| `CodeGenerator::generate` | 22 / 24 | 22 / 24 |
| `format_signature`、`generate_function`、`generate_return` | 2 / 2、3 / 3、1 / 2 | 2 / 2、3 / 3、1 / 2 |
| `PlanLedger::assert_kept_rendered` | 1 / 2 | 0 / 1 |
| `PlanLedger::assert_rendered_uses` | — | 1 / 2 |
| `KeepSet::compute` | 27 / 17 | 22 / 18 |
| `finish_model`、`validate_for_compilation` | 0 / 1、0 / 1 | 0 / 1、0 / 1 |

`KeepSet::compute` の循環的複雑度の増加 1 は、変更前に添字の境界で行っていた判定を、未到達の通常関数・extern・到達済みの通常関数の 3 分岐にしたことによる。補助関数の実体は従来の演算計画で共有する。

## レビューと完了判定

レビューはタスク計画指定のインライン方式で実施した。

- VERDICT: APPROVED
- RED_PHASE_OUTPUT: N/A（振る舞いを維持するリファクタリング。比較器は差分と欠落を与えて検証）
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 1.1–1.4 の完了
- GAPS: 独立レビューと汎用関数の機能全体の検証は今回の対象外。
