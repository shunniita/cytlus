# Implementation Plan

2026-09-26承認の要件（Req 3.8を含む改訂版）と設計に基づく実装計画。全11タスク（サブタスクを含む）を番号順に直列実行する。
AST、`semantic.rs`、`typing.rs`、`codegen.rs`とテストファイルを複数タスクが順に編集し、cargoのビルド成果物とsnapshot・E2Eの実行環境も共有するため、`(P)`を付けない。
各挙動変更では実際のRED→GREENを記録する。任意扱いのタスクはない。

構文だけが`mut`を受け付けても意味は変わらない（すべての`let`は従来どおり受理され、Cも変わらない）。可変性検査を有効にした時点で、束縛を更新している既存sourceが拒否されるので、その移行は検査を有効にするタスク（3.4）の中で行う。`const`の付与（4.1）はsnapshotを一斉に変えるので、再生成と差分検査（4.2）を直後に置き、同じPRに入れる。

- [x] 1. 変更前の検証基準を固定する
  - 比較元を設計を含むコミット（`spec/binding-mutability-and-assignment`の現HEAD）に固定する。
  - 標準検証セット `pwsh -NoProfile -File tests/run_compact.ps1` を実行し、各段の終了コードと件数、ログの場所（`target/test-logs/<run-id>/`）を記録する。同じ対象版の完全なログと終了コードが既にあれば再利用する。失敗があれば変更前の問題として切り分ける。
  - 4.2の差分検査の比較元は、このコミットの`tests/snapshot/expected/`とする（`git show`で読めるので複製しない）。
  - 観測可能な完了条件: 標準検証セットの終了コード付き記録と、比較元コミットのIDが揃う。
  - _Requirements: 6.1_

- [x] 2. `let mut`とparameter位置の`mut`を構文で受理する
  - `let`の直後の`mut`を読み、可変・不変の区別をASTの宣言に残す。`mut`の後に名前がなければ既存の「変数名が要る」系のパースエラーになる。
  - parameter名の前の`mut`を読み、その位置をparameterに残す。パースは失敗させない。
  - ASTの宣言を分解している既存箇所（parserテストなど）を新しいfieldに合わせる。
  - 観測可能な完了条件: `let x`、`let mut x`、`let mut x: i32`の可変性と、`fn f(mut a: i32)`の`mut`位置を確かめるparserテストが通る。既存テスト、snapshot、生成Cは変わらない。
  - _Requirements: 1.1, 1.2, 1.5_

- [x] 3. 意味解析で可変性を検査する

- [x] 3.1 束縛の由来を記録して照会できるようにする
  - local宣言は宣言の可変性を、parameterはparameterであることを由来として登録する。重複、予約名、構造体名の判定と無効束縛の登録は変えない。
  - 名前から、名前解決と同じ内側優先の探索で由来を返す照会を加える。呼び出し側は名前解決に成功したあとにだけ照会する（無効な束縛は名前解決が失敗するので照会に届かない）。名前解決と型の結果は由来に依存させない。
  - 観測可能な完了条件: shadowingの双方向（外側が不変・内側が可変、その逆）で、照会が解決先自身の由来を返す単体テストが通る。既存の再宣言・初期化前使用の診断テストは変更なしで通る。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 6.4_

- [x] 3.2 parameter位置の`mut`を未対応として診断する
  - global収集で、`mut`を持つparameterに`mutable parameter is unsupported`を`mut`の位置で報告する。
  - 同じparameterが配列型なら、既存の`array parameter is unsupported`も独立に出る。
  - `mut`付きparameterは可変の束縛として登録し、その変数への代入にparameterの診断を重ねない。
  - 観測可能な完了条件: 文言とspanを確かめる診断テスト、配列parameterとの併発で2件出るテスト、`mut`付きparameterへの代入でD6の1件だけになるテストが通り、Cは出力されない。
  - _Requirements: 1.5, 4.1, 4.4_

- [x] 3.3 代入先の形を分類する
  - 左辺を「変数そのもの」「field・要素を経由した一部」「代入できない式」の3つに分類し、前の2つではfieldと添字を何段たどっても最初の変数をrootとして返す。左辺の形だけを見て、名前解決や型は参照しない。
  - 観測可能な完了条件: `x`、`p.x`、`a[i]`、`a[i].x`、`p.xs[0]`が場所、`f()`、`f().x`、`[1, 2][0]`、`x + 1`が代入できない式に分類される単体テストが通る。
  - _Requirements: 3.3, 3.6_

- [x] 3.4 代入の型付けに場所、配列型、可変性の検査を組み込み、既存sourceを移行する
  - 左辺の型付けに失敗したら何も追加しない既存の早期returnを保つ。成功したら、代入できない式ならD5、代入先の型が配列ならD7、それ以外はrootの由来で判定する（不変localならD1/D2、parameterならD3/D4、無効束縛なら沈黙）。いずれの診断も右辺の型付けを止めない。
  - 診断の文言は設計の表どおりとし、spanは左辺全体とする。
  - 検査を有効にした直後に失敗する既存テストを全件列挙し、その一覧をタスクの記録に残す。束縛の更新が原因のものはすべて`let mut`へ移行する。`cargo test`が読まないE2E 11件（`07_while_loop`、`09_struct_assign`、`11_array_assign`、`12_loop_array`、`15_logical_ops`、`18_bool`、`19_numeric_fidelity`、`20_cast`、`57_float_literals`、`63_expression_parentheses`、`74_bitwise_operators`）とexamples 2件（`array_test`、`phase2_test`）も移行する。代入の意味や期待値は変えない。一覧にない既存テストは変更しない。
  - E2E 11件はsnapshotの入力でもある（`run_snapshot.ps1`は`tests/e2e/cases`を読む）。4.1より前なので`let mut`にしても生成Cは変わらず、snapshotは緑のままになる。examplesはどのテストも実行しないので、`cyanc`で2件ともコンパイルが通ることを確かめる。
  - 不正なCを期待している既存テスト（配列全体の代入）を、D7の診断テストと初期値だけの生成確認へ分ける。
  - 観測可能な完了条件: D1〜D5、D7の文言・span、可変rootへの直接・field・要素・多段更新の受理、未定義名・未定義field・添字誤りで原因診断1件だけ、不変localへの型不一致代入で2件がsource順、独立した2違反が両方出る、D7が可変性診断を伴わない、D7と右辺の型不一致が両方source順に出る、配列のscalar要素・struct要素とstruct全体の代入が可変性だけで判定される、の各テストが通る。失敗テストの一覧、E2E 11件、examples 2件がすべて移行済みで、`cargo test`全体とsnapshotが緑になり、examples 2件がコンパイルできる。
  - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 4.1, 4.2, 4.3, 4.4, 6.2_

- [x] 4. 不変の宣言をCで`const`にする

- [x] 4.1 不変のlocal宣言に`const`を付けて生成する
  - 不変の宣言は宣言の先頭に`const `を付け、可変の宣言には付けない。一時変数の宣言と代入式の生成は変えない。
  - 宣言の文字列を完全一致や件数で検査している既存のcodegen・CLIテストのうち、`const`の付与で失敗するものは期待値へ`const `を足して更新する。検査の対象や件数は減らさない。
  - 観測可能な完了条件: `cargo test`全体が緑になる（snapshotだけは4.2まで失敗する）。加えて、 不変のscalar・struct・配列・多次元配列が`const`付き、可変の同じ宣言が`const`なしで出るテスト、同じsourceの`let`と`let mut`で生成Cの差が`const `だけであるテスト、一時変数に`const`が付かないテストが通る。
  - _Requirements: 5.1, 5.2, 5.3, 5.4, 6.3_

- [x] 4.2 snapshotを再生成し、差分が`const`の追加だけであることを確かめる
  - 期待C 77件を再生成する。1で採取した比較元と行単位で比べ、変わった行がすべて「行頭のインデント直後に`const `を足しただけ」であることを機械的に確かめる。それ以外の差分があれば止めて原因を調べる。
  - snapshotの入力sourceは、3.4で移行したE2E 11件以外は変更しない。
  - 再生成後に標準検証セット `tests/run_compact.ps1` を実行する。floatのoracleや停止・数値の検査は生成Cと期待Cを読むので、`const`の影響をここで確かめる。
  - 観測可能な完了条件: 差分検査がゼロ件の例外で終わり、標準検証セットが全段終了コード0になる。snapshotの更新はコード変更と分けたコミットになっている。
  - _Depends: 1_
  - _Requirements: 5.1, 6.1_

- [x] 5. 統合検証と文書

- [x] 5.1 生成CのコンパイルとCLIの診断経路を確かめる
  - `const`付きの生成Cがgcc・clangで既存フラグのまま成功し、移行した11件が従来の結果を返すことを、4.2の標準検証セットのログ（E2Eを含む）で確かめる。4.2以降にコード・設定・実行環境が変わった場合だけE2Eを再実行する。
  - CLIの統合テストで、可変性診断が既存のファイル名・行・列・source引用・caret形式で出ること、診断があればC出力ファイルを作らないことを確かめる。
  - 観測可能な完了条件: 参照したログでE2Eが全件成功しており、CLI統合テスト（表示形式、C出力なし）が通る。
  - _Requirements: 4.4, 4.5, 5.5, 6.3_

- [x] 5.2 利用者向け文書を現行仕様へ更新する
  - `README.md`の代入の行と`docs/LANGUAGE_SPEC.md`の`let`の記述に、`let`は不変、`let mut`は可変、root bindingによる更新可否、parameterは不変、配列全体の代入は未対応（暫定）を書く。
  - 設計のMigration Strategy手順3に対応する。番号付きの要件はない。
  - 観測可能な完了条件: 両文書の記述が要件と一致し、「planned」のままの記述が残っていない。
  - _Requirements: 1.1, 1.2, 1.5, 2.2, 2.3, 3.8_

- [x] 5.3 標準検証を全件実行する
  - 標準検証セット `tests/run_compact.ps1` を実行し、終了コードで判定する。4.2以降に変更がなく、同じ対象版の完全なログがあれば再利用する。1の記録と件数を比べ、減ったテストがないことを確かめる。
  - Req 6.5は範囲の要件なので、機能の検証ではなく、変更差分が参照・alias・所有権・borrow・bounds checkの規則を持ち込んでいないことの確認で満たす。
  - 観測可能な完了条件: 標準検証セットの全段が終了コード0で、件数が1から減っていない。
  - _Requirements: 6.1, 6.2, 6.3, 6.4, 6.5_

## Implementation Notes

- 基準（タスク1、2026-09-26）: 比較元コミット `2c7027c`。`tests/run_compact.ps1` は全12段が終了コード0（rust 695、snapshot 77、arith 3416、gcc/clang E2E O0・O2 各77、C23 各1、contract 1、float 18、float-release 43）。ログ `target/test-logs/20260925T154739791Z-4693040f40704f52a4057c91eefd410f`。
- CIは`cargo fmt --check`と`cargo clippy --all-targets -- -D warnings`も実行する。各タスクの完了前に両方を通す。
- コードコメントにタスク番号、要件番号（`Req 1.3`）、設計の診断記号（`D1`〜`D7`）を書かない。設計の外では意味を持たないため。
- `binding_origin`には本番の呼び出し元ができるまで`#[cfg_attr(not(test), allow(dead_code))]`が付いている。3.4で代入検査から呼んだら外す。
- `AssignTarget`と`assignment_place`にも`#[cfg_attr(not(test), allow(dead_code))]`が付いている。3.4で`type_assign`から呼んだら外す。clippyの`enum_variant_names`を避けるため、設計の`Place`は`AssignTarget`へ改名した。
- 3.4で検査を有効にした直後に失敗し、`let mut`へ移行した既存テスト: `codegen::tests::{float_division_remains_in_short_circuit_loop_and_initializers, float_literals_preserve_resolved_bits_in_every_expression_position, parentheses_lowered_comma_uses_the_destination_grammar}`、`validated::tests::float_fidelity_contexts_and_every_exact_site`、`tests/bitwise_checks.rs::comma_form_is_parenthesized_as_an_assignment_value`、`semantic::tests::{an_assignment_inside_an_initializer_checks_both_sides, an_assignment_supplies_the_left_type_to_the_right_side}`。assertionは変えていない。`codegen::tests::parentheses_preserve_existing_array_initializer_acceptance`は不正なCを期待する代入部分を配列型代入の診断テストへ移し、初期値の確認だけを残した。
- 代入の型付けは、場所・配列型・可変性の診断を出しても右辺の型不一致がなければ`Known(Unit)`を返す。`Poisoned`にすると、`let y: i32 = x = 1;`の外側の値位置`Unit`拒否（独立した原因）が消えるため。
- 4.2（2026-09-26）: 期待C 65件・188行を再生成した。比較元`2c7027c`との行単位の検査で、変わった行はすべて行頭インデント直後への`const `追加だけだった（違反0、LF維持）。
- 4.2の最初の標準検証で`float-release`だけが失敗した。`tests/float/stop.cyan`が`let n`を更新しており、float matrixのstop suiteがコンパイルに失敗していた。この入力は`cargo test`・snapshot・E2Eのどれも読まないため、3.4の移行一覧から漏れた。`let mut`へ移行し、全`.cyan`（`git ls-files '*.cyan'`）をcyancで再走査して他に漏れがないことを確かめた。移行後の標準検証セットは全12段が終了コード0（rust 733、snapshot 77、arith 3416、E2E各77、C23各1、contract 1、float 18、float-release 43）。ログ `target/test-logs/20260925T165214972Z-fa3e18f0c95a40d28df029c1a34f03b1`。
- 5.3（2026-09-26、`87a036c`）: 標準検証セットは全12段が終了コード0。rust 736（基準695）、snapshot 77、arith 3416、E2E各77、C23各1、contract 1、float 18、float-release 43で、基準から減った件数はない。`cargo fmt --check`と`cargo clippy --all-targets -- -D warnings`も通過。差分は参照・alias・所有権・borrow・bounds checkの規則を持ち込んでいない（Req 6.5）。ログ `target/test-logs/20260925T170945959Z-9ca6adf57bf34345b943bedf8b33fb05`。
- feature検証（2026-09-26、`6b18093`）: `kiro-validate-impl`はGO。標準検証セットは`87a036c`で全12段が終了コード0（以降の変更は文書だけ）。要件33項目はすべて実装とテストに対応する（1.3、5.4、6.1、6.4、6.5は既存挙動の維持または範囲の要件で、既存テストの非退行と差分確認で満たす）。統合検証では`binding_origin`がpanicする経路がないこと（未定義・初期化中・予約名・関数名・構造体名のroot）と、受理されたプログラムが`const`のC objectへ書き込まないこと（`gcc -std=c99 -Wall -Wextra -pedantic -Werror`）を実測した。Codexの独立レビューも所見なし。設計のFile Structure Planへ、実際に変更した`README.ja.md`、`tests/float/stop.cyan`、テストファイルを追記した。
- 敵対的レビューの反映（2026-09-26）: `/code-review`、`/pstack:interrogate`（opus・sonnet）、mino系3スキル、ponytailの指摘を直した。(1) `Unit`を返す呼び出しなど値を持たない左辺で`invalid left-hand side`が出なかった。形の分類を型付けより先にした。(2) 再宣言・重複仮引数が拒否されると先の束縛の可変性で派生診断が出た。再宣言側の`mut`を先の束縛へ引き継ぐ。(3) `mut`付き仮引数の由来を`Parameter(Mutable)`にした。(4) 名前の探索を`lookup`へ一本化し、`binding_origin`はpanicせず`Option`を返す。(5) 直接代入と部分更新の重複を`check_place_update`へまとめた。(6) 代入右辺の到達しない波括弧経路を外した。修正後の独立レビューで、代入できない式の右辺から期待型を外すと`g() = 3000000000`（`i64`）で派生診断が出る退行が見つかり、左辺の型を手掛かりとして渡す形に直した。`ScopeStack`の`semantic/scopes.rs`への切り出しは本機能の範囲外として別PRに回す。標準検証セットは全12段が終了コード0（rust 738）。ログ `target/test-logs/20260925T211507613Z-f4b98b010bff4aec8b23d9699019ee63`。
