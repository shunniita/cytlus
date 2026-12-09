# 評価順序の固定oracle

`order.cyt` は既存の `eo_{value,aggregate,read,place,control}_order.cyt` から、
異なる生成経路と停止・制御フローを判別できる代表例を集約した固定fixtureである。
`order_oracles.csv` の69ケースを、計測版と未改変生成C版の双方で実行する。
期待traceと値はsourceの意味から固定し、実行結果から生成・更新しない。

2026-10-28にforの順序、初回false、return、更新trap、条件trap/非終了の6ケースを追加した。
既存55ケースの期待値と57個の入口mapは維持する。C11の4構成とC99/C17/C23の12構成で、
同じ入力・生成器・生成Cを使った全1,952観測と契約検査2,856件を確認した。
詳細は[forの検証記録](../../.kiro/specs/for-statements/verification/tasks.md)を参照する。

2026-10-29に文字列の8ケース（`string-*`）を追加した。比較の左右、関数結果・struct fieldを起点とする
`str`添字のroot→添字、`len`、範囲外の停止、rootの非終了、範囲外の停止が右operandの非終了より先で
あることを、既存の`cf_*`入口markerで観測する。入口mapは57個のまま。全16構成で2,208観測を確認した。
詳細は[文字列の検証記録](../../.kiro/specs/string-literals/verification/tasks.md)を参照する。

## 実行と証拠

```powershell
# 単一構成。
pwsh -NoProfile -File tests/evaluation_order/run_order.ps1 -Compiler gcc -Standard c11 -Opt O2
# 上記の正対照、harness境界検査、生成Cの負対照を同じ構成で実行。
pwsh -NoProfile -File tests/evaluation_order/test_order.ps1 -Compiler gcc -Standard c11 -Opt O2
# 外部compilerを使わないharness境界検査のみ。
pwsh -NoProfile -File tests/evaluation_order/test_order.ps1 -UnitOnly
```

標準入口 `pwsh -NoProfile -File tests/run_compact.ps1` は既存群に続けて
matrix集約契約試験とC11 × gcc/clang × O0/O2の4構成を直列実行する。
評価順序群だけを実行するときと、CI/feature全構成の入口は次のとおり。

```powershell
pwsh -NoProfile -File tests/evaluation_order/test_matrix.ps1
pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c11
# CIとfeature検証は必ず4規格を明示する。-Fileでもカンマ区切りを渡せる。
pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23
```

既存Ubuntu jobも同じ `run_matrix.ps1 -Standards c99,c11,c17,c23` を使う。
新しいrunner環境、追加install、Windows laneは導入しない。
出力はlaneごとの成否と集計。途中の失敗でも残laneを実行し、全体を非zeroにする。
空matrix、laneの欠落・重複、不正/欠落summary、空/不完全case、unit-only結果、
起動失敗、途中timeout、欠落/不完全logは成功にしない。
GCCとClangでは追加値破壊検査の有無が異なるため、harnessのcheck数は同数と仮定せず、
正の整数であることと各 `contracts.json` の値との一致を検証する。

matrixは `target/test-logs/evaluation-order/matrix-<run-id>/` に各laneのstdout/stderr、
子runnerの完全証拠、dispatcher/harness/supportのsource snapshotとhash、
command/timeout/終了状態を持つ `matrix.json` を保存する。
`matrix.json` は各lane後に更新し、途中中断は `complete: false` のまま残る。
既存Actionsの `test-logs` artifactへ成功・失敗時とも含まれる。
compact自体のstdout/stderrは既存の `target/test-logs/<run-id>/` に残る。

全matrixはgcc/clang × C99/C11/C17/C23 × O0/O2の16構成を直列で実行する。
`test_order.ps1` のpositiveも選択した構成で `run_order.ps1` を実行するので、
その完全ログを同一構成の正対照として再利用できる。

runnerは空の保存先にsource・CSV・driver・runnerと、実行に使った`CapturedCommand.psm1`・`CargoArtifact.psm1`・`compiler_family.c.in`をコピーし、
SHA-256を保存する。cytlusc binary、元生成C、計測生成C、driver結合後のC、
両実行binaryにもhashを付ける。全commandの実行ファイル、引数、作業directory、
timeout、終了コード、開始成否、stdout/stderr全文と各log pathを保存する。
logファイルと捕捉文字列の一致も検査する。成功・失敗の両方に `record.json` を残す。
GCCとClangの区別には、生成Cをコンパイルする実行ファイルの定義済みマクロを使う。
実行時とmatrixの集計時に、観測したコンパイラが指定したものと一致することを確認する。

57個の固定entry mapは各関数定義への一致をちょうど1件に限定する。
計測は関数の開きbrace直後に `order_trace` を挿入するだけで、式・trap・loopを変更しない。
挿入を除去すると元Cにbyte-for-byteで戻ることを検査する（保存時のUTF-8表現）。
driverの `--list` とCSVのID列は順番を含めて一致しなければ失敗する。
fixture追加時はentry map・driver・CSV・CSVのLF正規化hashを一緒にレビューする。

`@` はdriver開始、`C` は正常帰還、その他の文字は固定mapの生成関数入口。
markerの意味はケースごとに解釈する。同じ文字を使う別familyは同一ケース内で混用しない。
`trap` は非zero終了かつ固定trace・空stdoutを要求し、起動失敗やexit=-1は停止扱いしない。
`timeout` は生成関数入口の最終markerを含む完全traceと対にする。
元Cのtimeoutは、それだけでは合格せず、対応する計測版の成功を必須とする。
元C側は生成本文を一切変更せず、driverの `@` と正常帰還時の `C` だけを観測する。
Windowsの改行だけをLFへ正規化し、出力のtrim・部分一致は行わない。

意図的な非終了の観測時間と、正常・trap終了を待つ上限は別にする。
`run_order.ps1` の `-NonterminationTimeoutMilliseconds` は `timeout` ケースだけに使う
（既定1500ms、従来名 `-TimeoutMilliseconds` もaliasとして受理）。
`test_order.ps1` はこの観測時間だけを500msへ短縮する。
正常・trapケースは `-ProcessTimeoutMilliseconds`（既定10000ms）を使い、
OSの異常終了処理などが観測時間を超えても、実際の終了を待つ有限の余裕を持たせる。
どちらも100〜60000msに制限し、trace版と元C版で同じ選択を行う。
`record.json` の `timeoutMilliseconds` は非終了観測時間、`processTimeoutMilliseconds` は
正常・trap用の上限を保存し、各commandにも実際に選択した上限を記録する。
上限を超えた正常・trapケースは、traceや終了コードが一致していても失敗する。
境界試験では上限の選択とtimeout分類を検査し、実runnerでも `order_boom` が
正しい入口traceを残して無限ループする変異を拒否する。

## 全15要件の対応

以下のEは `tests/evaluation_order.rs`、Gは `src/codegen/tests.rs`、
Nは `src/cnames.rs`、Dは `tests/type_diagnostics.rs` を指す。
実行trace、生成構造、診断、数値境界の証拠を区別し、いずれかで他を代替しない。

| 要件 | 固定ケース | 対応する既存構造・診断oracle |
|---|---|---|
| 1.1 | `comparisons`（全6比較）、`floats`（f32/f64の加減乗算）、`binary-trap`、`two-traps` | E `all_comparisons_capture_the_left_operand_in_its_original_type`、`float_arithmetic_keeps_the_existing_width_specific_helpers` |
| 1.2 | `arguments`（nested・多引数・scalar/struct/array混合・複数array・式文）、`slots`、`call-trap`、`call-spin` | E `only_multiple_sensitive_arguments_get_captures`（0/1/複数）、`scalar_struct_and_array_captures_compose_with_call_result_backing` |
| 1.3 | `aggregate-reverse`、`aggregate-nested`、`aggregate-arguments`、`aggregate-return`、`struct-trap`、`array-trap` | E `aggregate_fields_use_source_order_and_preserve_const_initialization`、`nested_ordered_arrays_build_once_then_copy_complete_wrapper_values` |
| 1.4 | `read-binding`、`read-mixed`、`read-call`、`read-literal`、`read-nested`、`read-trap`、`read-call-trap`、`aggregate-projection` | E `read_access_keeps_call_backing_and_nested_index_plans_distinct`、`read_access_keeps_literal_construction_before_multidimensional_projection`、`read_access_three_indices_keep_original_types_and_only_two_captures` |
| 1.5 | `arguments`、`aggregate-*`、`read-nested`、`place-nested`、`comparisons`、`finite` | E `captures_stay_inside_initializers_returns_conditions_and_short_circuit_rhs`、G `call_result_accesses_use_local_value_slots_in_every_expression_context`、`parentheses_lowered_comma_uses_the_destination_grammar` |
| 2.1 | `place-scalar`、`place-grid`、`place-mixed`、`place-struct`、`place-array-swap`、`place-nested`、`place-trap`、`place-outer-trap` | E `assignment_place_captures_scalar_and_struct_destinations_before_the_rhs`、`assignment_place_keeps_nested_read_call_aggregate_and_value_plans`、`read_access_inside_assignment_index_keeps_main_place_addressable` |
| 2.2 | `aggregate-copy`、`place-struct`、`place-struct-swap`、`place-array-swap`（完成値コピー・入替え・自己代入）、`place-rhs-trap` | E `aggregate_construction_finishes_before_self_copy_destination_changes`、G `array_assignment_builds_literals_before_the_final_write`、`array_assignment_orders_anchor_literal_assembly_and_write_as_three_stages` |
| 3.1 | 全traceの完全一致、`slots`、`recursive`、`finite` | N `evaluation_nested_captures_keep_outer_values_live_and_reuse_only_after_the_expression`、`evaluation_aggregate_and_operand_roles_share_a_span_but_not_a_live_slot`、`evaluation_index_and_operand_roles_do_not_alias_at_the_same_span` |
| 3.2 | `trap-first`、`right-trap`、`binary-trap`、`two-traps`、`call-trap`、`struct-trap`、`array-trap`、`read-trap`、`read-call-trap`、`place-*-trap`/`place-trap`、`loop-trap` | 両モードの非zero終了、固定prefix、外側call/正常帰還markerの不在。Gの既存数値guardと下記数値trap oracleを維持 |
| 3.3 | `spin-first`、`call-spin`、`dynamic-true`、`loop-spin` | runner `Assert-OrderStructure`、E `nonliteral_while_is_protected_from_c_loop_termination_assumptions`、`protected_loop_structural_oracle_rejects_the_preprotection_shape`。timeout単独不可 |
| 3.4 | `short-and`、`short-or`、`short-nested`、`short-traps`、`loop-short`、`loop-trap`、`loop-spin` | E `protected_loop_guard_contains_the_complete_short_circuit_capture`、N `evaluation_short_circuit_siblings_keep_distinct_slots_in_one_complete_expression` |
| 3.5 | `branch-if`、`branch-else-if`、`branch-else`、`dynamic-false`、`dynamic-true`、`toggle-false`、`toggle-true`、`finite`、`nested-loops`、`recursive` | E `control_flow_capture_slots_are_full_expression_local_and_activation_local`、`literal_while_conditions_keep_their_existing_constant_c_form`、N `evaluation_conditions_branches_returns_and_loop_bodies_are_separate_complete_expressions` |
| 4.1 | 全69ケースの計測版/元C版を全16構成で比較 | 構成ごとのcompiler version、source/C/oracle/binary hash、完全command/log/exit。標準C99以降の `-pedantic-errors` と `-Werror=parentheses` |
| 4.2 | `floats`、`aggregate-copy`、`place-struct`、`place-struct-swap`、`place-array-swap`、`short-*`、`recursive` | 下記の既存数値、const、copy、slot、括弧oracleをそのまま使用 |
| 4.3 | 成功fixtureの受理と生成。境界外アクセスを新しい成功oracleにはしない | E `assignment_place_const_and_call_result_rejections_stay_unchanged`、Dの下記受理/拒否/位置oracle。production差分・所有境界のレビューを併用 |

## 隣接契約の維持に使う既存試験

- const/値コピー: E `ordered_array_initializers_keep_const_and_legacy_literals_reuse_one_slot`、
  G `immutable_local_declarations_of_every_shape_carry_const`、
  `mutable_local_declarations_of_every_shape_carry_no_const`、
  `let_and_let_mut_generate_the_same_code_except_for_const`。
  `tests/array_value/run_generated_c.py` のconstへの書込みをC compilerが拒否する負対照と、
  E2E `78_array_value_copies`〜`86_array_signature_composition` の該当copyケース
- 整数/shift/bitwise: `tests/arithmetic_checks.rs` の
  `every_planned_binary_operator_lowers_to_the_comma_form_with_a_single_use_temp`、
  `shift_call_operands_are_lowered_left_to_right_exactly_once`。
  `tests/bitwise_checks.rs` の
  `each_binary_bitwise_operand_is_a_single_call_with_the_left_call_inside_the_comma`、
  `existing_checked_arithmetic_still_emits_its_helper_when_mixed_with_bitwise`。
  `tests/arith/run_arith.ps1` の136 helper/2391行の数値・境界・trap oracle
- float除算/丸め: G `float_helpers_preserve_each_used_operation_boundary`、
  `float_division_orders_operands_and_guards_both_widths`、
  `float_division_remains_in_short_circuit_loop_and_initializers`。
  `tests/float/numeric_oracles.csv`/`run_numeric.ps1`、
  `stop_oracles.csv`/`run_stop.ps1`、`test_numeric_oracles.ps1`/`test_stop.ps1`。
  rounding、contraction、subnormal、signed zero、NaN、zero-divisor停止の期待値を変更しない
- slot/名前: N `evaluation_value_and_place_pointer_types_remain_separate_across_expressions`、
  `evaluation_equal_types_can_share_slots_across_roles_in_different_complete_expressions`、
  `evaluation_many_statements_bound_additional_storage_by_peak_full_expression_need`、
  `evaluation_many_live_captures_keep_separate_portable_names`、
  `evaluation_legacy_backings_literals_anchors_and_arithmetic_keep_their_names`
- 診断/受理: D `an_array_return_read_through_a_local_is_accepted`、
  `an_array_literal_return_and_a_direct_call_read_are_accepted`、
  `an_if_used_as_a_statement_stays_accepted`、
  `an_if_written_where_a_value_is_needed_is_accepted`、
  `assignments_to_an_array_parameter_are_rejected_at_the_target`、
  `mutable_parameter_and_array_equality_stay_rejected_for_array_types`、
  `compound_shift_assignments_remain_syntax_errors`、
  `compound_bitwise_assignments_remain_syntax_errors`、
  `a_call_result_of_the_wrong_type_is_reported_at_the_call_in_every_position`。
  Eのconst/call-result代入拒否は部分文字列検査なので、厳密な文言/位置はDのoracleを併用

## 負の対照とharness保護

`order_mutations.ps1` はpositiveが保存した実生成Cのコピーだけを変更する。
変更対象関数/置換はちょうど1件を要求し、別artifactへ保存して同じC構成でcompile/runする。
元C・計測C・変異C・結合C・binary・helperのhashと全command/logを保存する。
production flagやcompiler実装の一時破壊は使わない。

| 変異 | 拒否根拠 |
|---|---|
| 内側の二つのoperand captureを逆順化 | `slots` の完全trace不一致 |
| 左operandを二度呼ぶ | `slots` の余分な入口marker |
| `&&` を非短絡の `&` へ変更 | `short-and` で未到達であるべきRHS marker |
| 同一完全式の内側slotを生存中の外側slotへ衝突 | `slots` のtraceは一致したまま値が12→13 |
| `while (1)`＋先頭guardを保護前の `while (flag)` へ戻す | finiteな `dynamic-false` の実行結果は一致するが、`Assert-OrderStructure` が拒否 |
| 再帰captureを `static` 共有へ変更 | automatic localである構造oracleが常に拒否。GCCではtrace一致のまま31→21も検出する。Clangでは再帰前に引数値を読み31のままの場合があるため、値だけに依存しない |

境界契約は空CSV、固定oracleの変更、重複ID、不正status、timeout入口欠落、
挿入の欠落/重複/stale plan、余分な空白/出力、値違い、起動/capture失敗、
欠落/不一致log、timeoutだけの結果、元Cと計測版の未pairを拒否する。
実runnerでも値違い・入口欠落・oracle違い・compiler起動失敗を試す。

## 適合範囲の読み方

このmatrixは評価順序の実測であり、すべてのC compilerやfloat release認定を意味しない。
Linuxで未確認のfloat正式認定と、`tests/parentheses/run_parentheses.ps1` の
`.exe`固定など既存環境制約は未確認のまま扱う。ここでは各構成の生成Cを
`-Werror=parentheses` でも検査するが、それを別suiteの成功へ読み替えない。
Windows laneは追加しない。task 7.1で未変更のproduction/Rust/既存snapshot試験は、
同一sourceに対応する先行taskの完全ログを再利用し、最終統合検証は別途実施する。
