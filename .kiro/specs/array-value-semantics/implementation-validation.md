# array-value-semantics 統合検証

検証対象は修正コミット `6d8a4ce`。2026-09-28に実施。今回の記録更新はユーザーが指摘した必須修正3への対応であり、要件・設計・タスクの承認を追加・変更するものではない。

## 前回判定の訂正と修正

`2174f66` のGOは撤回し、本記録の再検証結果で置き換える。前回は標準スイートの成功を確認したが、CIが要求するfmtと、未対応配列returnの結果へアクセスする不正入力の確認が不足していた。検証結果の追跡可能なspec内記録も欠けていた。

- `tests/compile.rs` と `tests/bitwise_checks.rs` をedition 2024のrustfmtへ合わせた。変更はimport順と改行のみ。
- `CallResultTable::record_access` は起点の呼出しの戻り値がstructの場合だけ計画を生成する。既に診断された配列returnを計画へ入れず、既存の診断経路を維持する。
- `tests/type_diagnostics.rs::indexing_an_unsupported_array_return_reports_a_diagnostic_without_panicking` は実際のCLIで、診断1件、C出力なし、panicなしを確認する。修正前に `typing.rs:1049` のpanicを再現し、修正後に成功した。RED/GREENは `target/test-logs/revision-20260928/panic-{red,green}.log`。
- 修正4ファイルの独立レビューはAPPROVED。正常なstruct結果のscalar memberアクセスも一時変数で受ける承認済み規則は維持する。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: `pwsh -NoProfile -File tests/run_compact.ps1` は終了コード0。Rust 770、snapshot 83、算術3416、GCC/Clang C11 O0/O2各83、C23名前検証各1、出力契約1、float 18、float-release 43。失敗・SKIPなし。
  - Additional checks: 既存E2E runnerのC99 `*array*` はGCC/Clang O0/O2各9/9。生成C・const検証128/128、stack検証67/67。問題のCLI入力はdebug/releaseとも終了コード1、既存診断、stdout空、panicなし。
  - Format / Clippy: `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` は終了コード0。
  - TBD/TODO grep: 修正差分への追加なし。
  - Secrets grep: 修正差分に埋込みcredentialなし。
  - Smoke boot: PASS。Cyanから生成したCをGCC/Clangでコンパイル・実行し、fixtureの終了値またはtrapを照合。
- INTEGRATION:
  - Cross-task contracts: 計画表 → SemanticModel → ValidatedProgram → CNames/Codegenの一方向の経路を確認。今回の修正は計画を生成する入口で完結する。
  - Shared state consistency: 同じ完全式内のslot分離と完全式間の共有、局所的な置換表を維持。
  - Boundary audit: 配列parameter/returnの受理、非配列代入の順序、parser/AST、bounds checkへ拡張していない。
- COVERAGE:
  - Requirements mapped: 28/28。下表はタスクの割当てに加え、テスト本文・assertと実装を独立レビューで照合したもの。
  - Coverage gaps: 必須の未確認項目なし。下表と検証範囲の限定を参照。
- DESIGN:
  - Architecture drift: productionの責務分担に変更なし。検証補助の配置・運用上の差は下記「残す整理事項」に記録。
  - Dependency direction: Codegen/CNamesはValidatedProgramの公開経路だけを参照。計画生成はsemantic、命名はCNames、C表記はCodegenが担当。
  - File Structure Plan vs actual: src配下の計画済み9ファイルに一致。検証補助runnerの追加は下記の差異として扱う。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。tasksは25/25チェック済み（18サブタスク、統合タスク7、親グループ6件）。
- REMEDIATION: 必須修正なし。任意の整理事項は下記に残す。

## 今回の実行証拠

完全なコマンド・終了コード・stdout/stderrの保存先・環境・src/testsの実行前後hashは `target/test-logs/revision-20260928/verification.json`。開始時HEADは `2174f66` と修正差分、実行中に修正4ファイルを `6d8a4ce2d241ebf50019c37a0d3dc86c73967f0e` にコミットした。src/testsとCargo入力の実行前後hashは一致し、コミット後の内容に対応する。

| コマンド | 終了コード・結果 | 完全ログ |
|---|---|---|
| `cargo fmt --check` | 0 | `target/test-logs/revision-20260928/fmt.*.log` |
| `cargo clippy --all-targets -- -D warnings` | 0 | 同ディレクトリの `clippy.*.log` |
| `pwsh -NoProfile -File tests/run_compact.ps1` | 0、全12群成功 | 同ディレクトリの `canonical.*.log`、各群は `target/test-logs/20260928T112251815Z-16bf0b1742c64752ab886bd81f33ffd4/` |
| `pwsh -NoProfile -File tests/e2e/run_e2e.ps1 -Compiler <gcc/clang> -Std c99 -Opt <O0/O2> -Filter '*array*'` | 4コマンドとも0、各9/9 | `target/test-logs/revision-20260928/c99-*.log` |
| `python tests/array_value/run_generated_c.py --run-id revision-20260928` | 0、128/128 | `target/test-logs/array-value-generated-c-revision-20260928/summary.json` |
| `python tests/array_value/run_stack_usage.py --run-id revision-20260928` | 0、67/67 | `target/test-logs/array-value-stack-revision-20260928/summary.json` |
| debug/releaseの `cyanc` に `make()[0]` を含むsourceを渡す | どちらも1、診断のみ | `target/test-logs/revision-20260928/{debug,release}-panic.*.log` |

PowerShell 7.6.6はOSのtempディレクトリから実行した。処理系のバージョンは同ディレクトリの `environment-*.stdout.log` に保存。生ログはGit管理外の `target/` にあるため、本記録の検証コマンドとコミットを再実行の入口とする。

## 要件と証拠の対応

E2E番号は `tests/e2e/cases/`、semanticテストは `src/semantic.rs`、生成形テストは `src/codegen/tests.rs` を指す。

| 要件 | 具体的な証拠 |
|---|---|
| 1.1 | E2E 78–80の全要素・行・多次元コピー、wrapperの宣言・初期化・添字生成テスト。 |
| 1.2 | E2E 78のコピー先更新、79のrepeated/row/copied_cells更新後に元の値を確認。 |
| 1.3 | E2E 78のsource更新、79のmatrix/cells更新後にコピーの値を確認。 |
| 1.4 | E2E 79のwhole_source/whole_copyとcells/copied_cellsで内側配列の独立性を確認。 |
| 2.1 | E2E 78のlocal、79のfield・行・呼出し結果による初期化。 |
| 2.2 | E2E 79の `[ys, ys]` と各行の独立性。 |
| 2.3 | E2E 79の `Box { values: ys }` と元配列の独立性。 |
| 2.4 | E2E 78の型注釈なしコピー、79の型注釈なしfield・行・呼出し結果コピー。 |
| 2.5 | semanticの要素型不一致・配列長不一致、ValidatedProgramの拒否とC生成gateのテスト。 |
| 2.6 | E2E 79の同じysの複数出現で、一方だけを変更して他方と元配列を確認。 |
| 3.1 | semanticのmutable_array_typed_field_and_row_assignments_are_accepted、E2E 80。 |
| 3.2 | array_typed_assignment_uses_the_existing_mutability_ruleの不変root診断とspan。 |
| 3.3 | array_typed_field_assignment_through_a_parameter_uses_parameter_mutabilityの診断とspan。 |
| 3.4 | 旧D7テストで受理または既存可変性診断を期待し、診断件数も照合。 |
| 3.5 | 未定義名・field・不正indexの代入先で、原因診断だけが残るsemanticテスト。 |
| 3.6 | immutable_array_assignment_reports_mutability_and_type_mismatch_independentlyの2診断。 |
| 4.1 | E2E 80の入替え・自己代入、literal全葉の評価後に書く生成形テスト。 |
| 4.2 | E2E 81/82のtrap対spin、rootからのanchor順を照合する生成形テスト。 |
| 4.3 | dynamic anchorとcall-result合成の生成形で、各呼出しの出現回数を確認。 |
| 4.4 | call_result_accesses_use_local_value_slots_in_every_expression_context、E2E 83の短絡・反復・再帰。 |
| 5.1 | GCC/ClangのC99 array E2E、定義順・命名・生成形テスト。C99寿命は直接call-resultアクセスが残らない構造で確認。 |
| 5.2 | const_mutation.cyanのwrapperと配列内struct内配列へのC書込み拒否、書込みなし対照。 |
| 5.3 | 同fixtureのimmutable_boxの配列fieldへのC書込み拒否と対照。 |
| 6.1 | E2E 10–12、snapshot 83件。基準の既存77件ではwrapper対象7件だけを更新。 |
| 6.2 | E2E 79の配列field入りstruct全体初期化コピー、whole_struct_with_an_array_field_is_judged_by_mutability_onlyの全体代入受理。 |
| 6.3 | ValidatedProgramのparameter/return/if値/配列比較拒否、今回のarray-returnアクセスCLI回帰テスト。 |
| 6.4 | 配列型以外の代入にはArrayAssignPlanを記録しないテストと文書の保証範囲。 |
| 6.5 | slice・参照・alias・所有権・bounds checkの構文/意味規則追加がない差分監査。 |

struct全体の代入についてはsemanticの受理と既存Cのstruct代入経路を確認し、内側配列の双方向独立性は全体初期化コピーを実行して確かめている。すべての代入形を個別runtimeケースで網羅したという意味ではない。

## 残す整理事項と検証範囲

`tests/array_value/` のPython runnerはconst・資源量の実装証拠を収集する補助だが、タスク冒頭の「新しい検証laneを追加しない」に対し配置・運用上の差がある。既存E2Eと重複し、CIにも接続されていない。今回はユーザーが任意とした整理として残し、恒常CIテストへの統合とstack計測のspec配下への移動は行っていない。これらの成功を標準スイートの成功へ読み替えない。

小規模なコード整理、線形探索の計算量改善も今回の必須修正から分離した。スタックの測定値は当該処理系・最適化設定での結果であり、任意の配列長に対するメモリ上限の保証ではない。

今回の実測はWindows上。LinuxのリモートCI成功は未確認で、現在のworkflowにはmacOS検証はない。feature GOはローカルでの仕様適合検証であり、リリース承認やリモートCI成功を意味しない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: 修正コミット `6d8a4ce` のarray-value-semantics。
- EVIDENCE: `target/test-logs/revision-20260928/verification.json` の全体検証・実行結果・ソースhash、独立レビュー、28要件対応表、設計と境界の監査。
- GAPS: 必須の未確認項目なし。リモートCIとmacOSの実測は本結果に含めない。
- NOTES: 完了後の記録だけのコミットはsrc/tests/検証設定を変更しない。承認フラグは保持する。
