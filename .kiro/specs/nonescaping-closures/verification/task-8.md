# Task 8: 作成・転送・間接呼び出しの評価順を計画する

## 対象とTask Brief

開始HEADは `b1f9083fad71681d4bb7ea767289f507f0a70ba3`。Task 8の境界「制御と評価計画」だけを実装した。要件1.3、2.1、2.6、3.4、3.6、4.2と、設計の「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「作成と呼び出しのC表現」「要件と検証」を確認した。設計の見出しには節番号がないため、見出し名を参照する。

受入条件は、親には元の作成位置で各root全体のコピーを1回計画し、子には独立した型・借用・所有・呼び出し・結果・評価表を渡すこと。直接リテラルを渡す実引数と間接呼び出しの複数引数を左から右に確定し、集成値の結果射影とUnitを扱うこと。転送では環境を作り直さず、作成を短絡、defer、matchのガードや各armから前倒ししない。本体・位置・種別による台帳で欠落と重複を別々に検出する。

`approval-hashes.json` で要件・設計・tasksのLF正規化・完了checkbox正規化後のSHA-256を検査した。仮承認時の `f07a6f73…`、`782b3b15…`、`01b5d6b6…` と一致する。実装担当はこの版で独立レビューに提出した。

## 実装と契約

- `src/semantic/evaluation.rs` は関数全体を除外する暫定経路を削除し、明示したBodyIdとブロックから計画する。`body_expressions` は子の内部へ入らず、作成を感受的な式として扱う。既存のOrderedValues、ReadAccess、Match、結果storageを再利用する。
- 新設 `src/semantic/evaluation/closures.rs` は通常本体と各リテラルを別々に計画する。`LiteralTyping` の型・借用・所有・呼び出し・結果表を本体別SemanticModelへ移し、具体化時も同じ処理を使う。全体のBodyTableは借用し、子へ渡す共通データは必要な8フィールドだけコピーする。捕捉の確定型も子の宣言型表へ登録する。
- `ClosureCreationPlan` は親BodyId、子BodyId、具体署名、使用順の捕捉リストを持つ。作成位置との対応は親のchildrenに基づく。spanの包含から親子を推測しない。捕捉rootの複数使用は既存の1捕捉にまとめ、通常の一時値要求には環境を入れない。作成計画も完成後の欠落・重複・親違い検査と描画台帳の対象になる。
- `type_indirect_call` は成功した引数型から既存のCall候補を記録する。間接targetには既存のCallTarget::Callableを使い、架空のFunctionIdを作らない。Unitの値storageを要求しない。
- `ValidatedProgram::body_semantics(id)` は明示した具体本体の表を返す。`closure_creation_at(parent, site)` は親の一致も検査する。評価計画の使用箇所は共有モデルごとに1回列挙し、子にはBodyIdを付ける。
- `PlanLedger` のキーはBodyId・位置・種別。保持判定には `keeps_body` を使う。リテラルのないKeepSet::Allでも通常本体の欠落を検出する。生成器の通常本体の記録はFunctionIdをBodyIdへ包み、既存の関数同一性を保つ。

Cの記述子・環境型・helperの命名と描画、子の生成文脈への切替、公開CLIの有効化はTask 9–11に残す。作成計画は専用表から取得し、描画時はClosureCreationの台帳へ記録する。通常のtemp要求に環境が存在しないことを、環境を不要と判断する根拠にはしない。

## REDと試験の感度

以下の証拠はすべて `target/nc8-evidence/` にある。各コマンドのargv、cwd、PATH、終了値、実行時間、実体SHA-256はJSON、完全な出力はstdout/stderrへ保存した。後半の各実行にはsource.jsonとソースfingerprintもある。

`red-parent.*` は変更前の受入試験でexit 101。リテラルを含むmainの評価計画が0件だった。接続途中の `green-parent-2.*` は間接呼び出しの型付き候補の欠落を検出しexit 101、候補記録後の `green-parent-3.*` はexit 0。最終試験では単なる件数に加え、リテラル自身が後続のtickより先に保存される直接operandであることを確認する。

`component-negative-controls.*` と `negative-results.json` は実ソースを一時変更する3負対照。作成の感受性を外す、間接呼び出しの候補を外す、台帳キーを所有する通常関数だけへ潰す変更を直列に実行した。いずれもコンパイル成功後にテストがexit 101となった。各変更はfinallyで元バイトへ戻し、SHA-256を照合した。復元後の最終試験は成功した。

最終点検の `red-capture-declarations.*` は、子の宣言型表で捕捉のfromを引くと「declaration was not registered」でexit 101となった。`green-capture-declarations.*` は登録後に専用9件が成功した。scalarと集成型の捕捉型を子表から取得できることを恒久assertで検査する。

作成表を欠落・二重登録・異なる親にする内部対照、同ownerの複数BodyIdに同じ位置・種別を与えた台帳の欠落と二重描画、Allの通常本体の欠落も恒久試験で検査する。途中のコンパイルエラー、テストの宣言位置検索の誤りも初回ログに残した。

## 検証結果

| 検証 | コマンド・ログ | 結果 |
|---|---|---|
| 全libと関連28群 | `final-contracts-2.*`。`cargo test --locked --offline --lib` と28個の `--test`。完全argvはJSON参照 | lib1127件と統合529件成功、exit 0 |
| 既存入力の互換 | `compatibility-release.*`、`compat-release/`。`tests/nonescaping_closures/compat.py run` に開始実体と候補、信頼済み開始SHA、`--negative-controls` を指定 | 566正常・70拒否の636件で終了値・生成C・診断が一致。実負対照3/3検出、復元後636件も一致、exit 0 |
| 互換記録の検査 | `compatibility-release-check.*`。`python -X utf8 -B tests/nonescaping_closures/compat.py check target/nc8-evidence/compat-release` | exit 0 |
| build | `build-release.*`。`cargo build --locked --offline` | exit 0 |
| fmt | `fmt-release.*`。`cargo fmt --all --check` | exit 0 |
| Clippy | `clippy-release.*`。`cargo clippy --locked --offline --all-targets -- -D warnings` | exit 0 |
| 差分 | `diff-release.*`。`git diff --check` | exit 0 |

関連28群はnonescaping_closures、nonescaping_closure_flow、evaluation_order、reachability、generic_function_diagnostics、generic_function_modules、generic_functions_codegen、modules_cli、checked_addition、checked_subtraction_negation、checked_multiplication、checked_division、checked_remainder、standard_option_result、generic_types_codegen、generic_types_contract、diagnostics、type_diagnostics、second_class_references、readonly_array_slices、defer_statements、move_types、tuple_values、tuple_let_bindings、tuple_assignment、array_bounds、match_patterns_contract、range_foreach_codegen。

最初の統合検証後に親の入力を恒久化し、捕捉型の宣言表登録も修正した。`final-contracts-2.*` はこれらを含む最終候補で全libと関連28群を再実行した記録である。新規12試験を含む。

専用9試験は `src/validated/closure_evaluation_tests.rs`。元位置のroot読取り、子だけの副作用表、直接リテラル引数、間接複数引数の順序、配列戻り値の射影、Unit、転送時の追加環境なし、短絡、defer、ガード、未選択arm、2つの通常本体と孫、2つの具体化、集成値環境を検査する。残る新規3試験は作成表と台帳の完全性を検査する。既存の通常評価表比較は通常の各計画と一時値の一致を維持し、新しく増える作成計画1件も別に検査する。

`tests/nonescaping_closures/evaluation/{match,aggregate,lib}.cyt` は親の独立入力をバイトのまま複写した。matchの各armの同名nが異なる宣言に解決することを捕捉計画と照合する。array・enum・tupleを捕捉する同署名の2環境は別BodyIdを持ち、import先への転送で再作成されない。

## 親の独立測定との対応

親は `../closure-plan-invariance-bejo7xih/sample-xlkj8xnr/` で独立Rust試験8/8を実行し、対象69 RustファイルのSHA一致を確認した。通常引数だけの関数でも普通のOrderedValues/ReadAccessが保持される3件、親の取り違え・台帳の重複・具体化・match束縛・集成値転送を含む。`parent-independent-*` にログとsnapshotを複写した。これは親の測定であり、自分の上表の実行とは区別する。

親の `../closure-eval-order-t2n5zfm_/`、`../closure-match-order-y4q1qoyx/`、`../closure-aggregate-forward-xkbctmcu/` の通常関数対照は、それぞれ16構成×4入力で観測された。作成・呼出順の対照には5負対照、集成値には環境等の誤再利用と順序反転の5負対照がある。純粋な捕捉コピーの前倒しは外部トレースだけでは分からないため、Task 8では元の作成位置とガード・armの捕捉元を内部計画で直接検査する。通常関数対照のC実行を、無名関数のC実行の証拠とは扱わない。

親の全体clone対8フィールドcloneの交互A/B計測は `parent-model-copy-timings.json` にある。24/48/80関数で中央値10.8→8.2、22.1→11.5、45.6→14.1ms。終了値と診断は一致した。採用した実装は必要な8フィールドだけをコピーする。

## 複雑度、索引、実体

cccc 1.8.0で開始HEADの複写と最終既存10 Rustファイルを同じ設定・対象で測定した。`cccc-base-{table,json}.*` と `cccc-final-{table,json}.*` が完全出力。全コマンドexit 0、10ファイル、1357→1368関数、解析エラー0。新設2 Rustファイルは `cccc-new-release-{table,json}.*` で32関数、解析エラー0、exit 0。合計12ファイル1400関数を計測した。

認知的複雑度・循環的複雑度の順で、既存expressionは21/26→21/26、完成計画検証はvalidate_functionsの53/23からvalidate_blocksの54/24、plan_evaluationは5/4からplan_blocksの1/2とplan_bodiesの6/4になった。literal_modelは1/2。表の追加による責務を保ち、数値だけを下げるための分割はしていない。

MCPのindex_statusで専用checkoutを確認した。世代は `2026-11-28T00:29:04Z`。plan_evaluationの呼出元とEvaluationPlannerのsnippetを確認し、既存10ソースと新設2ソースのcoverageを検査した。no_recorded_issueだが既存はmetadata_changed、新設はnot_trackedのため、根拠にしたコードは実ソースで補った。グラフの完全性は主張しない。

`provenance.json` にHEAD・worktree・toolchain・CLIの実体SHAを保存した。Windows、Rust/Cargo 1.100.0、Python 3.14.9。開始実体は `../wt-readonly-array-slices/target/debug/cytlusc.exe`、信頼済みSHA-256は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。最終候補CLIは `e127536cefa6ce9333e845cd4d35b6b41d0f6ef302999fd4536d97c786243349`。rawログは実試験exeのSHAも保持する。

最終統合検証 `final-contracts-2.source.json` の対象809ファイルのfingerprintは `d270bdf25c803a0d1d3a4273843e056fc27d2d59069909bf13c6432b02e47493`。全ソースを実ファイルと照合した。互換比較・fmt・Clippyも同じfingerprintに対応する。日本語を含む本文と変更ソースはUTF-8で検査した。

## 独立レビューと完了確認

独立レビューの判定は APPROVED。提出時の16ファイル、809入力の照合値、仮承認済み3文書が一致した。変更したRust 12ファイル、1,400関数の複雑度測定は解析エラー0。修正を要する指摘はなかった。

親は固定候補で8件の独立した内部試験を実行した。別関数の作成計画を誤って取り出せないこと、入れ子の台帳キーが一意であること、2個の具体化で捕捉元と作成位置を区別することを確認した。通常の式の評価計画、matchのガードと各分岐が読む束縛、集成値を捕捉する2つの環境も照合した。実行結果と対象Rust 69ファイルの照合値は `../closure-plan-invariance-bejo7xih/sample-xlkj8xnr/` にある。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 捕捉の作成・同期転送・間接呼び出しを本体ごとに正しい位置と順序で計画するタスク8が独立レビューを通過した。
- EVIDENCE: 最終ライブラリ試験1,127件、関連28群529件、互換636件、実装の負対照3件、互換比較の負対照3件、独立した内部試験8件。実行コマンド・環境・実体の照合値は上記の通り。
- GAPS: 新構文の標準C宣言・描画・実行と公開CLIでの有効化はタスク9–11、機能全体の標準検証はタスク14で扱う。
- NOTES: 正式承認は保留。
