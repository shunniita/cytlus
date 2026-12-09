# 全40受入基準と実装・検証の対応

要件本文の番号をそのまま使う。識別子は`tests/c_export_functions.rs`の実際のtest名、`export_*`は通常E2EのCyan/C pairを表す。詳細command・完全log・終了値・対象hashは各task検証記録と`target/c-export-validation/audit.json`から辿る。

標準検証は初回13段の成功証拠と、上流reader修正後のfloat-release 47件の成功証拠を結合したもの。初回canonical commandのexit 1は保持する。標準14検査・評価順序16構成・export 16構成と非復帰の原本/対照を照合済みであり、feature判定は独立統合レビューとcontrollerの最終ゲートで行う。

| AC | task | 対応するtest・証拠 |
|---|---|---|
| 1.1 | 1.1 | export_attribute_parses_a_normal_function_body |
| 1.2 | 1.1 | explicit_and_omitted_unit_exports_keep_normal_bodies |
| 1.3 | 1.1 | malformed_attributes_report_the_offending_token_and_recover; missing_attribute_parts_and_targets_use_exact_spans |
| 1.4 | 1.1 | duplicate_attributes_are_rejected_at_each_extra_hash |
| 1.5 | 1.1 | invalid_attribute_targets_report_attribute_start_and_recover |
| 1.6 | 1.1 | unsupported_attribute_names_are_reported_in_nested_positions |
| 1.7 | 1.1 | damaged_attributes_and_bodies_preserve_later_attributed_declarations; an_attributed_function_header_error_is_reported_once |
| 1.8 | 1.1,2.2 | export_is_contextual_and_hash_is_a_positioned_token; export_calls.cyan |
| 1.9 | 1.2 | exported_main_is_rejected_at_the_name |
| 2.1 | 1.2,2.1,2.2 | exported_signatures_accept_every_scalar_and_unit_return; exported_c_signatures_keep_scalar_abi_prototypes_and_definitions_without_a_main; export_abi |
| 2.2 | 1.2,2.1,2.2 | explicit_and_omitted_unit_exports_keep_normal_bodies; export_abi |
| 2.3 | 1.2 | exported_signatures_reject_non_abi_types_at_the_annotation |
| 2.4 | 1.2 | exported_parameters_keep_mutable_variadic_and_duplicate_rejections |
| 2.5 | 2.1,2.2 | exported_c_signatures_keep_scalar_abi_prototypes_and_definitions_without_a_main; export_abi 全16構成 |
| 2.6 | 2.1,2.2 | exported_c_signatures_keep_scalar_abi_prototypes_and_definitions_without_a_main; export_abi 全16構成 |
| 3.1 | 1.2,1.3,2.2 | fixed_names_exports_reserve_helper_remap_and_temp_symbols; export_names 全16構成 |
| 3.2 | 1.2 | exported_names_reject_reserved_non_ascii_and_overlong_symbols |
| 3.3 | 1.2 | exports_keep_the_existing_global_declaration_namespace |
| 3.4 | 1.2 | exported_significant_name_collisions_are_order_independent |
| 3.5 | 1.2,2.2 | fixed_import_and_export_names_coexist_with_short_prefixes; export_names |
| 3.6 | 1.2,2.2 | fixed_import_and_export_names_coexist_with_short_prefixes; export_names |
| 3.7 | 1.3,2.2 | fixed_names_bound_export_only_and_mixed_programs; fixed_names_exports_reserve_helper_remap_and_temp_symbols; export_names |
| 4.1 | 2.1 | exported_bodies_and_calls_keep_normal_diagnostics_and_locations; exports_can_use_non_abi_ordinary_signatures_and_local_values |
| 4.2 | 2.1,2.2 | exports_share_normal_forward_recursive_and_extern_call_emission; exported_bodies_and_calls_keep_normal_diagnostics_and_locations; export_calls |
| 4.3 | 2.1,2.2 | exports_share_normal_forward_recursive_and_extern_call_emission; export_calls |
| 4.4 | 2.2,2.4 | export_calls 全16構成; 変更していない69ケースの評価順序行列 全16構成 |
| 4.5 | 2.2,2.4 | export_trap; export_exit; c_export/nonreturn 原本16件と有限対照16件; evaluation-order stop oracles |
| 4.6 | 1.3,2.1,2.4 | fixed_names_plain_programs_keep_legacy_internal_aliases; 変更前後でbyte一致するC; 既存112 golden不変; 標準全体回帰 |
| 4.7 | 2.1,2.2 | exported_c_signatures_keep_scalar_abi_prototypes_and_definitions_without_a_main; export_namesでCからordinary_visibleを呼ぶ |
| 5.1 | 2.1,2.2 | main/callerなしのRust生成test; export_abi C側main 全16構成 |
| 5.2 | 2.1 | exported_c_signatures_keep_scalar_abi_prototypes_and_definitions_without_a_main |
| 5.3 | 2.3 | LANGUAGE_SPECのC caller節、8整数/bool/Unit/ゼロ引数の完全例と掲載commandの実行 |
| 5.4 | 2.3 | LANGUAGE_SPECのC側の信頼境界、READMEの参照先 |
| 5.5 | 2.3 | LANGUAGE_SPECの公開範囲、README/steeringの状態 |
| 5.6 | 2.3 | LANGUAGE_SPECの未使用通常関数のextern link依存 |
| 6.1 | 2.2 | CLI原本の生成Cと別TUの手書きcaller、80/80 全16構成 |
| 6.2 | 2.1,2.2 | 通常/公開の同一性test; export_calls/trap/exit/nonreturn 全16構成 |
| 6.3 | 1.1,1.2,2.1 | 構文/signature/名前の負例で位置・回復・C不出力を検査 |
| 6.4 | 1.1,1.2,1.3,2.1,2.2,2.4 | 文脈上のexport、衝突/名前fixture、byte一致、標準回帰 |
| 6.5 | 2.2,2.3,2.4 | 全command/両stream/終了値/版/入力・生成C・binary hash、標準14検査とEO16構成、承認対象hashと独立レビュー |
