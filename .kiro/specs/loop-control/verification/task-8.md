# Task 8: 最終統合検証の記録

Task 8の独立レビューに渡すため、標準検証、互換性比較、公開入口テスト、文書例、品質検査の証拠を照合した。実行結果は成功している。Task 8のチェック、機能全体のGO判定、人手による正式承認は、この記録では変更しない。

## 対象版と工程の状態

| 項目 | 対象・状態 |
|---|---|
| 開始版 | `b4c02c553937da282874aca9c57b9f44927fe843` |
| 検証対象版 | `ddfefb25a7d1d36c7f179c460d318d25b49eccea` |
| 作業場所 | `C:/build/Documents/GitFiles/newlang_to_C/target/wt-loop-control-completion` |
| 作業ブランチ | `verify/loop-control-completion` |
| Task 8開始時の差分 | `tests/loop_control/compat.ps1`のみ。制御担当が実測したWindows長パス修正を引き継いだ |
| 今回の成果物 | 上記修正の監査、`tests/loop_control.rs`のdefer境界テスト3件、本記録。コンパイラ本体の変更なし |
| Requirements | `approved: true`、主コンテキストのレビューはPASS、`human_reviewed: false` |
| Design | `approved: true`、独立レビューは2回FAIL。2回目は文面修正後のPASSを予測し、修正は主コンテキストで確認済み。修正後の独立再レビューは未実施 |
| Tasks | `approved: true`、主コンテキストで確認済み、`human_reviewed: false` |
| Implementation | `ready_for_implementation: true`。7.1・7.2はチェック済み、8は未チェック |

承認対象は[spec.json](../spec.json)に固定された3文書である。UTF-8・LFで読み、完了チェックを未完了へ正規化したSHA-256が、記録された3ハッシュすべてと一致することを確認した。工程進行の根拠は[workflow-delegation.md](../workflow-delegation.md)。仮承認によるローカル検証であり、設計の独立再レビューがPASSしたとは扱わない。コミット、push、PR、merge、公開は行っていない。

## 検証契約

全26基準を既存のテスト・文書・互換性比較へ対応付ける。設計のComponents and Interfaces 1〜5、Error Handling、Testing Strategy 1〜5に従い、文頭識別子の認識、最内ループの制御、deferの巻き戻し、move状態の合流、保守的な戻り値解析、未使用ラベルの抑制を確認対象とした。

Task 8の完了条件は、標準検証、開始版との比較、fmt、Clippyの成功、および指定11ファイルの複雑度記録である。既存ログは、コマンド、終了コード、全出力、対象版との関係を照合して再利用した。今回、重い標準検証は再実行していない。

以下のパスの基点を定める。

| 記号 | パス |
|---|---|
| `W` | 上記の検証用worktree |
| `R` | `C:/build/Documents/GitFiles/newlang_to_C` |
| `A` | `R/target/loop-control-audit-ddfefb2` |

## 実行結果とログ

制御担当からログを引き継ぎ、記録作成担当が内容と対応するファイルのハッシュを照合した。その後、同一ブロック内のLIFOと範囲の最終反復を直接検証する3件を追加し、該当バイナリ全件とfmt・Clippyを再実行した。表に実行担当と差分の範囲を示す。

| 検証コマンド | 対象・終了コード | 証拠 |
|---|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | `181f02a1b60d3e478d7e829ca6f2e05f3055cfea`、14群すべて0 | `R/target/lc-compact2.txt`、`R/target/test-logs/20261127T010432813Z-6eb21afa80414465914a26c0d09806ed/` |
| `pwsh -NoProfile -File tests/loop_control/compat.ps1 -NegativeControls` | 対象版と引継ぎ修正、0 | `W/target/test-logs/loop-control-task8/final-fresh.{log,exit}` |
| `pwsh -NoProfile -File tests/loop_control/compat.ps1` | 同じ差分、0 | `W/target/test-logs/loop-control-task8/final-cached.{log,exit}` |
| `cargo test --locked --offline --test loop_control` | 対象版、25件成功、0 | `W/target/test-logs/loop-control-task8/loop-control-rust.{log,exit}` |
| 同上、境界テスト追加後に記録作成担当が実行 | 対象版＋3件追加、28件成功、0 | `W/target/test-logs/loop-control-task8/loop-control-boundaries.{log,exit}` |
| `python tests/loop_control/docs.py` | 対象版、受理例の実行4件、拒否例12組、成功 | `W/target/test-logs/loop-control-docs/20261127T203441619306Z/` |
| `cargo fmt --check` | 同一対象版のクリーンな`R/target/wt-ca-base`、0 | `A/fmt.log`、`A/exits.json` |
| `cargo clippy --all-targets -- -D warnings` | 同上、0 | `A/clippy.log`、`A/exits.json`。Cargo成果物は`A/cargo/`に分離 |
| `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` | 記録作成担当が3件追加後の`W`で実行、各0 | `W/target/test-logs/loop-control-task8/boundary-{fmt,clippy}.{log,exit}` |
| `cccc --no-cache --table <指定11ファイル>`および同じ対象のJSON出力 | 開始版・対象版とも0、解析エラー0 | `A/check.py`、`A/complexity.json`、`A/{start,candidate}.{table,json}` |

文書例の結果は`results.json`、全27コマンドの引数・cwd・終了コードは`commands.json`にある。拒否を期待する12回のコンパイラ呼出しは終了1でCを出力せず、残る15コマンドは終了0。各コマンドのstdout/stderrも保存されている。文書、検証スクリプト、コンパイラ、C処理系、freestanding用C補助ファイルの実体ハッシュは`input-hashes.json`と一致した。親の成功報告だけで判定せず、これらの実ファイルを確認した。

### 標準検証の再利用根拠

標準検証は2026-11-27 01:04〜01:19 UTCに単独で実行された記録である。HEADのreflogは、その時間帯が`181f02a`の後、`ddfefb2`の前であることを示す。両版間の差分は`docs/LANGUAGE_SPEC.md`の戻り値解析に関する1文だけで、コンパイラ、テスト、設定は同一である。更新した文書は対象版の`docs.py`で別途検証済みである。今回追加したテスト3件は旧標準検証の2015件には含まれない。追加後のloop_controlバイナリ全28件、fmt、Clippyを別途実行し、他の標準検証群は再実行していない。

`A/prior-suite.py`と`A/historical-standard.json`は、集約ログの終了0、14群、各群のstdout/stderr計28ファイル、SHA-256、reflog、差分を記録している。記録作成時にも集約ログと28ファイルのハッシュ一致を確認した。

| 群 | 成功数 | 失敗・skip/ignore | 終了コード |
|---|---:|---|---:|
| rust | 2015 | 0・0 | 0 |
| snapshot | 124 | 0・0 | 0 |
| arith | 9564 | 0・0 | 0 |
| gcc-e2e / clang-e2e | 各124 | 各0・0 | 各0 |
| gcc-e2e-o2 / clang-e2e-o2 | 各124 | 各0・0 | 各0 |
| gcc-e2e-c23 / clang-e2e-c23 | 各1 | 各0・0 | 各0 |
| contract | 1 | 0・0 | 0 |
| order-contract | 142 | 0・0 | 0 |
| order | 4 | 0・0 | 0 |
| float | 18 | 0・0 | 0 |
| float-release | 55 | 0・0 | 0 |

通常E2EはC11のO0/O2をGCC・Clangで実行し、C23は予約名に関する選択ケースを実行している。`tests/e2e/run_e2e.ps1`の共通警告設定には`-Werror=unused-label`が含まれる。C23全ケースやCI全構成の実行を主張する記録ではない。

### 互換性400組とWindows長パス修正

`inventory.json`の200入口と2プロファイルを組み合わせた400組を比較した。ハッシュ管理対象は補助ファイルを含む238ファイルで、`expected_changes`は空である。各回とも開始版は受理384組・拒否16組だった。受理判定、生成C、診断出力を生バイトで比較し、400組すべて一致した。

| 実行 | 観測ディレクトリ | 結果 |
|---|---|---|
| fresh | `W/target/test-logs/loop-control/compat-b591b565f36b456a8836d5c57b7d6b1e/` | baselineを新規生成、400/400一致、負例対照3/3検出 |
| cached | `W/target/test-logs/loop-control/compat-5b1ac576b9224b019bf5fa854488ba0d/` | 同じbaselineを再利用、400/400一致 |

baseline世代は`71fb62419d2640a58bab9a5c3f879592`。比較対象の開始版実行ファイルの実測SHA-256は`3d06b21bcbb59c0f0678b71deb4a3200730b36e04940042bd32234b1cdcb9d92`である。inventoryに記録された別ビルドのハッシュは`62755985a87e7050335a3566c84de961560dd31ca21eef7f8e87d4d548d0224b`。runnerは既定成果物が記録ハッシュと異なる場合、固定された開始版ソースを`--locked --offline`で別targetへ再ビルドし、取得した実行ファイルとinventoryのハッシュをbaseline identityに保存する。実行ファイルのハッシュ差を生成Cの互換性差とは扱っていない。

元のrunnerは深いworktree内のbaseline保存中に`WinError 206`で停止した。失敗ログは`W/target/test-logs/loop-control-task8/compat.{log,exit}`、実行IDは`compat-6a19bc55a08640eb9b61fb8f7abcac7b`。失敗先は`tests/e2e/cases/82_array_assignment_outer_index_trap_precedes_inner_spin.cyt/freestanding`配下のログパスだった。

修正は埋込Pythonの`log_directory`でWindowsのファイル操作パスを拡張長形式へ変換する。ローカル絶対パス、UNC、既に拡張済みのパスを区別し、Windows以外は元のPathを返す。適用箇所は入力の配置、baseline、比較結果、負例対照のファイル読書きである。コンパイラへの相対ソース引数とcwdは従来の通常パスを維持する。比較対象、期待値、キャッシュの公開手順、生成C・診断の比較処理は変更していない。

`A/observations.py`と`A/observations.json`は、開始版の新baseline、修正前の通常パスで成功していた`R`側baseline、fresh/cached双方の現行出力を全400組で直接比較する。各組の`exit.txt`、`generated.c`、`stdout.log`、`stderr.log`が一致した。保存パスは最長265文字に達している。負例対照では生成Cの1バイト改変、入力欠落、入力ハッシュ不一致をすべて検出した。修正スクリプトのSHA-256は`93e3f0e90cb25b87ab1fb03b6a7ed3d61a509a0f1a36a9af1f21548b00bc3ee8`で、引継ぎ差分と一致する。

## 全26基準の対応

`T`は[tests/loop_control.rs](../../../../tests/loop_control.rs)、`D`は[docs.py](../../../../tests/loop_control/docs.py)と実行ログ、`S`は標準検証、`C`は400組の互換性比較を表す。表の関数名は既存テスト名をそのまま示す。テストの期待終了値はCytlusプログラムの計算と独立したC補助コードで定められ、生成Cから作られていない。

| 基準 | 確認する振る舞い | 具体的な証拠 |
|---|---|---|
| 1.1 | while・C形式for・範囲・配列から脱出する | Tの`e2e_while_break_and_continue`、`e2e_c_style_for_break_and_continue`、`e2e_exclusive_range_foreach`、`e2e_inclusive_range_foreach_break`、`e2e_array_foreach_break_and_continue` |
| 1.2 | 最内ループだけを終了する | Tの`e2e_nested_loops_inner_only`、期待終了12 |
| 1.3 | match文armから内包ループを脱出する | Tの`e2e_match_statement_arm_break_and_continue`、期待終了20 |
| 1.4 | 補助ブロック・ループに制御を奪われない | Tの範囲・配列・matchの実行。`src/codegen.rs`と`src/codegen/range_foreach.rs`の固有ラベルへのgotoを照合 |
| 1.5 | breakを含む恒真ループで戻り値を保証しない | Tの`reject_missing_return_in_function_with_while_true_break`、関数名に戻り値欠落診断 |
| 2.1 | whileのcontinue後に条件を再評価する | Tの`e2e_while_break_and_continue`、期待終了13 |
| 2.2 | C形式forのcontinue後に更新式を実行する | Tの`e2e_c_style_for_break_and_continue`、期待終了12 |
| 2.3 | 範囲のcontinue後に加算・境界検査を行う | Tの`e2e_exclusive_range_foreach`、`e2e_inclusive_range_foreach_at_type_max`。u8最大値でのcontinueも停止し、期待終了4 |
| 2.4 | 配列のcontinue後に添字を更新する | Tの`e2e_array_foreach_break_and_continue`、期待終了40 |
| 2.5 | continueは最内ループだけを進める | Tの`e2e_nested_loops_inner_only`、外側3反復の計算を検証 |
| 2.6 | match文armのcontinueが内包ループを進める | Tの`e2e_match_statement_arm_break_and_continue`、Skip後に加算・Stopを実行 |
| 3.1 | break前に脱出ブロックのdeferを内側からLIFO実行する | Tの`e2e_defers_innermost_first_on_break`は3→2→1、追加した`e2e_same_block_defers_are_lifo_on_break`は同一ブロックの登録1→2を2→1で実行し、期待終了21。`e2e_loop_ending_in_break_no_duplicate_defer`は1回 |
| 3.2 | continue前にdeferをLIFO実行する | Tの`e2e_defers_innermost_first_on_continue`は3→2→1、追加した`e2e_same_block_defers_are_lifo_on_continue`は同一ブロックの登録1→2を2→1で実行し、期待終了21 |
| 3.3 | defer完了後にfor更新・範囲加算を行う | Tの`e2e_defer_before_for_update_on_continue`は1→9、Dの受理例は更新式からdefer結果を参照。追加した`e2e_range_continue_runs_defer_before_endpoint_exit`は254u8〜255u8の両反復でcontinueし、型上限の終了判定前にもdeferが実行されて期待終了2。`src/codegen/range_foreach.rs`のcontinueラベルが本体巻き戻し後、overflow guard・加算の前であることも照合 |
| 3.4 | defer内のbreak・continueを拒否しCを出さない | Tの`reject_break_and_continue_directly_inside_defer`と`reject_break_and_continue_inside_loop_nested_in_defer`、Dの両拒否例 |
| 4.1 | break脱出時のmove状態をループ後へ反映する | Tの`reject_use_of_moved_value_after_break`、`reject_value_protected_by_defer_on_break_path`の二重消費拒否。Sの`move_in_one_branch_with_break_in_other_handled_soundly`も合流を検証 |
| 4.2 | continue後の次反復で移動後使用を拒否する | Tの`reject_use_of_moved_value_on_next_iteration_after_continue`、Sの`move_in_body_then_continue_then_use_next_iteration_rejected` |
| 4.3 | 脱出前のmoveとdefer保護を検査する | Tの`reject_value_protected_by_defer_on_break_path`、Dの`loop-control-defer-protection`。`src/semantic/moves/flow.rs`のbreak・continue両経路がインプレースunwindを呼ぶことも照合 |
| 5.1 | ループ外breakを診断しCを出さない | Tの`reject_break_outside_loop`、Dの`loop-control-break-outside-loop` |
| 5.2 | ループ外continueを診断しCを出さない | Tの`reject_continue_outside_loop`、Dの`loop-control-continue-outside-loop` |
| 5.3 | 値付き等の不正な構文を拒否する | Tの`reject_break_with_value_expression`は`break 42;`と`continue 1;`を診断1件で拒否。`src/parser.rs`の後続セミコロンの条件と既存式文への移行を照合。ラベルは既存lexerが引用符を拒否する設計 |
| 5.4 | 不正文脈の診断後も独立した文を解析する | Tの`reject_break_outside_loop_continues_analysis_for_later_errors`、Sの`analysis_continues_after_break_outside_loop`。型不一致の診断も得る |
| 6.1 | 既存入力の判定・診断・生成Cを維持する | Cの400/400一致、例外登録0。Tの`program_without_break_continue_has_no_loop_labels`と`reject_break_and_continue_as_c_keyword_identifiers`も成功 |
| 6.2 | breakがないループも戻り値を保証しない | Sの`src/semantic.rs::tests::a_loop_is_not_counted_as_a_returning_path`は`while true { return 1; }`を拒否。`src/semantic/returns.rs::statement_always_returns`の各ループのfalseを照合、Cで既存出力を維持 |
| 6.3 | 警告をエラーにしたC処理系で生成物が成功する | TのGCC・Clang実行は`-std=c99 -pedantic-errors -Wall -Wextra -Werror`。SのC11・unused-label設定、DのC11全警告エラー設定でも成功 |
| 6.4 | 利用法、評価順序、move、禁止文脈を検査済み例と記述する | `docs/LANGUAGE_SPEC.md`の反復制御節、`.kiro/steering/ownership-review.md`のOWN-DEFER・OWN-DEFER-MOVE、Dの受理1例×4実行と拒否6例×2プロファイル |

3.3の範囲テストが直接観測するのは、型上限で終了する反復を含めdeferが欠落しないことである。内部カウンタ加算との配置順序は実ソースも照合した。continue側のmove保護とラベル不正構文は、表記した既存テストと文書・実ソースの照合を組み合わせた証拠であり、専用の新規実行テストを追加していない。グラフ索引は`target`配下のworktreeを対象外とするため、引継ぎ情報に従い実ソースを参照した。

## 複雑度の変化

`cccc 1.8.0`で同じ指定11ファイルを開始版と対象版で計測した。JSON・tableの4実行はすべて終了0。対象11ファイルの実体ハッシュも`A/complexity.json`と一致した。

| 指標 | 開始版 | 対象版 |
|---|---:|---:|
| file_count | 11 | 11 |
| function_count | 1685 | 1714 |
| parse_error_count / parse_error_file_count | 0 / 0 | 0 / 0 |
| 認知的複雑度の合計 / 最大 | 2315 / 59 | 2405 / 61 |
| 循環的複雑度の合計 / 最大 | 3654 / 48 | 3738 / 48 |

| 対象関数 | 認知的複雑度 | 循環的複雑度 |
|---|---|---|
| `semantic.rs::analyze_statements` | 49→61 | 29→35 |
| `moves/flow.rs::check_statement` | 25→39 | 24→32 |
| `moves/flow.rs::check_guarded_match` | 12→18 | 7→9 |
| `moves/flow.rs::check_loop` | 18→0、本体closureは44 | 11→1、本体closureは18 |
| `codegen.rs::generate_statement` | 23→31 | 20→26 |
| `codegen/range_foreach.rs::generate_range_foreach` | 7→13 | 7→11 |
| `parser.rs::parse_statement` | 1→3 | 8→12 |
| `parser.rs::parse_defer_statement` | 1→3 | 5→9 |

`check_loop`はclosureが別集計なので、関数単独の0を改善と解釈しない。追加の制御状態・分岐・テストを含む増分であり、閾値は新設していない。

引継ぎrunnerの埋込Pythonも同版で計測した。修正前13関数から修正後14関数へ増え、解析エラーはともに0。認知的複雑度合計は65→68、循環的複雑度合計は69→73、追加した`log_directory`は3・4だった。全体の最大値は17・16のまま。`A/{original,repaired}-runner.{py,table,json}`に抽出ソースと結果がある。PowerShellの拡張子自体はccccの対応対象外であり、PowerShell部分を計測済みとは扱わない。

追加テストのある`tests/loop_control.rs`も同版で前後を計測した。file_countは双方1、function_countは30→33、解析エラーは双方0。認知的複雑度合計は9→9、循環的複雑度合計は34→37、最大値は8・4のまま。JSON・tableの4実行はすべて終了0。追加3関数はそれぞれ0・1である。`W/target/test-logs/loop-control-task8/boundary-{before,after}.{json,table}`と`boundary-complexity.json`に結果を保存した。追加後のテストファイルのSHA-256は`1c59de57598067c60ce5a6594b5e45c8b08672499a88baf29312bd0569daa163`である。

## 文書とコードの差、および証拠の限界

- 設計のTechnology StackはRust 2021・MSRV 1.83.0とするが、`Cargo.toml`の実装はedition 2024である。今回の検証は既存コードの設定で行った。1.83.0でのビルドは確認していない。
- 設計のTesting Strategy 3にある既存E2E139件・警告追加時49件失敗という数は設計時の説明である。標準検証の実測は通常E2E各124件で、全警告を共通追加する実験は今回行っていない。
- 設計は統合テストをC11と説明するが、`tests/loop_control.rs`はC99を指定する。C11は標準E2Eと文書例の別検証で成功している。C11の全26基準を独立した実行行列にしたわけではない。
- 設計中のbreakラベル配置には外側ブロックの内側を示す断片があり、System Flows直後の注記は外側へ直すよう指定している。実装はその注記と意図する生成Cに従う。
- `docs.py`は期待診断文が出力内に含まれることに加え、診断1件、位置、終了1、C出力なしを検査する。CLI診断全体のバイト一致を検査するのは互換性runnerであり、文書例検証の判定方法とは区別する。
- 互換性の「100%」は固定inventoryの400組に対する結果である。任意のCytlus入力に対する同値性証明ではない。正式な人手レビューと修正後設計の独立再レビューも保留している。
- Cargo実行ログにはユーザーパスをcanonicalizeできない環境警告がある。fmt・Clippy・公開入口テストの終了は0で、ClippyのRust警告エラー化にも成功している。
- 生ログと監査スクリプトはローカルの`target`配下にあり、Git成果物には含めていない。この記録だけを別環境へコピーしても生ログは移動しない。

承認固定文書の差異はここに記録し、`requirements.md`、`design.md`、`tasks.md`、`spec.json`は編集していない。次の工程は、この記録と引継ぎrunner修正の独立レビューである。

## 再確認の手順

Windows、PowerShell 7、Cargo、Python、GCC、Clang、ccccを使う。実測した文書例の環境はPython 3.14.9、GCC 16.2.0、Clang 23.1.3。完全なPATH・実行ファイル・cwdは文書例ログの`environment.json`、処理系バージョンは`{gcc,clang}-version.stdout`にある。旧標準検証の全ツールバージョンを別途保存した記録はなく、現在の文書例の環境と同一だったとは断定しない。

以下は`W`での再実行手順である。標準検証は他の担当と同時に実行せず、各群をrunnerの順序で直列実行する。

```powershell
$env:PATH = 'C:/msys64/ucrt64/bin;C:/msys64/clang64/bin;' + $env:PATH
git rev-parse HEAD
git diff -- tests/loop_control/compat.ps1
pwsh -NoProfile -File tests/run_compact.ps1
pwsh -NoProfile -File tests/loop_control/compat.ps1 -NegativeControls
pwsh -NoProfile -File tests/loop_control/compat.ps1
cargo test --locked --offline --test loop_control
python tests/loop_control/docs.py
cargo fmt --check
cargo clippy --all-targets -- -D warnings
$measuredFiles = @(
    'src/ast.rs', 'src/parser.rs', 'src/semantic.rs',
    'src/semantic/range_foreach.rs', 'src/semantic/moves/flow.rs',
    'src/semantic/returns.rs', 'src/semantic/references.rs',
    'src/semantic/evaluation.rs', 'src/cnames.rs',
    'src/codegen.rs', 'src/codegen/range_foreach.rs'
)
cccc --no-cache --table @measuredFiles
cccc --no-cache @measuredFiles
```

上記は将来の再確認手順であり、本記録作成時に標準検証を再実行したという意味ではない。今回の再利用可否は、保存ログ、ハッシュ、対象差分の照合によって判断した。追加テストは既存動作の検証範囲を補うもので、コンパイラの振る舞いは変更していないため、実装前REDは対象外とした。
