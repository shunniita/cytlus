# 受入基準と検証入口

要件hash`da749b781eb2529531136eeef29412167cefec2782c096da1e1d74862881f8c7`の42基準を追跡する。すべての行に実在するpathと実行対象symbolを記載する。`::script`はPowerShellファイル全体の実行を表す。統合回帰の結果と独立審査の状態は[Task 9](verification/task-9.md)を参照する。

- `tests/generic_types_contract.rs::<test名>`: `cargo test --test generic_types_contract <test名>`。Task 6.2で32成功/0 ignoredを確認した。
- `src/...::<test名>`: `cargo test --lib <test名>`。各Task 2〜6の記録に対応する内部契約。
- `tests/generic_types/matrix.cyt::<関数名>`: `pwsh -NoProfile -File tests/generic_types/run_matrix.ps1`。`cases.csv`のID/関数を介し、`gt_run`から呼び出す。Task 7.2の32構成・832観測が成功した。
- 文書: `python -B tests/generic_types/docs.py`。5受理例をgcc/clangのC11/O2/hostedで実行し、13拒否例の正確なファイル・行・列・理由、moduleの補助ファイルを含む全19個のCytlusブロックを確認する。負対照は`python -B tests/generic_types/test_docs.py`と`python -B -O tests/generic_types/test_docs.py`。
- 互換: `python -B tests/generic_types/compatibility.py compare`。Task 9で最終compilerと同一の実体を用い、旧636観測の一致を確認した。
- 統合: `pwsh -NoProfile -File tests/run_compact.ps1`、関連matrix、fmt・clippy・cccc。Task 9で標準セットの12成功段階とfloatの別実行成功、関連回帰と静的検証を対応付けた。独立審査は別途記録する。

結果原本は[Task 6.2](verification/task-6.2.md)、[Task 7.1](verification/task-7.1.md)、[Task 7.2](verification/task-7.2.md)、[Task 8](verification/task-8.md)、[Task 9](verification/task-9.md)に結び付ける。過去の結果を今回の再実行結果として扱わない。

| 基準 | 固定する振る舞い | 実在する検証入口 | 状態と結果の記録 |
|---|---|---|---|
| 1.1 | struct/enum、複数仮引数、pub/move | `tests/generic_types_contract.rs::generic_declarations_and_nested_type_arguments_parse` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 1.2 | 仮引数のfield/payload/入れ子/配列内解決とscope | `src/semantic/generic_types.rs::parameters_shadow_types_and_bind_nested_fields_and_payloads` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 1.3 | 重複、empty、禁止名、末尾commaの拒否位置 | `tests/generic_types_contract.rs::malformed_type_lists_recover_to_independent_declarations`、`tests/generic_types_contract.rs::unused_templates_report_declaration_errors` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 1.4 | 同名型のshadowと自己template名衝突 | `src/semantic/generic_types.rs::parameters_shadow_types_and_bind_nested_fields_and_payloads`、`tests/generic_types_contract.rs::unused_templates_report_declaration_errors` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 1.5 | トップレベル衝突とarity overload拒否 | `tests/generic_types_contract.rs::unused_templates_report_declaration_errors` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 2.1 | 順序付き型引数と具体型・仮引数の解決、asの旧文法維持 | `tests/generic_types_contract.rs::generic_declarations_and_nested_type_arguments_parse`、`tests/generic_types_contract.rs::casts_keep_legacy_type_grammar_at_every_depth` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 2.2 | 同じ宣言/引数の同一性、別宣言/引数の区別 | `src/semantic/generic_types/instances.rs::singleton_prefixes_and_concrete_members_keep_separate_identities` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 2.3 | 引数順序とphantom同一性 | `src/semantic/generic_types/instances.rs::phantom_ordered_and_array_arguments_are_part_of_the_key` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 2.4 | 有限nesting、配列、空白なしの閉じ、右shift維持 | `tests/generic_types_contract.rs::nested_type_closers_keep_assignment_and_following_declarations`、`tests/generic_types_contract.rs::primitive_casts_keep_comparison_and_shift_operators`、`src/semantic/generic_types/instances.rs::finite_keys_converge_without_rejecting_same_key_recursion` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 2.5 | 引数省略/個数/非generic/未定義/末尾commaの拒否 | `tests/generic_types_contract.rs::all_static_type_uses_are_checked_including_unused_and_short_circuit_code`、`tests/generic_types_contract.rs::unused_templates_compile_and_nongeneric_arguments_still_fail`、`tests/generic_types_contract.rs::malformed_type_lists_recover_to_independent_declarations` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 2.6 | local/signature/field/payload/配列の位置制約 | `tests/generic_types_contract.rs::generic_values_compile_through_the_public_entry`、`tests/generic_types_contract.rs::arrays_and_reference_positions_keep_nested_arguments` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 3.1 | 明示struct/variant構築と従来構築 | `tests/generic_types_contract.rs::generic_values_compile_through_the_public_entry`、`tests/generic_types/matrix.cyt::pair_order` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 3.2 | 型位置の表記を構築へ転用せず比較/通常callを維持 | `tests/generic_types_contract.rs::generic_constructions_keep_conditions_and_unparameterized_patterns`、`tests/generic_types_contract.rs::malformed_constructions_and_explicit_pattern_arguments_recover` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 3.3 | 具体field/payloadとliteral文脈、左から一回評価 | `tests/generic_types/matrix.cyt::pair_order`、`tests/generic_types/matrix.cyt::payload_order`、`tests/generic_types/matrix.cyt::mixed_payload` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 3.4 | pattern宣言照合、payload型、網羅性/重複/arm規則 | `tests/generic_types_contract.rs::generic_pattern_bindings_use_the_subject_instance`、`tests/generic_types_contract.rs::generic_patterns_keep_declaration_and_arm_checks` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 3.5 | 別template、pattern型引数、payload不正操作の拒否 | `tests/generic_types_contract.rs::generic_patterns_keep_declaration_and_arm_checks`、`tests/generic_types_contract.rs::malformed_constructions_and_explicit_pattern_arguments_recover` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 3.6 | 異種具体化のprojection/match/入れ子/受渡し | `tests/generic_types/matrix.cyt::nested`、`tests/generic_types/matrix.cyt::outcome_ok`、`tests/generic_types/matrix.cyt::outcome_err` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 4.1 | 修飾型/構築とprivate template拒否 | `tests/generic_types_contract.rs::unused_public_templates_check_fixed_type_visibility_including_phantom_arguments`、`tests/generic_types/matrix.cyt::modules` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 4.2 | 固定名は宣言module、実引数は使用module | `src/semantic/generic_types/instances.rs::concrete_fixed_and_supplied_names_resolve_in_their_own_modules` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 4.3 | phantomを含めprivate型引数の公開漏出拒否 | `tests/generic_types_contract.rs::public_signatures_reject_private_arguments_including_phantom_arguments` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 4.4 | templateの公開field/payloadの固定名と仮引数 | `tests/generic_types_contract.rs::unused_public_templates_check_fixed_type_visibility_including_phantom_arguments` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 4.5 | 必要な具体型だけを保持しroot規則を維持 | `src/validated.rs::generic_reachability_uses_storage_and_kept_functions` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 5.1 | 明示moveと実fieldによる分類、copy/move同時使用 | `src/semantic/generic_types/instances/validation.rs::copy_move_and_phantom_instances_freeze_with_storage_based_classification`、`tests/generic_types/matrix.cyt::ownership`、`tests/generic_types/matrix.cyt::phantom_copy` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 5.2 | 値渡し/代入/所有match/returnと再使用拒否 | `tests/generic_types_contract.rs::generic_moves_and_defer_use_concrete_ownership`、`tests/generic_types/matrix.cyt::ownership` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 5.3 | 参照の場所/権限/重複/競合と観察match | `tests/generic_types_contract.rs::generic_references_preserve_places_permissions_and_observation`、`tests/generic_types/matrix.cyt::observed`、`tests/generic_types/matrix.cyt::mutable` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 5.4 | defer登録時保護、逆順消費、return競合 | `tests/generic_types_contract.rs::generic_moves_and_defer_use_concrete_ownership`、`tests/generic_types/matrix.cyt::deferred`、`tests/generic_types/matrix.cyt::deferred_match` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 5.5 | Unit/ref引数、置換後の禁止位置、move配列拒否 | `tests/generic_types_contract.rs::move_arrays_are_rejected_after_substitution_and_in_unused_closed_types`、`tests/generic_types_contract.rs::unused_templates_report_declaration_errors` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 5.6 | copy具体型の配列コピー/独立性/境界停止 | `tests/generic_types/matrix.cyt::array_copy`、`tests/generic_types/matrix.cyt::bounds_read`、`tests/generic_types/matrix.cyt::bounds_write` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 6.1 | 未使用templateの固定名/個数/重複/非依存の禁止 | `tests/generic_types_contract.rs::unused_templates_report_declaration_errors`、`tests/generic_types_contract.rs::all_static_type_uses_are_checked_including_unused_and_short_circuit_code` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 6.2 | 具体化ごとの依存制約と他instanceへの非伝播 | `src/semantic/generic_types/instances/validation.rs::an_invalid_instance_does_not_invalidate_another_at_the_same_template_span` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 6.3 | struct/enum/配列をまたぐ実値包含循環の拒否 | `tests/generic_types_contract.rs::concrete_value_containment_cycles_are_rejected_separately_from_growth` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 6.4 | growth停止と有限nesting/phantom/定数収束の受理 | `tests/generic_types_contract.rs::closed_template_uses_reject_unbounded_type_expansion`、`src/semantic/generic_types/instances.rs::finite_keys_converge_without_rejecting_same_key_recursion` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 6.5 | 使用位置/原因、派生診断抑止、後続検査継続 | `tests/generic_types_contract.rs::invalid_templates_keep_independent_errors_and_suppress_rejected_name_cascades`、`src/semantic/generic_types/instances.rs::failed_keys_are_not_reexpanded_and_independent_seeds_continue` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 7.1 | 具体型を既存標準Cへ変換し追加runtimeを要求しない | `tests/generic_types_contract.rs::generic_values_compile_through_the_public_entry`、`tests/generic_types/matrix.cyt::gt_run` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 7.2 | module/具体化/localのC名と再帰local独立性 | `src/validated.rs::generic_c_names_use_concrete_ids_and_preserve_singletons`、`tests/generic_types/matrix.cyt::recursive` | 契約確認済み、Task 7.2の32構成で実行成功 |
| 7.3 | repr(C)/extern/exportで直接・間接のgeneric拒否 | `tests/generic_types_contract.rs::c_boundaries_reject_direct_and_wrapped_generic_instances` | 契約確認済み。Task 2〜6の下記記録とTask 9の同一入力照合 |
| 7.4 | 非generic構文/型/診断/生成C/実行と未使用template | `tests/generic_types/compatibility.py::compare` | Task 9で最終compilerと同一実体の636観測一致 |
| 7.5 | 汎用関数/推論/既定値/trait等を拒否し識別子を維持 | `tests/generic_types/docs.py::check_examples` | Task 8の実文書入力で確認 |
| 8.1 | 利用例/拒否例と未提供のOption/Result/汎用関数 | `tests/generic_types/docs.py::check_examples` | Task 8の実文書入力で確認 |
| 8.2 | 32構成の固定oracle、開始失敗/timeout/欠落の拒否 | `tests/generic_types/test_matrix.ps1::script`、`tests/generic_types/matrix.cyt::gt_run` | Task 7.1の契約25件、Task 7.2の32構成×26ケース成功 |
| 8.3 | 標準/関連回帰、互換、fmt/clippy/ccccと版/完全ログ | `tests/run_compact.ps1::script`、`tests/generic_types/compatibility.py::compare` | Task 9に標準12段階+float別実行、関連回帰、fmt/clippy/ccccの結果と完全ログを対応付けた |
| 8.4 | 42基準の実在入口/結果と未確認/承認/公開保留 | `tests/generic_types/docs.py::check_coverage` | Task 9で42入口と最終文書入力を実在照合。feature独立審査の状態はTask 9記録 |

技術的な完了判定と審査状態は[Task 9](verification/task-9.md)と[spec.json](spec.json)を参照する。正式human承認・merge・releaseは保留。部分taskの成功を42基準全体の完了と扱わない。

## 作成済みの部分契約

`tests/generic_types_contract.rs`の次の入口をTask 2.1で実行した。対象版・RED/修復・完全ログは[Task 2.1記録](verification/task-2.1.md)へ対応付ける。

| 実在するテスト名 | 確認する部分 |
|---|---|
| `generic_declarations_and_nested_type_arguments_parse` | 仮引数順、pub/move、修飾型、配列/入れ子のASTとSpan |
| `nested_type_closers_keep_assignment_and_following_declarations` | 1〜3層の閉じと直後の代入、後続宣言 |
| `malformed_type_lists_recover_to_independent_declarations` | empty/末尾comma/禁止token/閉じ不足からの回復 |
| `nested_closers_do_not_duplicate_or_drop_lexical_diagnostics` | 閉じの後/内側の字句エラーを正確な位置へ一回記録 |
| `generic_tokens_keep_absolute_module_spans` | moduleの仮引数・入れ子型引数の絶対Span |
| `arrays_and_reference_positions_keep_nested_arguments` | 必須の型位置へ入れ子の型引数を保持 |
| `primitive_casts_keep_comparison_and_shift_operators` | 従来の整数cast後の比較とshift |
| `casts_keep_legacy_type_grammar_at_every_depth` | named/unknown/str/Unit/参照/配列の旧診断とSpan |
| `unused_templates_compile_and_nongeneric_arguments_still_fail` | 未使用templateの公開受理と、非genericへの余分な型引数のarity拒否 |

`src/parser/generic_types.rs::tests`は分割tokenのliteral/絶対Span/cur/peek、pending優先の先読みと前進を確認する。Task 2.1当時は`pending_generic_syntax_cannot_reach_c_generation`で暫定拒否を検査し、`generic_values_compile_through_the_public_entry`の明示実行はexit 101で、ignoredとして成功数へ含めなかった。Task 6.2で前者を上表の現在名へ置き換え、後者を有効化して公開成功を確認した。現在の公開契約は32成功/0 ignored。

Task 2.2では`explicit_generic_constructions_parse`、`malformed_constructions_and_explicit_pattern_arguments_recover`、`generic_constructions_keep_conditions_and_unparameterized_patterns`、`construction_lookahead_keeps_one_lexical_error_and_later_declarations`を追加した。moduleの構築Spanと暫定拒否も拡張し、専用13成功/1 ignored、全Rust 1,479成功/1 ignored、既存636観測一致を確認した。[対象版と完全ログ](verification/task-2.2.md)を参照する。

Task 3.1では`unused_templates_report_declaration_errors_before_the_pending_guard`、`invalid_templates_keep_independent_errors_and_suppress_rejected_name_cascades`、`unused_public_templates_check_fixed_type_visibility_including_phantom_arguments`を追加した。`semantic::generic_types::tests`の3件はsymbolic束縛・module・閉じたArrayの位置を直接検査する。最終全Rust 1,485成功/1 ignored、既存636観測一致。[対象版・検査境界・完全ログ](verification/task-3.1.md)を参照する。

Task 3.2は`closed_template_uses_reject_unbounded_type_expansion`とgrowth内部3テストを追加した。要求判定12例、SCCの独立512グラフ対照、1万頂点循環、CLI 8対照を検査し、最終全Rust 1,489成功/1 ignored、既存636観測一致。[対象版・要求境界・完全ログ](verification/task-3.2.md)を参照する。具体型を展開するbuilderと全使用への接続はTask 4.1で検証する。

Task 4.1は`all_static_type_uses_are_checked_including_unused_and_short_circuit_code`と`semantic::generic_types::instances::tests`の8件を追加した。具体key/field/payload、singleton prefix、phantom、有限7例、module、失敗cacheと遅い失敗の伝播、全本体context、閉じた配列の保持を確認した。最終全Rust 1,498成功/1 ignored、CLI 5対照、既存636観測一致。[対象版・次工程の境界・完全ログ](verification/task-4.1.md)を参照する。具体型の所有分類・位置制約・循環・凍結は4.2、公開受理は後続で検証する。

Task 4.2は`move_arrays_are_rejected_after_substitution_and_in_unused_closed_types`、`concrete_value_containment_cycles_are_rejected_separately_from_growth`とvalidation内部7テストを追加した。copy/move/phantom、instance別有効性、配列の置換と最内Span、循環と失敗の伝播、凍結と定義順を確認した。最終全Rust 1,507成功/1 ignored、CLI 6対照、既存636観測一致。[対象版・検査順序・完全ログ](verification/task-4.2.md)を参照する。global/公開型/ABIと本体・公開受理は後続。

Task 4.3は公開signatureのprivate型引数、C境界の直接/間接generic、repr(C)の独立したfield名診断を公開契約で固定した。globals内部8テストは具体IDと宣言IDのずれ、signature/参照表、extern統合、固定名と独立エラーを検査する。最終全Rust 1,518成功/1 ignored、CLI 8対照、既存636観測一致。[対象版・レビュー修復・完全ログ](verification/task-4.3.md)を参照する。本体・C生成・公開受理は後続。

Task 5.1は具体schemaを本体へ接続し、構築・projection・受渡し・literal・式/文match・型表示を検査した。未具体化の別templateも宣言IDで照合し、対象のpayloadだけを束縛する。構築kindの診断欠落を実REDから修復した。最終全Rust 1,525成功/1 ignored、公開契約28成功、globals内部10成功、CLI 9対照、既存636観測一致。[対象版・完全ログ・後続境界](verification/task-5.1.md)を参照する。所有flow・C生成・公開受理は後続。

Task 5.2は凍結済み具体型と本体の各表を既存の参照/所有flowへ接続した。追加3テストの11所有・5参照・8合法入力で消費、copy/move併用、phantom、観察、deferを確認した。最終全Rust 1,528成功/1 ignored、公開契約31成功、CLI 8対照、既存636観測一致。[対象版・完全ログ・後続境界](verification/task-5.2.md)を参照する。C生成・公開受理は後続。

Task 6.1はC名と保持する具体型を接続した。追加3テストはsource添字/具体IDのずれ、複数具体化とmodule、phantom、固定名と生成名衝突、実生成Cの定義順・不要型の除外を確認する。最終全Rust 1,531成功/1 ignored、既存636観測一致。[対象版・完全ログ・後続境界](verification/task-6.1.md)を参照する。C実行・公開受理はTask 6.2。

Task 6.2は公開compileから実生成Cへ接続し、以前の保留テストを有効にした。公開契約32成功、全Rust 1,534成功/0 ignored、旧636観測一致。公開CLI→gcc C11/O0/hostedの一構成で固定exit 0とtrace 8/2/20/10、配列独立性と再帰後localを確認した。収集漏れと未知patternの境界も実REDから修復した。[対象版・完全ログ・後続境界](verification/task-6.2.md)を参照する。全matrixと42基準の最終判定は未達。
