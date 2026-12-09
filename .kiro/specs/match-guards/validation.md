# match ガードの統合検証

開始版は `8de05047bf356c8db637646ec1d856abb51d86a5`。今回検証したコード・テスト・利用者文書の差分は `target/test-logs/match-guards/task-6/task.diff`、SHA-256 `10e7821625c99b1a2699cc0225e7fc4871c861c97d69295337e888610d27bb57`。新規の互換比較スクリプトのSHA-256は同ディレクトリの `new-compat.sha256` に保存した。要件、設計、タスクの仮承認ハッシュを対象ファイルと照合した。正式承認は保留。

## Windows x64 の最終検証

`pwsh -NoProfile -File tests/run_compact.ps1` は14群すべて成功し、終了コード0。全ログは `target/test-logs/20261125T164437249Z-69808f8d58df4fe286cfde211d4a65ee/`、要約は `target/test-logs/match-guards/task-6/standard.log` に保存した。

| 検証群 | 成功件数 | 終了コード |
|---|---:|---:|
| rust | 1,851 | 0 |
| snapshot | 124 | 0 |
| arith | 9,564 | 0 |
| gcc-e2e | 124 | 0 |
| clang-e2e | 124 | 0 |
| gcc-e2e-o2 | 124 | 0 |
| clang-e2e-o2 | 124 | 0 |
| gcc-e2e-c23 | 1 | 0 |
| clang-e2e-c23 | 1 | 0 |
| contract | 1 | 0 |
| order-contract | 142 | 0 |
| order | 4 | 0 |
| float | 18 | 0 |
| float-release | 55 | 0 |

失敗・スキップ・無視は0件。続けて以下を直列に実行した。各コマンドの記録と終了コードは `target/test-logs/match-guards/task-6/` に保存した。

| コマンド | 結果 | 終了コード |
|---|---|---:|
| `pwsh -NoProfile -File tests/match_patterns/compat.ps1` | 608観測。開始版で受理した550件は生成Cがバイト一致し、拒否58件に未登録の差はない | 0 |
| `python -B tests/match_guards/compat.py target/debug/cytlusc.exe` | 一般パターンの開始版と48観測一致。意図的にCを変えたときは差を検出 | 0 |
| `pwsh -NoProfile -File tests/match_patterns/run_matrix.ps1` | GCC・Clang × C99・C11・C17・C23 × O0・O2 × hosted・freestanding の32構成、768観測成功 | 0 |
| `python tests/tagged_unions/docs.py` | 受理8例・拒否14例。拒否例の診断とC非出力を確認 | 0 |
| `cargo fmt --check` | 整形差分なし | 0 |
| `cargo clippy --locked --offline --all-targets -- -D warnings` | 終了成功 | 0 |

今回の検証範囲はWindows x64のローカル環境。freestandingの生成Cはこの環境のGCC・Clangと検証用ハーネスで実行した。Linux標準検証、CI、freestanding実機は未実行。

## 先行検証と統合の確認

- 構文ではパターンの後ろのガードを式・文の両方で保持する。型検査でガードを `bool` とし、使用した束縛を宣言位置で特定する。誤りのあるパターンでも独立したガードの型違反を報告する。汎用関数の宣言時に拒否したガードから、具体化時に派生診断を出さない。
- 網羅性の行列に入るのはガードなしの arm。所有検査は、同じ対象からガードを通った経路とパターンが合わなかった経路を区別する。観察先の保護はガードの間に適用し、本体での変更は既存の規則で検査する。
- 対象の捕捉、パターン判定、ガードで使うcopy束縛の取得、ガードの評価、残りの取得、本体の順に評価計画をCへ変換する。式・文・Unit式の分岐に同じ条件式を使う。ガードの型引数と呼び出しは既存の式の走査へ接続した。特定の値への最適化でガードを網羅性の根拠に加えることはない。
- `cargo test --locked --offline --test match_patterns_contract` は21件成功、終了コード0。C99のGCC・Clangと両プロファイルでmove束縛を持つ arm の選択とガード停止を実行した。停止時の標準出力は `G` だけで、終了値は43。ログは `target/test-logs/match-guards/task-5/public-contract.log`。
- `target/test-logs/match-guards/task-6/guard-headers-and-subject.cyt` は、`while` と for-each のガード、型引数のコンマ、対象を一度評価した後でガードを2回試す順序を検証する。GCC・Clangと両プロファイルのC99実行4件は期待した終了値42、標準出力・エラーは空だった。
- 同じ20ファイルを `cccc` 1.8.0、`--no-cache --table` で計測した。解析エラーは前後とも0。認知的複雑度の合計は2,459→2,521、循環的複雑度は4,092→4,170。最大値は53と48で同じ。ガード付きの所有検査 `check_guarded_match` は認知12・循環7、既存の `emit_match_branches` は10・8で同じ。比較スクリプトの新規PythonファイルはTask 1で単独計測し、解析エラー0。
- 追加差分を検索し、未処理を示すマーカーと秘密情報の候補は0件。ガードの仮診断はコンパイラのソースから削除済み。ブロック中のタスクはない。

## 要件と検証の対応

| 基準 | 主な証拠 |
|---|---|
| 1.1 | `match_parses_guards_in_expression_and_statement_arms`、`guarded_statement_and_unit_defer_use_the_same_selection_rules` |
| 1.2 | `match_lookahead_preserves_single_guard_and_range_diagnostics`、`match_guard_rejects_non_boolean_conditions` |
| 1.3 | `match_calls_in_if_and_for_each_headers`、`match_parses_guards_in_expression_and_statement_arms`、`guard-headers-and-subject.cyt` の `while`・for-eachと明示型引数 |
| 1.4 | `syntax_rejections_emit_one_diagnostic_and_keep_the_next_declaration`、`invalid_pattern_recovers_to_check_its_guard` |
| 2.1 | `guard-headers-and-subject.cyt` のトレース123、`guarded_statement_and_unit_defer_use_the_same_selection_rules` の非一致arm未実行 |
| 2.2 | `guarded_match_keeps_the_first_alternative_and_falls_through`、文書例 `pattern_guard` |
| 2.3 | `guarded_statement_and_unit_defer_use_the_same_selection_rules`、`guarded_match_transfers_move_payload_only_after_selection_in_both_profiles` |
| 2.4 | `guarded_match_keeps_the_first_alternative_and_falls_through`、`guard-headers-and-subject.cyt` |
| 2.5 | `guarded_match_keeps_the_first_alternative_and_falls_through` の副作用、`stopping_in_a_guard_skips_its_body_and_later_arms_in_both_profiles` |
| 3.1 | `match_guard_captures_only_used_pattern_bindings`、`guarded_match_keeps_the_first_alternative_and_falls_through` |
| 3.2 | `match_guard_rejects_borrowing_move_bindings`、`match_guard_rejects_generic_bindings_without_a_copy_guarantee` |
| 3.3 | `guarded_match_transfers_move_payload_only_after_selection_in_both_profiles`、既存の `owned_match_consumes_the_subject_even_when_the_payload_is_ignored` |
| 3.4 | `guarded_match_protects_only_the_observed_place`、`guarded_match_walks_defer_captures_and_separates_reference_phases` |
| 3.5 | `guarded_match_flow_keeps_match_and_miss_separate`、`guarded_match_walks_defer_captures_and_separates_reference_phases` |
| 4.1 | `guarded_arms_do_not_cover_later_arms`、文書例 `pattern_guard_not_exhaustive` |
| 4.2 | `guarded_arms_do_not_cover_later_arms`、`guarded_alternatives_still_exclude_later_candidates_of_the_same_arm`、`pattern_regions_keep_nested_values_and_subtract_excluded_values` |
| 4.3 | `pattern_guard_not_exhaustive` の定数対象と定数ガード、`invalid_pattern_recovers_to_check_its_guard`、`guarded_match_flow_keeps_match_and_miss_separate` |
| 5.1 | `tests/match_guards/compat.py`、`tests/match_patterns/compat.ps1`、標準検証のsnapshot群 |
| 5.2 | `guarded_match_transfers_move_payload_only_after_selection_in_both_profiles`、`stopping_in_a_guard_skips_its_body_and_later_arms_in_both_profiles`、C99の4構成での公開CLI実行 |
| 5.3 | `tests/tagged_unions/docs.py` の `pattern_guard`、`pattern_guard_not_exhaustive`、`pattern_guard_move_binding` |

## 設計書と実装の配置差

- 公開入口の回帰テストは、設計書に挙げた新規 `tests/match_guards_contract.rs` ではなく、既存のCコンパイル・実行ヘルパーがある `tests/match_patterns_contract.rs` に追加した。
- 汎用宣言と実体化で同じガード違反を二重報告しないため、設計のファイル一覧にない `src/semantic/generic_types/instances.rs` と `src/semantic/generic_types/functions/worklist.rs` に既存の抑制経路を拡張した。互換比較に `tests/match_guards/compat.py` を追加した。
- 承認済みの一般パターン仕様にあるガードの拒否規則は、この機能の要件が明示した範囲で置き換わる。従来の利用者文書の未対応例は、ガードを使う受理例と、網羅性・所有で拒否する例に更新した。
