# 汎用関数の受入基準と検証入口

単体テストと公開API・CLIの契約テストは `cargo test --locked` から実行する。ガイドの実行例は `python -B tests/generic_types/docs.py --generic-functions` で検証する。固定期待値の導出、実測結果、未実行の項目は[Task 9の検証記録](verification/task-9.md)を参照する。

| 要件 | 確認する振る舞い | 検証入口 |
|---|---|---|
| 1.1 | 型仮引数の順序と使用位置 | `src/parser.rs::function_type_parameters_keep_order_and_source_locations` |
| 1.2 | 型名の隠蔽と値名 | `src/semantic/generic_types/functions/tests.rs::opaque_parameters_have_distinct_identity_and_a_separate_value_namespace`、`src/semantic/generic_types/functions/worklist/tests.rs::concrete_match_patterns_keep_type_parameter_shadowing` |
| 1.3 | 不正な型仮引数 | `src/parser.rs::malformed_function_type_parameters_recover_at_the_next_declaration`、`src/semantic/generic_types/functions/tests.rs::declaration_names_and_opaque_constructors_are_checked` |
| 1.4 | 名前の衝突とmain | `src/semantic/generic_types/functions/tests.rs::declaration_names_and_opaque_constructors_are_checked` |
| 2.1 | 直接呼び出しと置換 | `src/parser.rs::explicit_calls_keep_qualified_callees_and_nested_type_argument_spans`、`src/semantic/generic_types/functions/tests.rs::calls_substitute_before_checking_literals_and_arguments` |
| 2.2 | 置換後の引数検査と左から右への評価 | `src/semantic/generic_types/functions/tests.rs::calls_substitute_before_checking_literals_and_arguments`、`tests/generic_functions/run_matrix.ps1::script` |
| 2.3 | 型引数の必須指定と既存構文 | `src/parser.rs::malformed_explicit_calls_report_the_offending_type_argument`、`src/parser.rs::generic_function_syntax_preserves_comparisons_and_constructors`、`src/semantic/generic_types/functions/tests.rs::calls_substitute_before_checking_literals_and_arguments` |
| 2.4 | 具体化キーの共有と区別 | `src/semantic/generic_types/functions/worklist/tests.rs::keys_share_across_roots_and_include_declaration_order_and_phantom_arguments` |
| 2.5 | 関数値・参照・Unitの拒否 | `src/semantic/generic_types/functions/tests.rs::calls_substitute_before_checking_literals_and_arguments` |
| 3.1 | 未使用の本体検査 | `src/semantic/generic_types/functions/tests.rs::closed_types_and_substituted_signatures_are_checked_in_unused_bodies`、`tests/generic_function_diagnostics.rs::single_source_diagnostics_preserve_independent_declaration_and_instance_errors` |
| 3.2 | 型仮引数の一致と受け渡し | `src/semantic/generic_types/functions/tests.rs::opaque_parameters_have_distinct_identity_and_a_separate_value_namespace`、`src/semantic/generic_types/functions/tests.rs::calls_substitute_before_checking_literals_and_arguments`、`tests/generic_types/docs.py::check_examples` |
| 3.3 | 不透明な値の演算を拒否 | `src/semantic/generic_types/functions/tests.rs::opaque_values_cannot_supply_concrete_categories`、`src/semantic/generic_types/functions/worklist/tests.rs::opaque_match_scrutinee_is_diagnosed_at_declaration_only` |
| 3.4 | 具体化後の型制約 | `src/semantic/generic_types/functions/worklist/tests.rs::type_use_failures_preserve_other_instances_and_symbolic_types_do_not_leak`、`tests/generic_functions/check_rejections.py::check_rejections` |
| 3.5 | 依存しない型を宣言時に検査 | `src/semantic/generic_types/functions/tests.rs::closed_types_and_substituted_signatures_are_checked_in_unused_bodies` |
| 3.6 | 閉じた呼び出しの署名検査 | `src/semantic/generic_types/functions/tests.rs::closed_types_and_substituted_signatures_are_checked_in_unused_bodies`、`tests/generic_function_diagnostics.rs::fixed_signature_error_is_reported_once_and_other_instances_are_checked` |
| 4.1 | 呼び出し側のcopyとmove | `tests/generic_functions/run_matrix.ps1::script`、`src/semantic/generic_types/functions/worklist/tests.rs::named_types_from_instance_bodies_are_shared_but_plans_are_per_function` |
| 4.2 | 本体のcopy保証と消費 | `src/semantic/generic_types/functions/tests.rs::ownership_distinguishes_stored_types_from_phantom_arguments` |
| 4.3 | 名前付き型の構築・match | `src/semantic/generic_types/functions/tests.rs::imported_types_and_standard_enum_schema`、`tests/generic_functions/run_matrix.ps1::script` |
| 4.4 | Optionの所有match | `src/semantic/generic_types/functions/tests.rs::enum_patterns_check_payload_ownership_and_opaque_shadowing`、`tests/generic_functions/run_matrix.ps1::script`、`tests/generic_types/docs.py::check_examples` |
| 4.5 | 観察matchの値束縛 | `src/semantic/generic_types/functions/tests.rs::enum_patterns_check_payload_ownership_and_opaque_shadowing` |
| 4.6 | 配列の受け渡しと評価順 | `src/semantic/generic_types/functions/tests.rs::ownership_distinguishes_stored_types_from_phantom_arguments`、`src/semantic/generic_types/functions/tests.rs::references_and_defer_share_place_and_move_rules`、`tests/generic_functions/run_matrix.ps1::script` |
| 4.7 | フィールドの置換 | `src/semantic/generic_types/functions/tests.rs::ownership_distinguishes_stored_types_from_phantom_arguments`、`tests/generic_functions/run_matrix.ps1::script` |
| 5.1 | 参照の場所・権限・競合 | `src/semantic/generic_types/functions/tests.rs::references_and_defer_share_place_and_move_rules`、`tests/generic_functions/run_matrix.ps1::script` |
| 5.2 | 参照先からの取り出し・置換 | `src/semantic/generic_types/functions/tests.rs::references_and_defer_share_place_and_move_rules` |
| 5.3 | deferでの保護・逆順・return | `src/semantic/generic_types/functions/tests.rs::references_and_defer_share_place_and_move_rules`、`tests/generic_functions/run_matrix.ps1::script` |
| 6.1 | モジュールの公開・import・隠蔽 | `tests/generic_function_modules.rs::module_calls_respect_public_direct_import_and_shadowing_rules`、`tests/generic_functions/run_matrix.ps1::script` |
| 6.2 | 定義側の名前と呼び出し側の型 | `tests/generic_function_modules.rs::reachable_instances_share_definitions_and_keep_only_their_c_dependencies`、`tests/generic_function_diagnostics.rs::multi_file_diagnostics_match_exact_messages_and_primary_locations` |
| 6.3 | 公開署名の非公開型と型引数 | `tests/generic_function_modules.rs::public_signature_cannot_expose_a_private_phantom_type`、`src/semantic/generic_types/functions/tests.rs::modules_check_public_signatures_and_checked_operations` |
| 7.1 | 同一キーへの自己・相互再帰 | `src/semantic/generic_types/functions/worklist/tests.rs::same_key_self_and_mutual_recursion_use_reserved_function_ids`、`tests/generic_functions/run_matrix.ps1::script` |
| 7.2 | 異なるキーへの再入 | `src/semantic/generic_types/functions/worklist/tests.rs::joins_preserve_independent_facts_and_reject_a_cached_target_through_an_ordinary_function`、`src/semantic/generic_types/functions/worklist/tests.rs::first_parent_stops_unbounded_growth_and_reports_the_source_edge`、`tests/generic_functions/check_rejections.py::check_rejections` |
| 7.3 | 静的経路で要求される本体 | `tests/generic_function_modules.rs::instance_requested_only_by_unreachable_module_function_is_still_checked`、`src/semantic/generic_types/functions/tests.rs::closed_calls_do_not_expand_a_shadowed_declaration_or_check_a_callee_instance`、`tests/generic_functions/check_rejections.py::check_rejections` |
| 7.4 | 出力範囲と具体化の重複排除 | `tests/generic_function_modules.rs::reachable_instances_share_definitions_and_keep_only_their_c_dependencies`、`tests/generic_function_diagnostics.rs::both_public_entries_and_cli_accept_unused_generic_declarations`、`tests/generic_functions_codegen.rs::shared_instance_and_array_wrappers_have_one_definition` |
| 8.1 | C ABIの制約と通常関数の接続 | `src/semantic/generic_types/functions/tests.rs::declaration_names_and_opaque_constructors_are_checked`、`tests/generic_functions_codegen.rs::existing_abi_entry_points_can_call_generic_instances`、`tests/generic_functions/run_matrix.ps1::script` |
| 8.2 | 生成Cの具体署名と実行 | `tests/generic_functions_codegen.rs::shared_instance_and_array_wrappers_have_one_definition`、`tests/generic_functions/run_matrix.ps1::script` |
| 8.3 | 衝突回避と名前の安定性 | `tests/generic_functions_codegen.rs::instance_names_avoid_an_extern_and_local_name`、`tests/generic_function_modules.rs::reachable_instances_share_definitions_and_keep_only_their_c_dependencies` |
| 8.4 | 既存入力の生成C・診断と実行結果 | `tests/generic_functions/compare_baseline.ps1::script`、`tests/e2e/compare_baseline.ps1::script` |
| 9.1 | 宣言時の診断と主位置 | `src/semantic/generic_types/functions/tests.rs::declaration_names_and_opaque_constructors_are_checked`、`tests/generic_function_diagnostics.rs::single_source_diagnostics_preserve_independent_declaration_and_instance_errors`、`tests/generic_types/docs.py::check_examples` |
| 9.2 | 具体化と再入の診断 | `tests/generic_function_diagnostics.rs::multi_file_diagnostics_match_exact_messages_and_primary_locations`、`tests/generic_functions/check_rejections.py::check_rejections` |
| 9.3 | 重複排除と独立診断 | `tests/generic_function_diagnostics.rs::multi_file_diagnostics_match_exact_messages_and_primary_locations`、`tests/generic_function_diagnostics.rs::single_source_diagnostics_preserve_independent_declaration_and_instance_errors`、`tests/generic_functions/check_rejections.py::check_rejections` |
| 9.4 | 固定期待値・診断・回帰と既存標準検証 | `tests/generic_functions/run_matrix.ps1::script`、`tests/generic_functions/check_rejections.py::check_rejections`、`tests/generic_functions/compare_baseline.ps1::script`、`tests/e2e/compare_baseline.ps1::script`、`tests/generic_types/docs.py::check_examples`、`tests/generic_functions/test_matrix.ps1::script` |
| 9.5 | 全32構成と欠落・失敗の拒否 | `tests/generic_functions/run_matrix.ps1::script`、`tests/generic_functions/test_matrix.ps1::script` |
| 9.6 | 両モードの拒否と診断総数 | `tests/generic_functions/check_rejections.py::check_rejections`、`tests/generic_types/docs.py::check_rejection` |
