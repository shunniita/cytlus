# Design Document

## Overview

`defer`を予約語にし、`defer`に続く式文・文の位置の`if`・blockを`Statement::Defer`として受理する。意味解析はdeferした処理をdefer文の位置で解析し、中の`return`・`defer`と、後のshadowingによる束縛のずれを診断する。codegenは、deferした処理をdefer文の位置で1回だけCの行へ描画し（評価計画の台帳への記録も1回）、その行をblockごとのframeへ積んで、各脱出点（blockの終わり、`return`）へ逆順に貼る。`goto`も`break`・`continue`もないので、ある脱出点で到達しているdeferは字句の位置だけで決まり、実行時のflagは要らない。

### Goals

- 1つの脱出点で、到達したdeferを内側のblockから順に、各blockの中では逆順に1回ずつ実行する。
- `return`では戻り値を先に評価し、deferの後でその値を返す。
- deferを含まない入力の生成Cを変えない。

### Non-Goals

`errdefer`、`break`・`continue`、関数単位のdefer、defer文の時点での引数の保存、move型・参照（`OWN-DEFER-MOVE`）。

## Boundary Commitments

### This Spec Owns

- `defer`の予約語化、`Statement::Defer`の構文と診断（中の`return`・`defer`、後のshadowing）。
- deferした処理を各脱出点へ複製する生成規則と、戻り値の一時領域の名前。
- 検証の入口（診断、生成Cの形、16構成の実行）と文書。

### Out of Boundary

評価順序の規則、停止の入口の本文、外部Cの呼び出し規約、forのscope、module-reachabilityの起点と辺、予約語の診断の文言（既存のparserの「expected a … name」をそのまま使う）。

### Allowed Dependencies

`token.rs`の予約語表、`parser.rs`の文の解析、`semantic.rs`の`analyze_statements`と`ScopeStack`、`semantic/returns.rs`の`block_always_returns`、`semantic/evaluation.rs`の文の計画、`cnames.rs`の式・宣言の収集と内部名の割当て、`codegen.rs`の`generate_statement`・`emit_block_body`・`generate_initializer`・`c_declarator`。新crateは追加しない。

### Revalidation Triggers

`break`・`continue`・`goto`相当の脱出の追加（到達の静的な判定が崩れる）、shadowingのC写像の変更、`return`の生成の変更、`PlanLedger`の検査や一時変数の宣言位置の変更（描画した行を複数の位置に貼る前提が崩れる）は、本specの検証を再実行する。

## Architecture

### Existing Architecture Analysis

- 文は`Statement`（`Let`・`Return`・`While`・`For`・`Expression`）で、`if`と代入は式。単独のblock文はない。blockは関数本体、`if`・`else`の枝、`while`・`for`の本体だけに現れる。
- `Statement`を走査する箇所は、`semantic.rs`の`analyze_statements`、`semantic/returns.rs`、`semantic/evaluation.rs`の`EvaluationPlanner::statement`と`body_expressions`の中の`statement`（module-reachabilityの`KeepSet::compute`が直接使う）、`cnames.rs`の`collect_statement_expressions`（関数ごとの一時変数）と`collect_block_declarations`、`codegen.rs`の`generate_statement`。新しいvariantはRustの網羅性検査で全箇所に現れる。
- 局所変数は名前を変えずにCの名前になり（予約名との衝突だけ改名）、内側のscopeのshadowingはCのblock scopeへそのまま写る。関数と同名の局所変数も同じ名前で出る（`const i32 g = 5;`が関数`g`を隠す）。
- `codegen/sequencing.rs`の`PlanLedger`は、各評価計画がちょうど1回描画されたことを検査する。2回目の描画は`record`で、未描画は生成の最後の`assert_kept_rendered`で止まる（release buildでも有効）。したがって、deferした処理を描画し直して複製することはできない。
- `return`は必ず式を伴う（`parse_return_statement`）。値のない`return;`はなく、`Unit`の関数は`return`を書けない（値を返す`return`は診断される）。`return`の配列literalは値用のstorageを持ち（`semantic.rs`の`check_returned_value`と`cnames.rs`のtemp）、値の描画（`expression_in(…, CExprContext::Value)`）でそのtempを使う。
- 既存の生成は`return`より後の文もそのまま（到達しないCとして）出す。
- `while`は`while (1) { if (!(cond)) { break; } … }`へ変換される。このCの`break`は本体より前にあるので、その反復で到達したdeferはない。forは本体を`{ }`で包んだ後に更新を出す。

```mermaid
flowchart LR
    Token[token.rs defer] --> Parser[parser.rs Statement::Defer]
    Parser --> Semantic[semantic.rs 解析・禁止・shadowing]
    Semantic --> Plans[evaluation.rs・cnames.rs 計画と名前]
    Plans --> Codegen[codegen.rs DeferFrames]
    Codegen --> C[各脱出点への複製]
```

## File Structure Plan

| Component | Files | Responsibility |
|---|---|---|
| DeferSyntax | `src/token.rs`、`src/ast.rs`、`src/parser.rs` | 予約語、`Statement::Defer { token, body: DeferBody }`、`DeferBody::{Statement(Box<Statement>), Block(BlockStatement)}`、解析と構文の診断 |
| DeferSemantics | `src/semantic.rs`、`src/semantic/returns.rs`、`src/semantic/evaluation.rs` | deferした処理の型検査、中の`return`・`defer`の診断、shadowingの診断、returnの解析、評価計画 |
| DeferNames | `src/cnames.rs` | deferした処理の式と宣言の収集、戻り値の一時領域の名前の割当て |
| DeferCodegen | `src/codegen.rs` | blockごとのdeferのframe、blockの終わりと`return`への複製 |
| ContractTests | 新規`tests/defer_statements.rs` | 診断、生成Cの形、deferを含まない入力の不変 |
| DeferMatrix | 新規`tests/defer/`（`defer.cyt`・`harness.c`・`record.c`・`cases.csv`・`run_matrix.ps1`） | 16構成の実行の順序・回数・停止 |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`、README 2本、steering、検証記録 | 利用手順 |

## Components and Interfaces

### DeferSyntax

```rust
pub enum DeferBody { Statement(Box<Statement>), Block(BlockStatement) }
// Statement::Defer { token: Token, body: DeferBody }
```

- `lookup_ident`に`"defer" => TokenType::Defer`を加える。予約語を宣言の名前に使った入力は、既存のparserの「expected a … name, found `defer`」が名前の位置に1件出す（要件1.5）。
- `parse_statement`で`TokenType::Defer`なら`parse_defer_statement`。次のtokenが`{`ならblock、`if`なら文の`if`（`parse_if_statement`）、`let`・`while`・`for`・`return`・`defer`・`;`・`}`・EOFなら`defer`の直後のtokenの位置に構文の診断（要件1.6）、それ以外は`;`で終わる式文（`parse_expression_statement`）。
- 中の`return`・`defer`はparserでは拒否せず、意味解析で診断する（入れ子の位置に関係なく1か所で判定し、件数を1件に保つため）。`return`は既存の`parse_return_statement`のまま式を伴う。

### DeferSemantics

- `analyze_statements`の`Statement::Defer`: `DeferBody::Statement`は現在のscopeのまま`analyze_statements`へ、`DeferBody::Block`は`analyze_block`へ渡す。名前はdefer文の位置のscopeで解決される（要件1.7・1.8）。
- 禁止の検査: deferした処理（内側のdeferした処理を含む全体）を走査し、各`Statement::Return`の`token`と、各内側の`Statement::Defer`の`token`の位置に診断を1件ずつ出す（要件1.3・1.4）。`analyze_statements`は、deferした処理の中（defer文の解析中であることを`BodyOutputs`の深さで持つ）の`Statement::Return`では`check_returned_value`を呼ばず、値を型付けするだけにする。期待は、`Unit`の関数では`Expectation::Statement`、それ以外では`Expectation::Value(戻り値型)`（`Statement`で型付けすると、`return [1, 2];`に型注釈のない配列literalの診断が重なるため）。これで`defer { return 1; }`・`defer { return [1, 2]; }`は禁止の1件になる。
- shadowingの検査（要件1.9）: `ScopeStack`と並ぶ`DeferShadowFrames`（scopeごとの名前の集合のstack）を持つ。defer文を解析した後、その処理の中の識別子のうち、defer文より前に宣言された局所変数・仮引数へ解決したものと、修飾せずに呼び出した関数の名前を、現在のscopeのframeへ加える。以後の`let`（forの初期化の`let`を含む）の名前が、現在と外側のどのframeに含まれていても、その名前の位置に診断を1件出す。scopeを抜けるときにframeを捨てる。例外は2つ: 修飾した呼び出し（`util.cleanup()`）は局所変数に隠されないので記録しない。deferした処理の中の`let`は照合しない（deferした処理はCで独立したblockになり、先のdeferの複製へ届かない）。
- `returns.rs`: `Statement::Defer`は戻る経路に数えない（中に`return`は書けない）。
- `evaluation.rs`: `EvaluationPlanner::statement`はdeferした処理の文を通常の文と同じく計画する。`body_expressions`の`statement`もdeferした処理の式を返す。後者により、module-reachabilityの`KeepSet::compute`がdeferした処理の呼び出しを数え、呼び出し先だけが使うhelperと停止の入口も既存の選択へ流れる（要件4.2）。deferに専用の停止の入口は作らない。

### DeferNames

- `collect_statement_expressions`（関数ごとの一時変数）と`collect_block_declarations`（block scopeの名前）にdeferした処理を含める。
- 戻り値を持つ関数の中に、到達したdeferがある`return`が1つでもあれば、その関数に`cytlus_return`系の内部名を1つ割り当てる（既存の内部名と同じく`cytlus_`の接頭辞で、利用者の名前と衝突しない）。

### DeferCodegen

```rust
/// defer文の位置でindent 0から1回描画した行。貼る位置のindentを先頭に足して出す。
struct RenderedDefer { lines: Vec<String> }
struct DeferFrame { reached: Vec<RenderedDefer> }
// CodeGenerator に defer_frames: Vec<DeferFrame> を持たせる
```

- `emit_block_body`の入口でframeを積み、文を順に生成する。
- `Statement::Defer`: 出力先を一時的に差し替え、indentを0にして、deferした処理を1回描画する（`DeferBody::Statement`なら`generate_statement`、`DeferBody::Block`なら`{`・`emit_block_body`・`}`）。得た行を現在のframeの`reached`へ加え、その位置には何も出さない（要件2.1）。評価計画の台帳への記録はこの1回だけになる。
- 貼り付け: 行を、貼る位置のindentに相対のindentを足して出す。同じ行を何度貼っても計画は描画し直さないので、台帳の「ちょうど1回」の検査を保つ。一時変数は関数の先頭で宣言され、行の中のコンマ式で使う直前に代入されるので、複数の位置に貼っても成り立つ。
- blockの終わり: `reached`を逆順に貼ってからframeを捨てる（要件2.2・2.6）。ただし最後の文が`return`のblockでは貼らない（その`return`がこのframeの行を貼り終えていて、到達しない終わりへの複製は生成Cを読みにくくするだけのため）。それ以外は、blockが常にreturnする場合も貼る（既存の生成が`return`の後の文を出すのと同じく、到達しないCになるだけ）。これにより、`return`の後に書いて到達しないdefer（最後の文がdeferになる）も少なくとも1回貼られ、そのtempが未使用にならない（要件2.5は実行の規則で、到達しないCは実行されない）。
- `return`: すべてのframeの`reached`が空なら従来どおり。そうでなければ`{ T cytlus_return = <値>; <貼り付け>; return cytlus_return; }`。`<値>`は`expression_in(value, CExprContext::AssignmentValue)`の結果で、従来の`return`と同じ値の描画を通るので配列literalの値用storageもそのまま使う。`CExprContext::Value`はコンマ式を括弧で囲まないので、宣言の初期化子に置くとコンマ以降が別の宣言子になる。`AssignmentValue`はコンマ式だけを括弧で囲む（検査付き演算や評価順序を固定した式がコンマ式になる）。宣言は`c_declarator`で、`const`を付けない。貼るのは最も内側のframeから外側へ、各frameは逆順（要件2.3・2.4）。`Unit`の関数に`return`はないので、その形は要らない。
- deferした処理の描画で積むframeは、`DeferBody::Block`の`emit_block_body`の分だけで、`DeferBody::Statement`では積まない（文の`if`の枝は自分のblockで積む）。どのframeにもdeferは書けないので常に空で、中の`return`もない（誤りの入力はCを出力しない）。
- 停止の入口と外部Cの非復帰は既存の生成のままで、その後の脱出点へ到達しないので、deferも実行されない（要件3.1〜3.4）。hostedとfreestandingは同じ描画を通る（要件4.3）。

生成Cの例（`fn f() -> i32 { defer a(); if (c()) { defer b(); return g(); } return 0; }`）:

```c
i32 f(void) {
    if (c()) {
        {
            i32 cytlus_return = g();
            b();
            a();
            return cytlus_return;
        }
    }
    {
        i32 cytlus_return = 0;
        a();
        return cytlus_return;
    }
}
```

## Requirements Traceability

| Requirement | Components |
|---|---|
| 1.1、1.2、1.5、1.6 | DeferSyntax |
| 1.3、1.4、1.7、1.8、1.9 | DeferSemantics |
| 2.1–2.7 | DeferCodegen |
| 2.8 | DeferSemantics（評価計画）、DeferCodegen（1回の描画と貼り付け） |
| 3.1–3.4 | DeferCodegen（停止の生成は既存のまま） |
| 4.1 | DeferSyntax、DeferCodegen（deferがなければ従来の描画） |
| 4.2 | DeferNames |
| 4.3 | DeferCodegen |
| 5.1–5.5 | UsageAndEvidence |
| 6.1 | ContractTests |
| 6.2–6.5 | DeferMatrix |
| 6.6 | ContractTests、既存のsnapshot・E2E |
| 6.7 | UsageAndEvidence |

## Error Handling

診断は3種を加える: deferの中の`return`（`return`の位置）、deferの中の`defer`（内側の`defer`の位置）、deferした処理が参照する名前の後からの宣言（後の宣言の名前の位置）。どれも1件で、Cを出力しない。構文の誤り（要件1.6）は既存のparserの回復に従う。

## Testing Strategy

- **診断（6.1）**: 値を返す関数と`Unit`の関数の`defer { return 1; }`（どちらも禁止の1件だけ）、`defer if (c) { return 1; }`、`defer { defer f(); }`と`defer { defer { return 1; } }`（内側の`defer`と`return`の各1件）、`let defer = 1;`・`fn defer()`・fieldと仮引数の`defer`、`defer;`・`defer let x = 1;`・`defer while …`、`defer record(x); let x = 2;`（同じblock）と入れ子のblockでの後の宣言と関数名の後の宣言、defer内の`let`と同名の外の変数（誤りにならない）。位置・件数・C不出力。
- **生成Cの形**: 複数のdeferの逆順、`return`の一時領域、評価計画を持つdeferした処理（`defer record2(one(), one());`）を複数の`return`へ貼っても計画の台帳が通ること、`return`の後の到達しないdefer、`return [1, 2];`、検査付き演算の`return x + 1;`の関数が`-Wall -Wextra -Werror`でcompileできること、`import`したmoduleの関数をdeferだけから呼ぶとき、その関数が生成Cに残ること、deferを含まない入力のsnapshotの不変。
- **実行（6.2–6.5）**: `tests/defer/`の各関数が`record`で処理の順を出す。同じblockの3つのdefer、入れ子のblock、`if`・`else`の枝、`while`・`for`の反復（forは更新より前）、`return`の経路（戻り値の評価をdeferが変えないこと）、到達しないdefer、defer文の後の変数の変更、deferより前と中のtrap（前のdeferの出力が残り、後が出ない）、外部Cの非復帰（harnessの`c_stop`が印を出して`exit`）。hostedとfreestanding（handlerの印1行）を16構成で、`-Wall -Wextra -Werror -pedantic-errors`。runnerは`tests/array_bounds/run_matrix.ps1`の形（case数の定数、件数の照合、hostedの`SIGABRT`の印）に従う。
- **互換（6.6）**: 既存のsnapshot 120件の不変、E2Eの不変。
- **回帰（6.7）**: 標準検証14段、module・freestanding・repr(C)・reachabilityのlane、fmt・clippy・cccc。

## Security Considerations

後始末の書き忘れを減らす。停止の経路では後始末を行わない（巻き戻しをしない）ことを文書に明記する。
