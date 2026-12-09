# Research & Design Decisions

## Summary
- **Feature**: `match-patterns`
- **Discovery Scope**: Extension（既存の `match` の解析・検査・計画・C出力を一般のpatternへ広げる）
- **Key Findings**:
  - patternを読む箇所は狭い。AST `Pattern` を直接読むのは parser（`src/parser/tagged_unions.rs`）、型検査（`src/semantic/tagged_unions.rs`、`src/semantic.rs` の文match）、所有検査（`src/semantic/moves/flow.rs` の `check_pattern_inputs`・`bind_pattern_moves`）、評価計画（`src/semantic/evaluation.rs`）だけである。references・returns・reachability はarmの範囲と本体しか見ない。
  - 束縛のC storageは宣言Spanをkeyにした `TempRole::MatchBinding` で、識別子の使用は `binding_declaration_at` から宣言Spanを引いて同じkeyへ届く。`|` の候補ごとに同名の出現があっても、代表の宣言Spanを1つに決めれば既存の名前割当を変えずに済む。
  - 現行のC出力は「armごとにtag比較→束縛の代入→本体」という逐次判定である。入れ子のpatternもarmごとの短絡 `&&` の条件にすれば、既存programの条件式・代入式・temp要求順を1文字も変えずに表せる。

## Research Log

### 既存のpattern処理の範囲
- **Context**: 変更が届く範囲と、既存programの出力を保てるかを確かめる。
- **Sources Consulted**: `src/ast.rs:50-72`、`src/parser/tagged_unions.rs:241-322`、`src/semantic/tagged_unions.rs:306-745`、`src/semantic.rs:3714-3762`、`src/semantic/moves/flow.rs:517-547,888-932`、`src/semantic/evaluation.rs:353-441,1268-1308,2081-2177`、`src/types.rs:434-507`、`src/codegen/tagged_unions.rs:153-393`。`Pattern::`／`.pattern` をsrc全体でgrepした。
- **Findings**:
  - `MatchArmTracker` が1段のvariant集合だけで網羅性・重複・末尾wildcardを判定し、到達しないarmの診断はarm検査中に出す。
  - `MatchSite.enum_id` と `MatchSubjectCapture::OwnedValue.enum_id` が対象をenumに固定している。tempの型要求は `ResolvedType::Enum(enum_id)`。
  - codegenは条件を `"{prefix}{tag} == UINT64_C(n)"`、束縛を `"{temp} = {prefix}{payload}.{variant}.{field}"` と `"(void){temp}"` の組で書く。単一armで束縛がないときだけ `(void)subject` を出す。
  - flowは観察なら `UseMode::PlaceRead`、所有なら `UseMode::Value` で対象を一度読み、各armを対象評価後の状態から始め、move型の束縛を新しい所有値として積む。
- **Implications**: patternの意味を `ResolvedPattern` の木として `MatchSite` に持たせ、flow・evaluation・codegenはASTではなくこの木と束縛表を読む形へ移す。

### 条件位置の先読み
- **Context**: Requirement 7.2 は、`if`・`while`・for-eachの見出しで、最初のarmの終わりまでに括弧の外の `=>` があるときだけ `match` とする。
- **Sources Consulted**: `src/parser.rs:118,789-806,881,934,1248,1552`、`src/parser/tagged_unions.rs:297-322,431-468`。
- **Findings**: 現行の `peek_match_first_arm_body` は `_` と `Type::Variant(...)` の形だけを読み、名前・literal・タプル・`|` を知らない。文位置の判定（`is_statement_match_start`）も同じ関数で最初のarm本体が `{` かを調べている。lexerのclone（`generic_types::Lookahead`）は副作用のない先読みを提供する。
- **Implications**: 先読みを「`{` の後、括弧 `()`・`[]`・`{}` の深さ0で `,` か対応する `}` に達するまでに `=>` があるか、あればその次のtoken」に一般化する。条件位置の判定と、文位置の文match／式matchの判定の両方がこの1関数を使う。

### 整数literalの値と出力
- **Context**: Requirement 2.6・2.11 の値域・接尾辞・`-` の扱いと、Cでの比較の書き方。
- **Sources Consulted**: `src/numeric.rs:36-61`、`src/semantic/typing.rs:38-91,348-362,757-815,883-905`、`src/codegen.rs:165-180`。
- **Findings**: `IntegerMagnitude` は検証済みの非負u64、値域判定は `integer_fits(i128, width, signed)`、接尾辞は `type_of_integer_suffix`。式の側は `-` を `Prefix` として剥がし、`i64` 最小値と広い `u64` を `INT64_MIN`・`UINT64_C` で出す。
- **Implications**: patternの整数は `i128` の値と位置の整数型を持つ。値域・接尾辞・符号の検査には既存helperを使い、診断文も式と同じ文面にする。C出力は既存の整数定数の規則（`i64` 最小値は `INT64_MIN`、`i64` を超える `u64` は `UINT64_C`、負の値は括弧付き）で比較の右辺を書く。

### 既存の検証資産
- **Context**: Requirement 7.3・7.4・8.3 の検証経路。
- **Sources Consulted**: `tests/tagged_unions/{README.md,run_matrix.ps1,docs.py,examples.json,cases.csv}`、`tests/standard_option_result/{run_matrix.ps1,driver.c}`、`tests/tagged_unions_codegen.rs`、`tests/generic_types_contract.rs:1026-1070`、`tests/standard_option_result.rs:270-300`、`src/semantic/tagged_unions.rs:1297-1560`、`src/semantic/generic_types/functions/{tests.rs,worklist/tests.rs}`。
- **Findings**: `tests/tagged_unions/run_matrix.ps1` は `-SuiteDirectory`・`-SourceName`・`-CaseCount` で別suiteを受け、standard_option_result などが薄いwrapperで再利用している。`docs.py` は `docs/TAGGED_UNIONS.md` の `<!-- tu-example: id -->` blockを抽出し、受理例はgcc/clangで終了値、拒否例は診断1件とC非出力を確かめる。例の総数・受理数・拒否数は定数で固定されている。
- **Implications**: 実行matrixは `tests/match_patterns/` の新suiteを既存runnerのwrapperで作る。文書例は `TAGGED_UNIONS.md` に節を足し、`examples.json` と `docs.py` の件数定数を更新する。既存の `tests/tagged_unions` のoracleは変えずに回帰検証へ使う。

### 文言が変わる既存テスト
- **Findings**: 次のテストは本仕様で文言または受理可否が変わる。
  - `src/semantic/tagged_unions.rs` の `match_checks_scrutinee_and_all_arms_without_missing_enum_cascades`（bool対象が受理され、variant patternの型不一致になる）。
  - `src/semantic/generic_types/functions/worklist/tests.rs` と `functions/tests.rs` の `opaque_match_scrutinee_is_diagnosed_at_declaration_only` ほか（対象の診断文が変わる。i32対象は受理される）。
  - `tests/generic_types_contract.rs` の `i32::Some(x)`（「expected a variant pattern or `_`」が「expected a pattern」になる）。
  - `src/parser/tagged_unions.rs` の `restricted_pattern_rejects_each_unsupported_form_once`（多くの形が受理になるため、新しいparser testへ置き換える）。
  - `tests/tagged_unions_contract.rs`（:1150付近の `PatternBinding` を使うAST test、:1242の `match (x) { 1 => 1 }` を構文エラーとして扱う入力）。
  - `tests/tagged_unions/coverage.json`（3.5ほかが削除・改名するtest関数名を参照し、`docs.py` がその存在を検査する）。
- **Implications**: 「already covered」「unreachable `match` arm」「cannot bind a move payload」の文面は保つ。旧形式の「missing variant(s)」は旧文言を先頭に保ち、反例を後ろに足す（既存testは部分一致なので通る）。

### Codexの独立レビュー（1回目、NEEDS_FIX 11件）で確かめた事実
- `src/semantic/moves/flow.rs:239` の `check_functions` は、関数の範囲に診断があればその関数の検査を飛ばす。Spanで除外すると同じSpanの型の誤り（値位置の非網羅matchで全armがUnitなど）まで隠すので、Coverageの診断は別リストに貯めて所有検査の後で合流する。`src/semantic/references.rs:113-134` の `check_full_expressions` は診断による関数のスキップを持たないので変更しない。
- `src/parser.rs` の `parse_let_statement` は `let` の後に識別子、その後に `:` か `=` を要求する。`let E::V(x) = e;` は現状「`=` after the variable name」の構文エラーになる。
- runnerは `-SuiteDirectory` を省くと `tests/tagged_unions` を読む。trace関数 `record` はC側（`tests/references/record.c`）にあり、fixtureは `extern "C"` で宣言する。
- `src/semantic/generic_types/functions/worklist.rs:337` は宣言時に無効になった対象のSpan（`invalid_match_scrutinees`）だけを具体化の検査へ渡す。pattern位置も同じ経路で渡す必要がある。
- `ref` は `src/token.rs` の予約語表になく通常の識別子、`mut` は予約語。
- 分割宣言（`src/parser.rs` の `parse_tuple_let_statement`）と関数仮引数（`parse_function_params`）は match parserの外にあり、未対応patternの診断の所有者になる。
- `tests/tagged_unions/driver.c` は `tu_run(int32_t)`・`TU_NAME`・`TU_CASE_COUNT` のmacroで別suiteから再利用できる。
- `docs.py` は拒否例の診断文を検査していない。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|---|---|---|---|---|
| armごとの逐次判定（採用） | 各armのpatternを短絡 `&&`／`\|\|` の条件式にして上から順に試す | 既存出力と同形で、旧programのCを変えない。必要な値だけを読む規則が式の短絡で保証される | 同じtagを複数armで読み直す | 判定は副作用のない比較だけなので読み直しは意味を変えない |
| 決定木へのcompile | Maranget流にtestを共有する木を生成 | 読み取り回数が少ない | 既存programの出力が変わる。式matchの条件演算子連鎖と束縛の取り出しが複雑になる | Requirement 7.3 の互換の説明が難しくなる |
| 網羅性：Maranget の usefulness（採用） | 行列の特殊化と既定行列で有用性と反例を求める | enum・タプル・bool・整数を同じ枠で扱い、反例をpatternの形で作れる | 候補ごとの到達判定で呼び出し回数がarm数に比例して増える | 整数は値ごとに行を分けて特殊化する |
| 網羅性：値空間の列挙 | 型の値を数え上げる | 単純 | 整数・入れ子で値空間が爆発する | 不採用 |

## Design Decisions

### Decision: patternの意味を `ResolvedPattern` の木で下流へ渡す
- **Context**: flow・evaluation・codegenがAST patternをそれぞれ読み直すと、候補の代表名・型・variantを別々に再解決することになる。
- **Alternatives Considered**:
  1. 各passがAST patternを再帰的に読む。
  2. 型検査がpatternを解決済みの木と束縛表へ変換し、`MatchSite` に載せる。
- **Selected Approach**: 2。束縛は `|` の候補をまたいで代表の宣言Span（最も左の出現）に1つにまとめる。
- **Rationale**: 既存の `MatchSite`／`ValidatedProgram` の境界に合い、codegenがscopeを再構築しない原則を守る。
- **Trade-offs**: `types.rs` の公開構造が変わるため、evaluationの整合検査も合わせて書き換える。
- **Follow-up**: 代表以外の出現は宣言として登録しない。flowとcodegenが代表だけを見ていることをunit testで固定する。

### Decision: 束縛の値は候補ごとの判定から選ぶ条件式で取り出す
- **Context**: Requirement 3.3・6.5。合った候補からだけ値を取り出す。
- **Alternatives Considered**:
  1. 候補ごとにC側でflagを立てる。
  2. 束縛ごとに `候補1の判定 ? 候補1の位置 : 候補2の位置` の条件式で取り出す。
- **Selected Approach**: 2。最後の候補は判定を省く（armが選ばれている以上どれかの候補が合っている）。
- **Rationale**: 新しいtemp・role・名前を増やさず、文matchと式matchで同じ式を使える。合わなかった候補の位置は条件演算子の評価規則で読まれない。
- **Trade-offs**: 判定式を束縛の数だけ繰り返す。判定は比較だけなのでコストは小さい。

### Decision: 到達しない候補はすべて報告する
- **Context**: Requirement 5.3 は `|` の各候補に到達性を定義する。初版では外側の候補を報告したら内側を判定しない案にしたが、独立レビューの指摘と調整役の判断により、5.3はすべての候補に適用すると決めた。
- **Selected Approach**: armに `|` がなければarm全体を1候補として判定する。`|` があれば、arm内のすべての候補を判定し、到達しないものをそれぞれ報告する。外側の候補を報告した後も内側の候補を判定する。
- **除外行の作り方**: 候補Aの祖先のOrを根から `O1..Ok` とする。段 `j` の除外行は、`O1..O(j-1)` をAと同じ経路の候補に固定し、OjをAより前の候補に置き換え、兄弟の位置のpatternはそのまま残す。同じarmのより後ろの候補は加えない。固定しないと、`(0 | 1, false) | (_, _)` の内側 `1` の判定で後ろの `(_, _)` が行列に入り、誤って到達しないと判定する。
- **Trade-offs**: `(0, _) | (0, false | true) | (_, _)` では外側1件と内側2件の3件を報告する。`(0 | 1, x)` がarm全体で到達しない場合は2件を報告する。どれも5.3の定義上の違反である。

### Decision: 旧形式の不足variant一覧を出す条件
- **Context**: Requirement 5.2。
- **Selected Approach**: 対象がenumで、(a) どのarmの先頭も名前・`_` でない、(b) 先頭に一度も現れないvariantが1つ以上ある、(c) 先頭に現れるvariantはそれぞれpayload側で網羅されている、の3つを満たすときだけ従来の `non-exhaustive \`match\` on enum \`E\`: missing variant(s): A, B` を出し、その後ろに `; \`<反例>\` is not covered` を足す（5.2の「合わない値の例を1つ以上」を満たすため）。それ以外は反例を1つpatternの形で示す。
- **反例の書き方**: そのmoduleで書ける形にする。`_` に戻すのは、どの行にも構築子が現れなかった列だけ。構築子が現れて不完全な列（boolの `true` だけ、`u8` の255値など）では欠けた構築子を書く。直接importしていないmoduleのenumはpatternにも書けないので、常にこの「構築子が現れない列」になる。整数の反例はその列の型の値域から選ぶ。整数の完全性は値の個数を `u128` で数えて `2^bits` と比べる。
- **Rationale**: 旧programの網羅性の診断は旧文言を先頭にそのまま含む。変化は互換比較の「期待される差」として明記する。

### Decision: 網羅性の誤りがあっても所有・参照を検査する
- **Context**: Requirement 5.4・6.x。現行は診断のあるmatchの `MatchSite` を記録せず、診断のある関数の所有検査を飛ばす。
- **Selected Approach**: 型・束縛の検査が通れば `MatchSite` を記録する。Coverageの診断は種類で分けて別リスト `MatchTable.coverage_diagnostics` に貯め、flowの所有検査の後で本流へ合流する。flowの関数スキップは本流の診断だけを見るので、Coverageの診断だけの関数は検査される。評価計画とC出力は従来どおり診断0件のprogramだけで作る。

### Decision: 汎用関数の宣言時に無効になったpatternを具体化へ持ち越す
- **Context**: 2.10・6.4・2.14。宣言時に `Box<T>` の位置の `0` を拒否しても、`T = i32` の具体化で再検査するとpatternが解決され、別の診断（非網羅など）が出る。
- **Selected Approach**: 既存の `invalid_match_scrutinees` と同じ経路で `invalid_match_patterns`（pattern全体のSpan）を渡し、具体化の検査はその位置を解決失敗として扱って診断を出さず、Coverageも抑止する。

### Decision: 互換比較の対象を一覧で固定する
- **Context**: 7.3。「byte単位で同一」を検証可能な範囲にする。
- **Selected Approach**: `tests/match_patterns/compat.ps1` が、file fixture（両profile、support module込み）、文書例、Rust testに埋め込まれた受理sourceを開始版で一覧化してhashとともに保存する。開始版で受理された入力はbyte一致、拒否された入力は一覧に明記した「期待される変化」だけを許す。

### Decision: 実行matrixは新suiteにし、既存のtagged-unions oracleは変えない
- **Context**: Requirement 7.3・7.4。
- **Selected Approach**: `tests/match_patterns/` に `matrix.cyt`・`support.cyt`・`driver.c`・`cases.csv`・`run_matrix.ps1`（`-SuiteDirectory $PSScriptRoot` を渡す既存runnerのwrapper）を置く。既存の `tests/tagged_unions` の44ケースはそのまま回帰検証に使う。
- **Rationale**: 既存oracleの件数定数と58基準の構成（基準ID・matrix_cases・document_examples）を書き換えずに済み、互換の証拠が汚れない。`coverage.json` で変えるのは、改名・置換したtest関数を指す `checks` の参照だけである。

### Decision: 失敗した位置の束縛は候補間の型比較から除く
- **Context**: 2.14。`F::A(x) | E::B(x)` を `E` に対して検査すると、失敗した候補の `x` はUnknownになり、`E::B(x)` の `x: i32` と比べると3.2の型不一致が派生する。
- **Selected Approach**: 失敗した位置の下の束縛は「未確定」とし、名前集合と重複の検査には含め、型の比較からは除く。

### Decision: `let`・仮引数のpatternは形を見て未対応と診断する
- **Context**: 2.13。Boundary Contextは `let` と関数仮引数のpatternを対象外とし、対象外の形は未対応として診断する。
- **Selected Approach**: `src/parser.rs` が、`let [mut]` の後・分割宣言の要素位置・仮引数名の位置で、patternの開始と分かる形（`(` の入れ子、`_` 以外の識別子の直後の `::`・`.`・`(`・`|`、整数・`-`・`true`・`false`）を見つけたら、汎用の構文エラーより先に未対応のpatternとして1件診断する。

## Synthesis Outcomes
- **Generalization**: 「対象の型」「payloadの型」「タプル要素の型」を区別せず、位置の型に対してpatternを検査する1つの再帰関数にまとめる。対象の検査（Requirement 1）だけが位置の型の許可集合を狭める。網羅性・到達性も「行列と問い合わせ行」の1つのusefulness関数で、全体の網羅（問い合わせ `_`）と各候補の到達を両方扱う。
- **Build vs. Adopt**: Cargo依存を追加しない方針（steering）に従い、usefulnessは自前で書く。アルゴリズムは Maranget, "Warnings for pattern matching"（JFP 2007）の有用性判定と反例構成に従う。rustc の `rustc_pattern_analysis` と同じ考え方だが、依存は取らない。
- **Simplification**: 決定木・guard用のarm属性・候補用のC flagは作らない。guardは構文の予約（`if` を診断）と、「armを検査してから行列へ加える」処理順だけで将来に備える。

## Risks & Mitigations
- 候補ごとの到達判定はarm数×候補数のusefulness呼び出しになる。`u16` の全65536値を列挙するようなmatchでは二乗に近い時間がかかりうる — 整数は値で行を分けて特殊化し、`u8` の全256値の列挙を単体テストで時間込みで確かめる。それ以上は既知の制約として記録する。
- 比較式の整数定数の型で `-Werror` の警告が出る可能性 — 既存の整数定数の出力規則を使い、`u8`〜`u64`・`i8`〜`i64` の最小値・最大値を32構成のmatrixで確かめる。
- 到達しないarmの診断が本体の検査後に出るため、複数診断の順序が変わる — 単独違反の入力は1件なので影響しない。順序を固定している既存テストがあれば実装時に更新する。
- 旧programの生成Cが変わる — `compat.ps1` の対象一覧で開始版の生成Cを保存し、変更後にbyte比較する。条件の項が1つのときは括弧を付けず、temp要求はanchor→対象→束縛の順を保つ。
- 判定のCが無効なpayloadを読む・停止する — 生成Cの条件文字列を構造検査（tagの比較がpayloadの読み取りより左、`?:` の枝の中だけで束縛を読む、関数呼び出しとtrap helperがない）し、freestandingでtrap handlerが呼ばれないことをmatrixで確かめる。

## References
- [要件](requirements.md)、[工程進行の委任](workflow-delegation.md)
- [tagged-unions 設計](../tagged-unions/design.md) — MatchSite・MatchPlan・C表現の前提
- L. Maranget, "Warnings for pattern matching", Journal of Functional Programming 17(3), 2007 — usefulness と反例構成
- [WG14 N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf) 6.5.13–6.5.15 — `&&`・`||`・条件演算子の評価順と、評価されないオペランド
