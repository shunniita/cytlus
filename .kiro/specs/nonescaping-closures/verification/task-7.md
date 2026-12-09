# Task 7: 具体化と到達可能性にリテラル本体を接続する

## 対象と承認

開始HEADは `43708f230e0f907d012f032845845a9c0d415b9d`。Task 7の境界「具体化・到達可能性と検証済みプログラムの統合」を実装した。実装後の独立レビューは APPROVED。要件・設計・タスクの正式承認は保留。

要件1.5、1.6、3.1、4.1、4.2と、設計の「型と名前解決」「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「要件と検証」を対象とした。要件・設計・タスク本文は、仮承認時のSHA-256 `f07a6f73…`、`782b3b15…`、`01b5d6b6…` と一致することを検査した。

## Task Briefと実装

作成地点から所有関数の具体化に属する正しい子の `BodyId` を取り出し、子・孫からのみ使う直接呼び出し、型、checked helperを保持できることを受入条件とした。同署名の別本体、未使用モジュール、未実体化の宣言を保持集合へ混ぜない。間接呼び出しには `CallTarget::Callable` を使い、架空の `FunctionId` を割り当てない。既存の再入診断と未使用コード検査を維持する。

- `BodyAnalysis` に作成地点と子本体の対応、使用型を追加した。`ValidatedProgram::literal_body_at(parent, site)` と既存の `body_analysis(id)` から、本体ごとの署名、捕捉、直接・間接の対象、型を参照できる。
- 依存収集専用の `dependency_expressions` は子へ再帰する。親の評価式を列挙する `body_expressions` は変更していない。worklistには親・子・孫の宣言時targetを渡し、所有関数の具体化文脈で準備済みの型引数と署名を使って既存の実体予約、辺、再入検査へ接続する。
- `checked_operations::attach` も依存収集専用の走査を使う。子だけの演算もhelper moduleの作成対象となる。`checked_rem` から除算helperへの依存を維持した。型付け済みchecked呼び出しの実際の直接targetも本体へ記録する。
- `KeepSet` は保持した関数の本体から作成先へ進み、子ごとの直接target、署名、捕捉型、使用型をたどる。間接targetから同署名の全本体を探す処理はない。リテラルを含む単一ファイルもこの経路を使い、リテラルのない従来の `All` では架空の子を保持済みとしない。
- 子だけの配列・タプルなどの定義も意味モデルへ渡す。列挙順は具体関数IDとソース位置で固定し、従来の親の型・評価計画の順を保つ。生成器の試験で直接構築する `KeepSet::Selected` にも新しい本体集合を明示した。

公開入口の暫定停止は維持した。同じ解析・構築処理をprivateな `analyze_program` に切り出し、内部試験ではその検証済みモデルを直接確認する。通常の `validate_for_compilation` は、その後に従来どおり未対応診断を返す。新しい有効入力のC生成・評価計画はTask 8以降、公開入口の有効化はTask 11の対象である。

## REDと負対照

保存先はすべて `target/nc7-evidence/`。`*.json` はargv、終了値、cwd、PATH、時間を持ち、`*.stdout` と `*.stderr` は完全な生出力である。

`red-model-behavior.*` は内部モデルの初回受入試験。exit 101で、子だけのchecked演算は `typing.rs` のhelper module不足によるpanic、子のgeneric呼び出しと間接呼び出しを含む保持解析は「validated non-wrapping call must have a resolved function」で失敗した。型や関数の情報不足を読み飛ばす修正はしていない。署名準備だけで止まっていた子の依存を予約・保持まで接続して解決した。

`red-all-body.*` はリテラルのない入力に架空の子を指定した対照でexit 101。`All` の新しい本体問い合わせを修正後、`green-all-body.*` はexit 0となった。

`component-negative-controls.*` と `negative-results.json` は3種類の感度検査である。worklistとchecked attachを開始HEADの実ソースに戻す対照、および保持解析の作成先への辺を除く対照を直列で実行した。すべてコンパイル成功後にexit 101となり、再入診断の欠落、checked helper不足、子だけの具体化の保持欠落をそれぞれ検出した。各ソースを `finally` で元バイトに戻し、SHA-256も照合した。復元後の `component-restoration.*` は新規7試験すべて成功した。

試験作成時のAPIの取り違えと、配列リテラルの必要な型注釈の欠落も初回ログに残した。相互再帰の診断位置は、通常関数と同様に型引数が変わって再入する `walk::<U>(n)` の辺であることを確認した。

## 受入試験と検証結果

新規7内部試験は `src/validated/closure_tests.rs` にある。2つの具体化から別モジュールのgeneric関数を使う子・孫、同署名の未使用本体、子だけのextern、通常入口の間接呼び出しと集成型、checked全6演算、自己・相互再帰の同一キー共有と型変更時の経路診断を検査する。同じソースを持つleft・right・unusedの3モジュールでは、名目的に異なるMarker型からwrapとechoの計4具体化、Stampの2実体、孫までの推移捕捉、unusedの除外を内部モデルで照合する。

| 検証 | コマンドまたはログ | 結果 |
|---|---|---|
| 最終Rust検証 | `final-contracts.*`。`cargo test --locked --offline --lib` と関連21個の `--test` を同時指定。全argvはJSONに保存 | lib 1115件、統合352件、計1467件成功、exit 0 |
| 両profileの実CLI | `cli-final.*`、`cli-results.json`、`cli/`。`python -X utf8 -B target/nc7-evidence/cli.py` | checked6演算×親の同演算・別演算・演算なし×子・孫の72観測と、再入20観測の92/92成功。すべてexit 1、C出力なし。正常入力の暫定停止と、型変更時の正位置診断を区別 |
| 既存636件の互換 | `compatibility-final.*`、`compat-final/`。`tests/nonescaping_closures/compat.py run` に開始実体、候補実体、信頼済み開始SHA、`--negative-controls` を指定 | 566正常・70拒否の終了値・生成C・診断が全件一致。実負対照3/3検出、復元後も636件一致、exit 0 |
| 互換証拠の再検査 | `compatibility-check.*`。`python -X utf8 -B tests/nonescaping_closures/compat.py check target/nc7-evidence/compat-final` | exit 0 |
| fmt | `fmt-check.*`。`cargo fmt --all --check` | exit 0 |
| Clippy | `clippy-final-2.*`。`cargo clippy --locked --offline --all-targets -- -D warnings` | exit 0 |
| build | `build-final.*`。`cargo build --locked --offline` | exit 0 |
| 差分 | `diff-check.*`。`git diff --check` | exit 0 |

関連21群はnonescaping_closures、nonescaping_closure_flow、reachability、generic_function_diagnostics、generic_function_modules、generic_functions_codegen、modules_cli、checked_addition、checked_subtraction_negation、checked_multiplication、checked_division、checked_remainder、standard_option_result、generic_types_codegen、generic_types_contract、diagnostics、type_diagnostics、second_class_references、readonly_array_slices、defer_statements、move_typesである。

開始コンパイラは `../wt-readonly-array-slices/target/debug/cytlusc.exe`。信頼済みSHA-256は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。実装中にCLIと互換性を測定した実体のSHA-256は `3afbc4113cc9fe975aa5cf2501d072103f0065ab50b235cf4a6f9aed74afe5ca`。

親は同じ実体で独立にCLIを実行した。直接std importの所在、引数数・型引数・qualified名の誤り、未使用関数を含む54/54、通常関数を挟む再入とlocalによる名前隠し24/24、子・孫だけのchecked24/24、再帰24/24を確認した。名目的な型と未使用関数の型誤りの対照も保存されている。元記録は `../closure-module-checked-6snkvbn_/` の `run-3afbc4113cc9`、`bridge-3afbc4113cc9`、`nominal-3afbc4113cc9` と、`../closure-child-worklist-loipkm99/` の `checked-3afbc4113cc9`、`recursion-3afbc4113cc9`、`observed-3afbc4113cc9` にある。JSONを `parent-*3afbc4113cc9.json` として複写した。これらは親の実行であり、上表の自分の実行とは分ける。通常関数に置き換えた対照のC実行は、無名関数自体の生成Cを検証した証拠とは扱わない。

## 複雑度、索引、実体

cccc 1.8.0で、変更した既存10ソースを開始HEADと候補について同じ対象・設定で測定した。`cccc-base-table.*` と `cccc-final-table.*` が `cccc --no-cache --table <files>`、`cccc-base-json.*` と `cccc-final-json.*` がJSONである。開始ソースの複写は `base/src/`、対象一覧は `complexity-files.json` にある。すべてexit 0、10ファイル、parse_error_count 0、関数数1363→1378。新規試験は `cccc-new-test.*` で別途測定し、1ファイル、関数数26、解析エラー0だった。

認知的複雑度・循環的複雑度の順で、`KeepSet::compute` は23/21→26/22、`Worklist::add_edges` は7/5→7/5、`attach` は6/5→6/5。新設 `dependency_expressions` は4/3、`direct_call_targets` は1/2。複雑度だけを下げるための分割は行っていない。

graphのlist_projects/index_statusで対象worktreeを確認した。索引世代は `2026-11-27T22:53:13Z`。attachのsearch_graph、outbound trace、snippetと、最終11ソースのcoverageを確認した。coverageはno_recorded_issueだが、既存ソースはmetadata_changed、closure_typingと新規試験はnot_trackedのため、根拠を実ソースで補完した。グラフの完全性は主張しない。

Windows、rustc/cargo 1.100.0、Python 3.14.9、PowerShell 7.6.9。`run.py` は指定のPowerShellディレクトリ、`C:/msys64/ucrt64/bin`、`C:/msys64/clang64/bin` をPATH先頭へ追加する。検証は直列実行した。`provenance.json` にHEAD、worktree、変更ファイル、CLIと実試験exeのSHA-256、toolchainとPATHを記録した。`tested-source.json` はsrc・tests・Cargo・build.rsの804ファイルを記録する。

最終テスト後、PowerShellからPythonへ渡した新規コメントが `?` へ置換されていたことを検出し、OutputEncodingをUTF-8にして `bodies.rs` のコメント1行だけを修復した。実行文と行数は変わらない。`postvalidation-comment-change.json` に旧・新SHAと唯一の差分、`test-run-source.json` に実行時の804ファイルを保存した。実行時fingerprintは `e359d8d4a0bcd13342bec8fbca303a2dcde6e5adf7ee893acc15fe3f75a79453`、コメント修復後は `46f9ca8435a9e08a33fba6f2d8eb95050ce368454cfbabd1d610c516f05a89ad`。全ファイルの照合とfmt・差分検査を再確認した。

## 独立レビューと完了確認

タスク7の独立レビューは APPROVED。レビュー対象は開始HEADからの全変更と新設試験。現在の804ファイルは `tested-source.json` と一致した。認知的複雑度の再測定では変更したRust 11ファイル、1,404関数、解析エラー0。レビューで挙がった実行ファイルの版の違いを上記と次の観測に記録した。

完了確認時のCLIのSHA-256は `3447ad4a2f2b50195339c4ad0de22ff38280e7a5dfa433c37b790efe59f49894`。この実体でモジュール54件、通常関数を経る再帰など24件、検査付き演算24件、自己・相互再帰24件を再確認した。名目的な型が異なる2個の具体化と、未使用関数の型誤りの対照も再実行した。上記の親の観測と同じディレクトリに、末尾 `3447ad4a2f2b` の記録がある。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: リテラル本体で使う関数・型を所有する関数の具体化文脈で解決し、実際の作成地点から保持するタスク7が独立レビューを通過した。
- EVIDENCE: Rust試験1,467件、CLI92件、互換636件と負対照3件、成分別の負対照3件と復元、親の独立CLI再実行。完全ログと実行対象は上記の検証記録にある。
- GAPS: 評価計画、無名関数の生成Cの実行、公開CLIでの有効化と機能全体の標準14群は後続タスクで検証する。
- NOTES: 要件・設計・タスク本文のハッシュは仮承認時と一致した。正式承認は保留。
