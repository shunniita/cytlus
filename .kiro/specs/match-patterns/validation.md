# 一般の match パターンの統合検証

検証対象は `spec/match-patterns` の `8de05047bf356c8db637646ec1d856abb51d86a5`。互換比較の開始版は `3b6eab4b0ff9afc204957746146897c06ea08579`。要件、設計、タスクの承認ハッシュは、改行とタスクの完了欄を `spec.json` に記された方法で正規化して照合した。

## Windows 標準検証

`pwsh -NoProfile -File tests/run_compact.ps1` は終了コード0。Windows x64、PowerShell 7.7.0、Rust 1.100.0、GCC 16.2.0、Clang 23.1.3 で実行した。全14群で失敗・スキップ・無視は0件。標準出力と標準エラーの全ログは `target/test-logs/20261125T142611040Z-b450a71ca2904289b9a89a2c248db04e/` にある。

| 検証群 | 成功件数 | 終了コード |
|---|---:|---:|
| rust | 1,834 | 0 |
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

## 互換性・C 実行・文書例

以下は Windows x64 で実行した。各コマンドの出力と終了コードは `target/test-logs/match-patterns/task-10-8de0504/` にあり、マトリクスと文書例のログから個別の実行記録を参照できる。

| コマンド | 結果 | 終了コード |
|---|---|---:|
| `pwsh -NoProfile -File tests/match_patterns/compat.ps1` | 304入力×2プロファイルの608件。開始版で受理した550件は生成Cがバイト一致。拒否58件の診断の差は、目録の2件と一致 | 0 |
| `pwsh -NoProfile -File tests/match_patterns/run_matrix.ps1` | 32構成×24ケース＝768件成功 | 0 |
| `pwsh -NoProfile -File tests/tagged_unions/run_matrix.ps1` | 32構成×44ケース＝1,408件成功 | 0 |
| `pwsh -NoProfile -File tests/standard_option_result/run_matrix.ps1` | 32構成×5ケース＝160件成功 | 0 |
| `pwsh -NoProfile -File tests/generic_types/run_matrix.ps1` | 32構成×26ケース＝832件成功 | 0 |
| `python tests/tagged_unions/docs.py` | 受理7例・拒否13例。既存58基準の検証参照も確認 | 0 |
| `python tests/generic_types/docs.py` | 受理5例・拒否12例、18文書ブロック | 0 |
| `cargo fmt --check` | 整形差分なし | 0 |
| `cargo clippy --all-targets -- -D warnings` | 警告なし | 0 |

32構成はいずれも GCC・Clang × C99・C11・C17・C23 × O0・O2 × hosted・freestanding。一般のパターンでは、生成Cをビルドして、終了値とトレースを照合した。Task 10 の対象はこの Windows ローカル実行。Linux 標準検証、CI、実機の freestanding ターゲットは今回の実行範囲外。

## 統合と設計の確認

- パーサーの `Pattern` を `check_arm_pattern` が位置の型に照らして解決する。`MatchTyping::finish` は解決済みの arm から網羅性・到達性の診断を集め、所有検査の後で診断を合流する。候補の束縛は代表の宣言を共有し、所有検査と評価計画はその束縛を参照する。C 出力は、評価計画による対象の捕捉を使い、tag の検査を通った payload だけを読み、最初に合った候補から束縛値を取る。
- 設計の公開入口テスト `tests/match_patterns.rs` は、実装では `tests/match_patterns_contract.rs`。網羅性の診断と反例の整形は `src/semantic/patterns/coverage/diagnostics.rs` に置かれている。互換比較の目録と抽出済み入力は、タスク文書に記録したとおり `tests/match_patterns/compat/` にあり、開始版での生成結果は `target/test-logs/match-patterns/compat-baseline/` に保存する。
- `tagged-unions` の58基準の対応表は、`coverage.json` に加え `acceptance-tests.md` でも旧パーサーテストへの参照2件を付け替えた。設計の編集範囲は `coverage.json` の `checks` に限られている。実際の差分は両方の表でテスト参照だけであり、基準ID、マトリクスのケース、文書例の対応と44ケースの oracle は維持されている。
- `cccc` 1.8.0、`--no-cache --table`。開始版と同じ5ファイルで、認知的複雑度の合計は951から884、循環的複雑度の合計は1,282から1,234。解析関数数は488から483。最終版の変更 Rust ファイル26件は2,217関数を解析し、いずれも解析エラーは0件。`CoverageChecker::check_alternatives` は認知的10・循環的7、`useful` は0・1、`useful_head` は4・6、`useful_constructor` は1・2。表とJSONを `target/test-logs/match-patterns/task-10-8de0504/` に保存した。
- 変更した `src/` と `tests/` の追加行を確認し、未処理の作業を示すマーカー、秘密情報の候補、一般パターンの暫定診断は0件。機能内に `_Blocked:_` と記録されたタスクはない。

## 要件と証拠の対応

下表の Rust テストは標準検証の `rust` 群で実行する。ファイル名 `match_patterns_contract.rs` は `tests/`、`patterns.rs`、`coverage.rs`、`flow.rs` は `src/` 以下を指す。実行マトリクスのケース ID は `tests/match_patterns/cases.csv`、文書例 ID は `tests/tagged_unions/examples.json` にある。

| 基準 | テスト、マトリクスのケース、文書例 |
|---|---|
| 1.1 | `owned_tuple_and_bool_subjects_are_accepted`、`generic_match_runs_for_distinct_payload_types`、`pattern_option_result` |
| 1.2 | `subject_diagnostics_distinguish_owned_and_observed_matches` |
| 1.3 | `a_pattern_suffix_does_not_infer_the_subject_type` |
| 1.4 | `observed_place_and_ref_param_match_avoid_moves_and_evaluate_place_once`、`observed_index_valid`、`observed_index_trap` |
| 1.5 | `subject_diagnostics_distinguish_owned_and_observed_matches`、`observed_match_rejects_mut_ref_temporaries_move_bindings_and_moved_roots` |
| 1.6 | `subject_runs_once_before_the_first_matching_arm_and_defer_runs_on_scope_exit`、`binding_both` |
| 2.1 | `match_pattern_preserves_nesting_precedence_and_delimiters`、`match_consumes_move_scrutinee_whole_across_bind_ignore_and_empty_arms` |
| 2.2 | `a_whole_enum_can_be_bound_in_a_match_arm`、`match_pattern_bindings_enforce_immutability_shadowing_and_scope_isolation` |
| 2.3 | `nested_variants_check_the_concrete_payload_type`、`module_qualified_patterns_compile_in_both_profiles`、`nested_code_true` |
| 2.4 | `owned_tuple_and_bool_subjects_are_accepted`、`binding_both` |
| 2.5 | `unsupported_match_patterns_report_once_at_the_offending_token_and_recover` |
| 2.6 | `integer_patterns_store_the_value_and_position_type`、`wide_both_limits` |
| 2.7 | `bool_requires_both_values`、`nested_code_true`、`nested_code_false` |
| 2.8 | `match_pattern_preserves_nesting_precedence_and_delimiters`、`nested_code_true`、`binding_both`、`binding_right` |
| 2.9 | `unsupported_match_patterns_report_once_at_the_offending_token_and_recover`、互換比較 |
| 2.10 | `incompatible_pattern_shapes_report_the_failing_position`、`generic_literal_is_rejected_at_the_declaration_even_if_instantiated` |
| 2.11 | `integer_pattern_errors_use_literal_diagnostics` |
| 2.12 | `unknown_nested_qualified_variant_reports_one_diagnostic_in_the_importing_module`、`empty_mixed_and_malformed_match_arms_are_rejected_and_recover`、`private_module` |
| 2.13 | `unsupported_match_patterns_report_once_at_the_offending_token_and_recover`、`match_lookahead_preserves_single_guard_and_range_diagnostics`、`pattern_guard` |
| 2.14 | `syntax_rejections_emit_one_diagnostic_and_keep_the_next_declaration`、`type_rejection_emits_one_diagnostic_and_type_checks_the_next_declaration`、`unknown_nested_qualified_variant_reports_one_diagnostic_in_the_importing_module` |
| 3.1 | `duplicates_are_reported_on_the_second_binding_in_a_path` |
| 3.2 | `alternatives_report_the_first_different_name_set`、`alternatives_report_the_first_different_determined_type`、`pattern_alternative_bindings` |
| 3.3 | `alternatives_take_the_leftmost_matching_binding`、`match_bindings_shadow_cleanly_and_defer_runs_before_arm_exit`、`binding_both` |
| 3.4 | `observed_binding_keeps_its_value_after_the_place_is_replaced` |
| 4.1 | `subject_runs_once_before_the_first_matching_arm_and_defer_runs_on_scope_exit`、`binding_neither`、`selected_arm_stop` |
| 4.2 | `observed_nested_or_guards_payload_tests_and_extraction`、`overlapping_or_extracts_from_first_match`、`inactive_inner_payload`、`inactive_outer_payload` |
| 4.3 | `binding_both`、`binding_left`、`binding_right`、`binding_neither` のトレース |
| 4.4 | `observed_index_trap`、`subject_division_trap`、停止を期待しないケースの freestanding ハンドラ出力検査 |
| 5.1 | `bool_requires_both_values`、`enum_requires_all_variants`、`tuple_requires_all_combinations`、`nested_option_result_requires_all_payloads`、`u8_enumeration_requires_256_distinct_values` |
| 5.2 | `u8_enumeration_requires_256_distinct_values`、`missing_variants_use_legacy_wording_only_with_exhaustive_present_payloads`、`pattern_missing_witness` |
| 5.3 | `alternatives_in_sibling_fields_stay_available`、`preceding_arm_can_cover_one_alternative`、`preceding_outer_alternative_can_cover_one_inner_alternative`、`pattern_unreachable_alternative` |
| 5.4 | `general_match_patterns_report_missing_values_and_unreachable_alternatives`、`unreachable_match_arm_still_reports_ownership_errors`、`match_checks_scrutinee_and_all_arms_without_missing_enum_cascades` |
| 6.1 | `match_consumes_move_scrutinee_whole_across_bind_ignore_and_empty_arms`、`owned_match_consumes_the_subject_even_when_the_payload_is_ignored` |
| 6.2 | `owned_match_transfers_the_nested_payload_to_a_new_owner`、`match_consumes_move_scrutinee_whole_across_bind_ignore_and_empty_arms` |
| 6.3 | `observation_can_inspect_move_positions_and_bind_copy_values`、`observed_sealed_move`、`observed_open_move` |
| 6.4 | `observation_rejects_move_bindings`、`observation_rejects_bindings_without_a_copy_guarantee_in_generic_declarations`、`generic_observed_binding_requires_copy_at_the_declaration` |
| 6.5 | `observed_sealed_move`、`observed_open_move` が `consume` で左右それぞれの候補から move 値を取り出す。`pattern_move_binding_ownership_isolation_and_arm_joins` が所有の移転と再使用の診断を検証する |
| 6.6 | `match_rejects_partial_move_from_field_defer_and_borrowed_scrutinee`、`defer_match_protects_all_arms_ignores_arm_locals_and_propagates_unwind_state`、`defer_true`、`defer_false` |
| 7.1 | `match_at_statement_start_uses_the_first_arm_body`、`match_expressions_in_if_while_and_c_style_for_conditions`、`empty_mixed_and_malformed_match_arms_are_rejected_and_recover`、`pattern_guard` |
| 7.2 | `match_calls_in_if_and_for_each_headers`、`match_expressions_in_if_while_and_c_style_for_conditions`、`match_lookahead_preserves_single_guard_and_range_diagnostics` |
| 7.3 | `tests/match_patterns/compat.ps1`、標準検証の `snapshot` 群、隣接3機能のマトリクス |
| 7.4 | `module_qualified_patterns_compile_in_both_profiles`、`tests/match_patterns/run_matrix.ps1` の32構成 |
| 8.1 | `docs/TAGGED_UNIONS.md` のパターン節、`pattern_option_result`、`pattern_tuple_integer`、`pattern_observe_move` |
| 8.2 | `docs/TAGGED_UNIONS.md` の未対応形の記述、`pattern_guard` |
| 8.3 | `tests/tagged_unions/docs.py` の全受理・拒否例、`tests/generic_types/docs.py` |
