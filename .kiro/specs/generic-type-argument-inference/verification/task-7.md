# Task 7 型引数推論の統合検証

開始版は `200b451fe2a3519ff379dcbbbf38aabbbb456238`、変更後は `52b067ce24048757e18d6a595d849ca262030961`。2026-12-13、変更後の作業ツリーに差分がない状態で標準検証を単独実行し、全29段が終了0だった。事前検証は後述の実測時点と保存証拠を照合して再利用した。この記録の追加は検証対象のコード・入力を変えない。

環境はWindows x86_64、PowerShell 7.7.1、rustc / cargo 1.100.1、Python 3.14.10、GCC 16.2.0、Clang 23.1.6。MSYS2のucrt64、clang64をPATHの先頭に置いた。以下の件数は入力プログラムと構成ごとの観測を区別する。

## 実行結果と再現手順

リポジトリのルートで実行する。`<記録先>` と `<開始版観測>` は実行者が指定する保存先に置き換える。検証済みログを再利用し、並行して重い検証を走らせない。

```powershell
cargo test
pwsh -NoProfile -File tests/run_compact.ps1
pwsh -NoProfile -File tests/generic_functions/test_matrix.ps1 -RecordDirectory "<記録先>/gf-contract"
pwsh -NoProfile -File tests/generic_functions/run_matrix.ps1 -RecordDirectory "<記録先>/gf-matrix"
pwsh -NoProfile -File tests/generic_functions/inference/run_matrix.ps1 -RecordDirectory "<記録先>/inference-matrix"
python3 -B tests/generic_functions/inference_explicit_equivalence.py target/debug/cytlusc.exe "<記録先>/equivalence"
python3 -B tests/generic_functions/inference_compat.py compare target/debug/cytlusc.exe "<開始版観測>"
python3 -B tests/run_docs.py
python3 -B tests/generic_types/docs.py --generic-functions
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

| 検証 | 終了コードと観測 |
|---|---|
| `cargo test`（標準検証のRust段） | 終了0。3,216件成功、失敗0、ignored 0。 |
| 既存の `test_matrix.ps1` | 終了0。gcc/C11/O0の両モードで7例×2構成＝14実行、拒否3例×2モード＝6観測。部分構成を完全な行列として扱う呼び出しも拒否した。 |
| 既存の `run_matrix.ps1` | 終了0。7例×32構成＝224実行、拒否3例×2モード＝6観測、失敗0。 |
| 推論専用の `inference/run_matrix.ps1` | 終了0。15例×32構成＝480実行、拒否11例×2モード＝22観測。各実行で値、順序、終了状態が固定期待値と一致した。 |
| 省略版と明示版の等価性 | 終了0。10入力×2モード＝20比較、コンパイラ40呼出し、診断44比較。受理例の生成Cと、対象拒否例の診断文・位置が一致した。 |
| タスク1の互換性比較器 | 終了0。487観測一致、差分0。対象と除外は次節。 |
| 文書の全入口 `run_docs.py` | 終了0。19/19チェッカー成功。 |
| 汎用関数ガイドの専用入口 | 終了0。20ブロック（受理8、拒否12）、56コマンド。受理例は生成CをGCC・Clangでビルドして実行した。 |
| `fmt` / `clippy` | 各終了0。 |

32構成はGCC・Clang×C99/C11/C17/C23×O0/O2×hosted/freestanding。推論専用例の `evaluation_order` は `1, 2, 8` の順で出力し、`overflow` は実行時の検査でhostedは終了43、freestandingは終了42となる（各16構成）。
期待値を変えた場合に検査が失敗することも確かめた。拒否の期待文を1ファイルの1件だけ変えると専用経路は終了1、その1件を復元すると試行構成で終了0。17入力のハッシュが元の値に戻ったことを確認した。等価性の `--negative-control` は両版とも受理される型引数の変更を両モードで検出して終了1、復元後は20比較すべて成功した。型構文の位置を崩す対照4件も拒否した。

実行ログは、標準検証が `target/test-logs/20261212T170057416Z-d915d4b6c30c4719a24c83aedc7d5869/`、ガイドが `target/test-logs/generic-functions/docs-20261212T165235588377Z-75ff9a55de80425a80b33bc3cc071f9f/`。その他の各行列・比較の記録先には、コマンド、終了状態、入力のハッシュ、標準出力・標準エラーと集計を保存した。

事前検証の実測時点は、タスク5.1がHEAD `7362f23` に検査を追加した状態、タスク5.2がHEAD `b52d075` に比較器を追加した状態、文書検証がHEAD `44403fa` に文書変更を加えた状態。保存したコマンド・ログ・ハッシュは、それぞれ後続の `b52d075`・`44403fa`・`52b067c` に取り込まれた内容に対応する。変更後のコンパイラ・検査スクリプト・対応入力と照合し、5.1の227入力に変化はない。文書検証後の推敲でもコードブロックと診断の期待値は変わっていない。

## 開始版との互換性

開始版の別作業ツリーで作ったコンパイラに対し、`python3 -B tests/generic_functions/inference_compat.py save "<開始版コンパイラ>" "<開始版観測>" --source-root "<開始版の作業ツリー>"` で観測を再作成できる。タスク1の `inference_compat.py` は入口247件、入力ファイル772件から、受理のC 256件と拒否の診断231件を保存した。旧マニフェストには `source_commit` 欄がなかったため、開始版のコンパイラと入力772件を `200b451` と直接照合した。保存済みと再作成した487観測のハッシュも全件一致した（保存証拠 `baseline-proof.json`、`archives.txt`）。変更後との比較も全487観測が一致した。
結果が変わるため除いたのは `tests/std_core_functions/compat/qualified/implicit_type.cyt` と `mixed.cyt` の2入力だけ。前者は推論で受理され、後者は `missing` の未定義診断1件だけになることを両モードで確認した。
旧標準関数比較器の固定版 `7f1b651` は公開リポジトリに存在しないため、その比較は実行していない。代わりに上記の開始版比較を用い、qualifiedの現行5入力×2モード＝10観測と、不正な観測を拒む対照4件も確認した。

## 受け入れ基準との対応

番号は [requirements.md](../requirements.md) のまま。Rustの試験はすべて上記の `cargo test` に含まれ、診断は件数・順序・文・範囲を含む期待値と照合する。文書と専用経路は上記の別コマンドで確認した。
試験名の所在は `src/semantic/typing/call_inference/tests.rs`、`src/stdlib_tests.rs`、`src/semantic/generic_types/functions/{tests.rs,worklist/tests.rs}`、部分指定は `src/semantic/typing.rs`。長い試験名も検索できるよう省略しない。

| 基準 | 試験名・検証入口 | 観測 |
|---|---|---|
| 1.1 | `inferred_calls_generate_the_same_c_as_explicit_calls` | 同一モジュール、直接importした `support.first`、同梱 `std` の省略版と明示版で生成Cが一致。 |
| 1.2 | `references_bind_the_type_of_the_place_for_both_access_modes`、`named_instances_bind_by_declaration_and_argument_order`、`different_array_lengths_still_bind_the_element` | 共有・可変参照の場所、入れ子の `Pair<Box<bool>, Option<u8>>`、配列要素から対応する型を決定。 |
| 1.3 | `repeated_parameter_can_conflict_within_one_argument`、`conflict_keeps_the_first_binding_and_first_disagreement` | `Pair<T,T>` 内の `u8/bool` と、引数1の `i32` に対する引数3の `u8` の矛盾を保持。 |
| 1.4 | `coverage_errors_and_concrete_arguments_keep_their_own_diagnostics` | `f(undefined, true)` の具体仮引数 `u8` は `bool` との不一致を独立に報告。生成Cの等価性試験は具体仮引数と配列分岐も含む。 |
| 1.5 | `determined_parameters_supply_the_same_argument_context_as_explicit_calls` | 別引数の `1u8` で決定し、配列 `[1,300]` の `300` の範囲外を明示版と同じ位置に報告。配列・if・matchの受理も生成Cで一致。 |
| 1.6 | `different_array_lengths_still_bind_the_element` と `inferred_calls_preserve_argument_diagnostics` | 長さ3の配列から `u8` を決定でき、長さの違い自体は引数位置の不一致として報告。 |
| 1.7 | `inferred_calls_generate_the_same_c_as_explicit_calls`、`inferred_named_arguments_from_main_are_resolved_in_the_concrete_builder` | 生成C一致、`Box<i32>` の署名・具体化ID一致。専用行列は評価順と実行時検査も確認。 |
| 1.8 | `inferred_generic_bodies_share_explicit_instances_including_deferred_inner_calls`、`inferred_same_key_recursion_keeps_the_reserved_instance`、`inferred_different_key_reentry_matches_explicit_abstract_and_concrete_types`、`inferred_conflict_is_not_reinferred_in_concrete_bodies` | `T`・`Box<T>`・`[T;2]`・具体型と `first(id(x),x)` が明示版と同じ具体化を共有。同一キー再帰・別キー再入も一致し、宣言時の矛盾を1件に保持。 |
| 2.1 | `known_type_overrides_even_mixed_literals` と `inferred_calls_generate_the_same_c_as_explicit_calls` | リテラル以外を優先し、`std.min(x_u8,0)`・`std.unwrap_or(opt_u8,0)` を `u8` に決定。 |
| 2.2 | `literal_defaults_and_conflicts_follow_occurrence_order` | 整数リテラルだけなら `i32`。生成Cの等価性と専用例 `integer_default` の値1も一致。 |
| 2.3 | `literal_defaults_and_conflicts_follow_occurrence_order` | 浮動小数点だけなら `f64`。生成Cの等価性と専用例 `float_default` の値15も一致。 |
| 2.4 | `conflicts_point_to_the_later_argument` | `first(1,1.5)` の後続 `1.5` に `i32/f64` の矛盾を1件報告。 |
| 2.5 | `inferred_calls_preserve_argument_diagnostics` と等価性比較 | 範囲外の `256`・`300` の文と位置が一致。専用例 `overflow` は `255+1` をコンパイル時に拒否せず、実行時の検査でhostedは終了43、freestandingは終了42（各16構成）。 |
| 2.6 | `inferred_generic_body_literals_keep_explicit_diagnostics` | `first(x,1)` の `T/i32`、`2147483648` の範囲外、`1<<32` のシフト量の文と位置が明示版と一致。 |
| 3.1 | `undetermined_parameters_are_listed_once_in_declaration_order` | 未決定の `T,U` を宣言順の1件、片方だけ未決定なら `U` だけを関数名に報告。 |
| 3.2 | `conflicts_point_to_the_later_argument`、`each_conflicting_parameter_is_reported_even_at_the_same_span` | 型仮引数名、相違する型、引数番号を報告。同じ実引数範囲の `T` と `U` の矛盾を2件とも保持。 |
| 3.3 | `shape_mismatches_suppress_only_parameters_with_no_other_occurrences` | `std.swap(x,y)` は参照の診断2件だけ。別の未決定出現位置があれば推論不能も報告し、決まらない型は `Pair<T,i32>` のように名前を保持。 |
| 3.4 | `non_values_and_uncertain_arguments_suppress_undetermined_parameters` | Unit、無名関数、callable束縛を推論から除き、元の診断だけを明示版と同じ位置に出す。 |
| 3.5 | `inferred_invalid_closed_type_arguments_point_to_the_callee`、`inferred_move_arrays_in_generic_bodies_keep_explicit_formation_errors`、`inferred_forwarded_bound_failures_keep_declaration_and_concrete_diagnostics` | C整数・タプル・move配列・境界を従来規則で拒否し、宣言時と具体化時の診断を保持。CLI拒否例では終了1、C出力なし。 |
| 3.6 | `arity_errors_leave_inner_calls_independent` | `support.first(1)` は個数診断1件。個数違いの外側でも内側の `bad::<bool>` の境界違反を独立に報告。 |
| 3.7 | `coverage_errors_and_concrete_arguments_keep_their_own_diagnostics`、`independent_inner_errors_do_not_cascade`、`uncertain_branches_do_not_compare_defaulted_tuple_elements` | 網羅性・未定義・内側の不正型の後に推論不能や矛盾を重ねず、別に判明した枝の不一致は保持。 |
| 4.1 | `inference_compat.py`、`inferred_std_min_leaves_only_the_missing_function_diagnostic`、`inferred_calls_generate_the_same_c_as_explicit_calls` | 開始版比較487観測一致。`mixed.cyt` の未定義1件を両モードで固定し、`id::<i32>(id(1))` は受理。 |
| 4.2 | `generic_call_rejects_omitted_and_partial_arguments_at_their_original_spans` | `f::<i32>(1)` を `expected 2 type argument(s), found 1` と型構文の位置で拒否。 |
| 4.3 | `inference/run_matrix.ps1`、`inference_explicit_equivalence.py` | 480実行・22拒否観測と20等価比較で、hosted/freestanding双方の規則・生成結果を確認。 |
| 5.1 | `generic_types/docs.py --generic-functions`、ガイド参照のリンク検査 | `inferred` は終了42、`unresolved`・`expected-type`・`branch-conflict` は固定の文と位置で拒否。言語仕様の参照先も有効。 |
| 5.2 | `run_docs.py`、`generic_types/docs.py --generic-functions` | 全19入口とガイド専用入口が成功。旧省略拒否例を未決定例へ変更し、TRAITSの `omitted-type` の拒否とstruct・enumの全型引数必須の説明を保持。 |
| 5.3 | `tests/traits/docs.py --document`（`run_docs.py` のSTD検証） | `std-core-inference`・`std-core-explicit-return` を実行し、`std-core-inference-conflict`・`std-core-numeric-conflict`・`std-core-unresolved-type-args` を両モードで拒否。 |

## 境界と設計との差

[design.md](../design.md) の「責務の境界」「ファイル配置」「テスト」と、[tasks.md](../tasks.md) のImplementation Notesを照合した。
推論の分類・照合は `typing/call_inference.rs`、呼び出しの準備は既存の `prepare_call` を共有する。`type_call` から `infer_call` へ渡し、generic本体で記録した結果を `collect_body_calls` と `collect_block_calls` が具体化へ引き継ぐ。型の有効性、境界、再入、生成Cの規則は既存経路を利用する。外部crateの追加はない。

- 設計では推論済みの `check_forwarded_bounds` を別に作る想定だったが、既存関数が準備済み型引数を読むため共有した。`inferred_forwarded_bound_failures_keep_declaration_and_concrete_diagnostics` が両段階の診断を照合する。
- 設計の変更一覧にない `src/diagnostic.rs` で、重複判定に型仮引数番号を追加した。同じ範囲の異なる型仮引数の矛盾を消さないためで、ほかの診断の番号は固定する。`patterns.rs` はテスト用状態の初期化、`builtin_bounds_tests.rs` は下見の境界検査の回帰試験を追加した。
- 専用行列の `inference/` 配下、互換性比較器と日英READMEの使い方の更新は、タスク1・5・6に沿う配置の追加。実行検査を既存の行列に混ぜず専用経路に置いた。
- `Pair<T,[i32;2]>` の固定部分の長さ違いは、実引数全体の形の不一致として拒否する。未決定の `T` が文に残るため、全型仮引数が決まる等価性の対象には含めない。
- 個数不一致の `f(1,undefined)` は省略版では個数だけを報告する。明示版の未定義診断は伴わず、内側の呼び出しだけは独立して検査する。要件3.6の既知の差。
- 未確定の実引数が残れば、ほかの引数で決まった型でリテラル・配列・値を再検査しない。明示版の範囲外・長さ違いが出ない場合や、参照の渡し方の不一致で内側の診断が1件増える場合は、双方の拒否を確認するが診断の等価性の対象外とする。`UncertainBranches` もすべての枝の不一致を報告するわけではない。
- 境界違反の `add::<bool>(true, false)` の下線24文字は開始版と一致し、省略版は関数名3文字になる。設計の単純な位置対応の例外として、両モードで同じ文・開始位置と、それぞれの固定幅を照合した。

## 複雑度と残存検査

`cccc 1.8.0 --no-cache --table` とJSONを同一対象で比較し、すべて終了0、解析エラー0。開始版と変更後の既存16ファイルは2,042→2,125関数。別途文書チェッカー1ファイル（11関数）も比較した。追加7パスのうち対応言語6ファイル・106関数を解析し、PowerShell 1ファイルとCytlus入力は非対応のため未計測。Cのマクロ主体のdriverは解析対象だが0関数だった。

| 関数 | 認知的複雑度（前→後） | 循環的複雑度（前→後） |
|---|---:|---:|
| `type_call` | 26→21 | 29→31 |
| `type_argument` | 29→23 | 20→17 |
| `check_call_arguments` | 23→8 | 13→7 |
| `collect_block_calls` | 11→11 | 7→8 |
| `prepare_call` / `check_forwarded_bounds` | 4→4 / 8→8 | 5→5 / 6→6 |
| 新規 `infer_call` / `classify` | 9 / 19 | 8 / 25 |
| `tests/traits/docs.py` の最大値 | 43→43 | 27→27 |

再計測は `git diff --name-only 200b451..52b067c -- '*.rs' '*.py' '*.c'` の各パスを `cccc --no-cache --table` とJSON出力へ渡す。開始版は新規ファイルを除いた同じ対象で比較する。数値は責務の確認の補助とし、仕様の充足とは別に扱う。
未実装を示す注記の追加なし。秘密情報候補3か所は既存のリテラル照合で、埋め込み資格情報なし。`git diff --check 4567fd6..52b067c` は終了0。開始版との差分検査は設計133行の既存の末尾空白を検出して終了2となるため区別し、検証対象の設計版は変更しなかった。

## 標準検証の時間と判定

| 版 | 結果 | 単独実行の所要時間 |
|---|---|---:|
| 開始版 `200b451` | 全29段成功、終了0。Rust 3,160、snapshot 130を含む。 | 1,913.52027秒 |
| 変更後 `52b067c` | 全29段成功、終了0。Rust 3,216、snapshot 130を含む。 | 1,738.83642秒 |

両版とも失敗・スキップ・ignoredは0。差は−174.68秒（−9.13%）で、各1回の観測から性能向上とは判断しない。段別ではfloatが−31.1秒、float-releaseが−28.8秒、arithが−23.6秒、hosted-entryが＋11.5秒だった。タスク1の1,721秒は別の `cargo test` が併走した参考値で、今回の増減率には使わない。

開始版の標準ログは `target/wt-gtai-start/target/test-logs/20261212T155930763Z-6df1c165ae364d6b95af6d42bd5d08cc/`。両版の全29段の件数と時間は保存証拠 `timings.csv` でも対照できる。要件27基準、既存回帰、生成Cの実行、設計・境界の照合に阻害事項はなく、タスク7の検証記録を揃えた。機能全体の技術判断、人間による承認、PRの統合・公開はそれぞれ別に扱う。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 7
- EVIDENCE: 上記の両版29段、487互換観測、480専用実行と22拒否観測、20等価比較、文書19入口とガイド専用入口、27基準の対応、設計・境界・複雑度の照合。
- GAPS: タスク7の必須検証に未確認事項なし。診断の既知の差と計測対象外は本文に記載。
- NOTES: 機能の技術的な検証と、承認・PR統合・公開は別に扱う。
