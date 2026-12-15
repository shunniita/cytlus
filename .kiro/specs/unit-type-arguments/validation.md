# Unit の値と型引数の統合検証

2026-12-16。開始版 `9ca568d`、検証対象 `d46a7a2`。この記録とタスクのチェックは検証後に追加した。設計・タスクの仮承認と正式な承認は区別する。

## 29基準の確認方法

[要件](requirements.md)の番号に対応する。[Rust 統合テスト](../../../tests/unit_type_arguments.rs)の各関数に入力と期待値がある。`cargo test --test unit_type_arguments` で全件を再実行できる。下表の全テストは標準検証の `rust.stdout.log` で成功し、終了コードは0。拒否例のコンパイラの終了コードや意図したトラップの終了コードはテスト内で個別に照合する。

| 基準 | テスト関数 | 確認した結果 |
|---|---|---|
| 1.1 | `unit_literals_are_initialized_and_returned_in_functions_and_closures` | `()` と `(())` が同じ Unit 値になる |
| 1.2 | `unit_call_order_and_early_exits` | 通常・外部・無名関数とメソッドの結果を1回だけ渡す |
| 1.3 | `unit_literal_errors_point_to_the_relevant_syntax` | `f()` と `f(())` の個数違反を呼び出し位置で拒否する |
| 1.4 | `assignments_in_value_positions_highlight_only_the_assignment` | 値位置の `=` と `+=` を代入の範囲で拒否する |
| 1.5 | `unit_literal_errors_point_to_the_relevant_syntax` | 型とパターンの `()` を拒否する |
| 2.1 | `explicit_unit_storage_and_specializations_preserve_values_and_effects` | 配列・タプル・構造体・列挙子と引数で値を渡せる |
| 2.2 | `inferred_unit_calls_share_explicit_specializations` | `let x = id(u());` の型が Unit になる |
| 2.3 | `unit_return_expressions_run_once_before_cleanup_in_each_body` | 返却式を1回評価してから後始末を行う |
| 2.4 | `unit_mismatches_point_to_the_conflicting_expression` | 異なる型との不一致を該当式で診断する |
| 2.5 | `unit_branch_order_and_result_storage` | 選択した腕だけを実行し、値の合流先だけを共有する |
| 3.1 | `explicit_unit_storage_and_specializations_preserve_values_and_effects` | 明示した `Box<Unit>`、列挙型、汎用関数を具体化する |
| 3.2 | `inferred_unit_calls_share_explicit_specializations` | 明示形と推論形で生成 C とヘッダーが一致する |
| 3.3 | `inferred_unit_calls_share_explicit_specializations` | `std.Option<Unit>` の中身から `T` を決める |
| 3.4 | `inferred_unit_keeps_independent_errors_and_checks_literals_and_bounds` | 同一型仮引数への矛盾した指定を拒否する |
| 3.5 | `inferred_unit_keeps_independent_errors_and_checks_literals_and_bounds` | 戻り型の情報だけでは推論しない |
| 3.6 | `assignments_in_value_positions_highlight_only_the_assignment` | `id(x=1)` を非値として拒否する |
| 4.1 | `unit_equality_uses_the_operand_types_of_each_specialization` | コピーした Unit を比較できる |
| 4.2 | `unit_equality_evaluates_both_sides_once_until_failure` | 等値は真、不等値は偽で、両辺を左から1回評価する |
| 4.3 | `unit_annotations_require_unit_values_and_do_not_enable_other_operations` | 算術・順序比較・条件式を拒否する。`Ord` は文書例 `unit_ord` も検査する |
| 4.4 | `unit_call_order_and_early_exits` | 失敗後の引数、外側の関数、トラップ後の処理を実行しない |
| 5.1 | `bundled_unit_variants_count_payloads_at_the_constructor` | `Ok(())` と `Some(())` の引数は各1個 |
| 5.2 | `bundled_unit_propagation_matches_explicit_returns_and_stops_at_traps` | 成功値を束縛または破棄できる |
| 5.3 | `bundled_unit_statements_save_only_the_input_before_testing_the_tag` | `?` の入力を1回評価し、成功時に継続する |
| 5.4 | `bundled_unit_propagation_matches_explicit_returns_and_stops_at_traps` | 失敗の伝播と明示返却で後始末の順序が一致する |
| 5.5 | `bundled_unit_propagation_checks_the_operand_and_destination` | Unit 自体の伝播と不正な伝播先を拒否する |
| 5.6 | `unit_literal_errors_point_to_the_relevant_syntax` | `match (())` の対象を拒否する |
| 6.1 | `unit_returns_preserve_the_c_abi_and_call_the_callback_through_a_closure` | 省略・明示とも C の戻り型は `void`。別翻訳単位からの呼び出し記録は `AT` |
| 6.2 | `unit_storage_is_rejected_at_the_declared_abi_type` | 直接・間接の格納を宣言位置で拒否し、CLI は C を出力しない |
| 6.3 | `unit_chain_depth_and_order` | 64・65・128段の順序と深さを実測し、伝播と打ち切りも別試験で確認する |

補足として、1.4 の文と for 節は `assignments_are_allowed_in_statements_and_for_clauses`、2.3 の裸の返却と起動処理は `bare_returns_require_a_known_unit_body_and_an_allowed_exit`、`bare_returns_and_fallthrough_run_cleanup_once_in_each_unit_body`、`hosted_startup_returns_zero_after_the_return_expression_and_cleanup` で検査した。型の置換後も参照位置の制約とサイズ・所有権の検査は維持される。型引数の不一致と情報不足を別々に検査し、不正な署名を再利用しない。

## 評価順と C 境界

- GCC 16.2.0 と Clang 23.1.6 で C99・C11・C17・C23、各 O0・O2 の16構成を使った。出力形式ごとに生成 C をコンパイルし、C の呼び出し側とリンクして終了値と標準出力を照合した。生成物と各段階のログは `CYTLUS_UNIT_TEST_OUTPUT` または Cargo のテスト用出力先の `unit_type_arguments` 以下に保存する。
- `unit_call_order` の副作用の期待順を1か所入れ替えると失敗し、復元後に成功した。入れ子の破棄は[タスク4.4の記録](tasks.md)に従い、開始版からある内側の `(void)((void)0);` は維持した。文の根への二重キャストを検査した。
- 通常列の括弧の最大深さは64段で130、65段と128段で6。両出力形式とも65段からスカラーの退避あり。`unit_chain_propagation` の生成 C 全体は64段で129、128段で128。途中のトラップでは3回目の印で止まり、初期値の伝播失敗時は後続の呼び出しが0回だった。各出力先の `depth.txt` と `run.log` で追跡できる。[Linux CI](https://github.com/shunniita/cytlus/actions/runs/49562187533/job/152604635875) の `ec041a9` で Ubuntu Clang 18.1.3 と連鎖試験2件の成功を確認した。WSL の Ubuntu Clang 18.1.8 でも同じ8出力を4規格・2最適化で実行した。
- 戻り型の明示・省略、hosted・freestanding、CLI の公開ヘッダー・手書き宣言の組み合わせで別翻訳単位から呼んだ。6.2 は6種類の型を外部引数・公開引数・C 互換フィールドに置いた18例で位置と文言、C 出力なしを照合した。

## 固定比較と個別検証

[実行手順](tasks.md#implementation-notes)の開始版の集合に対して `compare --through 10` を実行した。1,038入力、両形式で2,076観測、ヘッダー1,531件、差分0件。8.3・8.4・8.5・9.1・9.2 の各時点でも同じ件数が一致した。比較器の期待値は変更していない。

| 検査 | 観測結果（すべて終了0） |
|---|---|
| 汎用関数・型引数推論・汎用型・列挙型・標準 Option/Result | 各32構成で順に224・480・832・1,408・160観測。汎用関数・汎用型・列挙型の検査器自体の試験も成功 |
| freestanding | 130入力 × 8構成の構文検査と64実行。除外0件 |
| defer・評価順 | hosted と freestanding で各704観測。評価順は4規格の16構成 |
| 明示形との等価性・エラー伝播 | 10ケース20比較、伝播60観測 |
| 起動・公開ヘッダー・コールバック | 424件、4構成、288件 |
| 文書 | `tests/run_docs.py` の19組と `tests/generic_types/docs.py --generic-functions` の22例。言語仕様と列挙型の正常20例・拒否26例を含む。文言修正後に該当の検査を再実行 |
| 静的検査 | `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`git diff --check` |

freestanding の初回は11入力のヘッダー検査が失敗した。開始版と同じ入力・同じヘッダーであることを確認し、[言語仕様](../../../docs/LANGUAGE_SPEC.md)どおり C 整数型を使う1件では `stddef.h` と `limits.h`、浮動小数点を使う10件では `float.h` を追加で要求した。順番と全件一致の条件は維持して再実行した。

## 複雑度と標準検証

cccc 1.8.0 の `--no-cache --table` と JSON で共通の55ファイルを比較した。開始版4,622関数、作業版4,688関数で解析エラー0件。認知的複雑度の最大は `expression` の63で不変、循環的複雑度の最大は `render_expression_without_ordered_values` の65から66になった。新規の Rust 統合テストを含む56ファイルは4,757関数、解析エラー0件。PowerShell は対象0件のため未計測。

同じ Windows 環境で Rust 1.100.1、PowerShell 7.6.9、Python 3.14.10、GCC 16.2.0、Clang 23.1.6 を使い、他のビルドや試験を重ねずに `pwsh -NoProfile -File tests/run_compact.ps1` を実行した。

| 版 | 経過秒 | 成功した段数 | Rust 試験 | ローカルの `target/test-logs/` 以下の実行 ID |
|---|---:|---:|---:|---|
| 開始版 | 1,706.664 | 29/29 | 3,216 | `20261213T065723911Z-be6be95685f54fde802aca5598e3eada` |
| 検証対象 | 1,504.375 | 29/29 | 3,308 | `20261215T152356583Z-123f5570c68040fa8e517d172d9a5206` |

両版とも終了0。差は −202.289秒、比は0.8815。各1回の計測なので速度の改善を示すものとは限らない。

## 統合判定

技術検証は GO。構文・型検査・推論・評価計画・C 生成の順に、代入の非値と Unit の値を区別している。評価計画で値を要求する位置と破棄する位置を分け、生成 C では内部の格納と外部の `void` を区別する。新しいランタイム依存はない。独立レビューで見つかったタプルと複合代入の古い説明は修正し、対象の掲載例を再検証した。未完了の実装タスクはない。正式承認、マージ、リリースはこの判定に含めない。
