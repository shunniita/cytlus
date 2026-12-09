# Design Document: let-else

## Overview

`let P = e else { block };` を、既存のパターン `let`（`Statement::PatternLet`）と `match` の部品を組み合わせて実装する。新しい解析器や新しい網羅性判定は作らない。

- 構文: `parse_pattern_let_statement` の右辺の後ろに `else` ブロックを受け付け、新しい文 `Statement::LetElse` を作る。
- 型検査: `check_let_pattern` を「束縛の仮宣言・型付け」と「束縛の確定・反駁性判定」の2段に分け、その間で `else` ブロックを解析する。反駁性の判定だけを逆にする。
- 抜ける判定: `returns.rs` の構文規則を、`break` と `continue` も数える形で再利用する。
- 所有権: `moves/flow.rs` で `else` ブロックを入口状態の複製から解析し、続きは入口状態に束縛を足して進める。
- C生成: `PatternLet` と同じ一時変数と束縛代入を使い、その間に `if (!(cond)) { … }` を挟む。

let-else を含まないプログラムでは、どの段の出力も変えない（要件5.1）。`PatternLet` の経路は、関数を分けても同じ順序で同じ処理を呼ぶ。

## Architecture

```mermaid
flowchart LR
  P[parser.rs<br/>parse_pattern_let_statement] -->|Statement::LetElse| S[semantic.rs<br/>analyze_statements]
  S -->|begin_let_pattern| PT[patterns.rs]
  S -->|analyze_block else| S
  S -->|finish_let_pattern Else| PT
  S -->|block_always_leaves| R[returns.rs]
  S --> F[moves/flow.rs]
  S --> EV[evaluation.rs<br/>subject temp]
  EV --> CG[codegen.rs<br/>emit_pattern_let]
  CG --> TU[codegen/tagged_unions.rs<br/>pattern_let_condition]
```

## Components

### AST (`src/ast.rs`)

`Statement` に1つ variant を足す。

```rust
LetElse {
    token: Token,              // `let`
    pattern: Pattern,
    value_type: Option<TypeSyntax>,
    value: Expression,
    else_token: Token,         // `else`
    alternative: BlockStatement,
}
```

`PatternLet` に `Option<BlockStatement>` を足す案は採らない。`PatternLet` を分解する既存の箇所がすべて `else` の有無を気にすることになり、反駁不能を前提にした処理（`check_irrefutable_coverage`）に誤って流れ込む危険がある。別 variant にすると、網羅的な `match` はコンパイルエラーで漏れを知らせる。

### Parser (`src/parser.rs`)

- `parse_pattern_let_statement`（:1103）: 右辺を `parse_expression(Lowest)`（:1118）で読んだ後、次のトークンが `else` なら読み進める。`{` でなければ、`expect_peek(LBrace, "`{` after `else`")` と同じ形の診断を1件出す（`else if` を含む。要件1.3）。`{` ならブロックを読む。ブロックは `if` の分岐と同じブロック解析関数で読む（:1808 付近の `else` 処理が呼んでいる関数をそのまま使う）。その後、既存の `expect_peek(Semicolon, "`;` after the let statement")` を通して `Statement::LetElse` を返す。`else` がなければ今までどおり `PatternLet` を返す。
- `parse_let_statement`（:1134、:1160 の右辺の後）と `parse_tuple_let_statement`（:1173、:1198 の前）: 文の位置から呼ばれたとき（`parse_statement_let` 経由）だけ、次のトークンが `else` なら、`else` の位置に `` `let`-`else` requires a refutable pattern `` を1件出す。`else` を読み、`{` が続けばブロックを読み捨てる。その後は既存の `;` の検査に進み、元の `Let` / `TupleLet` を返す。束縛を残すので、後続の文で名前が未定義になる二次診断は出ない（要件1.5）。`else` の後が `{` でなければ、既存の `;` の検査がもう1件出す。要件1.5 は `else { … };` の形だけを対象にしている。
  - 文の位置かどうかは `parse_let_statement` に引数 `in_statement: bool` を足して渡す。`parse_statement_let`（:1010-1039）は `true`、C形式 `for` の初期化節（:1266）は `false` を渡す。`false` のときは `else` を見ないので、今と同じ `` expected `;` after the let statement, found `else` `` になる（要件1.6）。`parse_tuple_let_statement` は文の位置からしか呼ばれないので、引数は足さない。
- `if` 式の `else` は、右辺の `parse_expression` が先に読み取る。続いて `else` があれば let-else のものになる（要件1.4）。新しい処理は要らない。
- `let mut PATTERN` は、今と同じく parser.rs:2091-2122 でパターンの位置で止まる。`else` まで進まない。
- `defer` は `let` を受け付けない（:988-1003）ので、変更しない。`defer { … }` ブロックの中の文は `parse_statement` を通るので、let-else も構文としては通る。意味の検査は要件3.6 を参照。

診断文（要件5.3 で文書化する）:

| 条件 | 位置 | 文 |
|---|---|---|
| 平坦な名前の `let` / `let mut` / タプル `let` に `else` | `else` | `` `let`-`else` requires a refutable pattern `` |
| `else` の後が `{` でない | そのトークン | `` expected `{` after `else`, found … ``（`expect_peek` の既存の書式） |
| `else` ブロックの後の `;` がない | そのトークン | 既存の `` expected `;` after the let statement, found … `` |

### 型検査 (`src/semantic/patterns.rs`, `src/semantic.rs`)

`check_let_pattern`（patterns.rs:842-995）を2つに分ける。

```rust
pub(crate) struct PendingLetPattern<'p> {
    token_span: Span,
    span: Span,                         // pattern.span()
    invalid_at_declaration: bool,
    pattern_ok: bool,                   // 手順4の直後に計算する
    declared_ty: ResolvedType,
    resolved_pattern: Option<ResolvedPattern>,
    pre_declared: Vec<(&'p str, Option<BindingId>)>,
    representatives: Vec<&'p Identifier>,
    representative_names: HashSet<&'p str>,
    types: HashMap<&'p str, ResolvedType>,
}

pub(crate) enum LetPatternKind { Plain, Else }

pub(crate) fn begin_let_pattern<'p>(token, pattern: &'p Pattern, value_type, value, cx) -> PendingLetPattern<'p>;
pub(crate) fn finish_let_pattern(pending: PendingLetPattern<'_>, kind: LetPatternKind, cx);
```

- `begin_let_pattern` は今の手順1〜4（:849-921）を行う。続けて、今の :967-969（`invalid_at_declaration` なら `cx.diagnostics.truncate(diagnostics_before)`）をここで行う。`pattern_ok` も `cx.diagnostics.len() == diagnostics_before && resolved_pattern.is_some()` でここで求める。どちらも前に移すのは、間で解析する `else` ブロックの診断を消したり数えたりしないためである（要件2.6）。手順5は診断を出さない（`declarations.register`、`record_used_type`、`complete_binding`、`invalidate_binding` のどれも診断を積まない）。だから `Plain` では、前に移しても結果は変わらない。
- `finish_let_pattern` は今の手順5以降（:923-994）を行う。手順5（束縛の `complete_binding` / `invalidate_binding`）は、今と同じく必ず最初に行う。その後、`invalid_at_declaration` なら切り詰めはせずに返し、`!pattern_ok` なら `invalid_patterns` に入れて返す。手順5を飛ばすと束縛が `Initializing` のまま残る。違いは手順6だけである。
  - `Plain`: 今と同じく `check_irrefutable_coverage(span, &declared_ty, &arm, "`let` binding", cx)`。
  - `Else`: `coverage.rs` に足す `pattern_is_irrefutable(subject, arm, cx) -> bool` を呼ぶ。`check_irrefutable_coverage` と同じ `analyze_coverage` を、診断を出さずに呼ぶだけの関数である（`subject_type.contains_unknown()` のときは `false`）。真なら、パターンの位置に `` irrefutable pattern in `let`-`else`: the `else` block can never run `` を1件出し、`invalid_patterns` に入れて返す（要件2.2）。この診断は `let` の反駁性の診断と同じく `cx.matches.coverage_diagnostics` に積むので、他の診断との順序も同じ規則になる。偽なら `cx.matches.record_let_pattern(token_span, arm)` で記録する。キーは文の `let` トークンなので、`PatternLet` と衝突しない。`|` の到達不能な選択肢（`coverage.unreachable`）は、パターン `let` と同じく報告しない（要件2.1）。
- `check_let_pattern` は `finish_let_pattern(begin_let_pattern(..), Plain, cx)` の1行になる。呼び出し元（semantic.rs:3621）は変えない。

`analyze_statements`（semantic.rs:3569）の `LetElse` の腕:

```rust
Statement::LetElse { token, pattern, value_type, value, else_token, alternative } => {
    let pending = patterns::begin_let_pattern(token, pattern, value_type.as_ref(), value,
        &mut context(scopes, globals, names, out));
    analyze_block(alternative, scopes, globals, names, return_type, out);
    if !returns::block_always_leaves(alternative) {
        out.diagnostics.push(Diagnostic::new(
            "the `else` block of `let`-`else` must end with `return`, `break`, or `continue`",
            else_token.span));
    }
    patterns::finish_let_pattern(pending, LetPatternKind::Else, &mut context(scopes, globals, names, out));
}
```

- `begin` が束縛を `Initializing` で現在のスコープに宣言するので、右辺と `else` ブロックの中で束縛名を使うと、パターン `let` の右辺と同じ診断になる（要件2.4）。外側に同名の変数があっても、その変数は見えない。
- `else` ブロックは `analyze_block` で新しいスコープと defer フレームの中で解析する（要件3.5）。`break` と `continue` は既存の `loop_depth` と defer の検査をそのまま受ける（要件3.3, 3.6）。`return` は `return_type` で検査される（要件3.4）。
- パターンや右辺に誤りがあっても、`else` ブロックの解析と抜ける判定は行う（要件2.6）。誤ったパターンの束縛は `finish` が今と同じく `invalidate_binding` するので、後続の文での二次診断は今のパターン `let` と同じ抑え方になる。
- `PendingLetPattern` は `pattern` から借用するだけで、`cx` は保持しない。`analyze_block` は `scopes` と `out` を可変で借りるので、`begin` と `finish` の `context(..)` はそれぞれ別に作る。

### 抜ける判定 (`src/semantic/returns.rs`)

`statement_always_returns` に「ループを抜ける文も数えるか」を渡す形にする。

```rust
pub(crate) fn block_always_returns(block) -> bool { block_leaves(block, Exits::Return) }
pub(crate) fn block_always_leaves(block) -> bool { block_leaves(block, Exits::ReturnBreakContinue) }
```

- `Break` / `Continue` は `ReturnBreakContinue` のときだけ真。
- `if` / `else` と `match` は同じモードで再帰する。`While` / `For` / `ForEach` は今と同じく偽なので、ネストしたループの中の `break` は数えない（要件3.1）。
- `LetElse` 自体は、`block_always_returns` でも `block_always_leaves` でも偽（後続へ進む経路がある）。
- `block_always_returns` の結果は変わらない（要件5.1）。

### 所有権と初期化 (`src/semantic/moves/flow.rs`)

- `check_statement_inputs`（:351）: `PatternLet`（:353）と同じ処理に加え、`alternative` の各文の入力を `Match` の腕（:421）と同じ方法で集める。
- `check_statement`（:836）: 右辺を `PatternLet`（:838）と同じく `check_expression` する。次に、`if` の腕（:880-890）と同じく `self.state` と `self.frames` の両方を複製して退避し、`check_block(alternative)` を実行してから両方を戻す。`return` / `break` / `continue` の `unwind`（:795-807）は `self.frames` から defer の項目を取り除き、`self.state` も書き換える。戻さないと、後続の文で「defer が守る値の移動」の検査（:1375）が素通りになり、関数末尾の `return` でも defer 本体が再検査されない。`check_block` の戻り値は捨てる。抜ける判定は semantic.rs で済んでいて、到達可能が返るのはそこで診断が出たときだけである。`break` / `continue` は `check_block` の中で `LoopFlowContext` に状態を積むので、ループの合流は既存のまま正しい。最後に、戻した状態に `bind_pattern_moves(&arm.bindings)` を適用して `FlowExit::Reachable` を返す。
  - 回帰テスト: `defer read(&h); let std.Option::Some(x) = o else { return 0; }; eat(h);` は、`else` のない形と同じ「defer が守る値の移動」の診断を出すこと。`arm` は `let_pattern_at(token.span)` で引く。記録がなければ（誤ったパターン）、`PatternLet` が記録なしのときと同じく束縛を積まない。
- `statement_uses`（:160）: `Match` と同じく、右辺の使用と `alternative` の文の使用を合わせる。

要件4.5 の「等価な `match` と同じ」は、右辺の移動が両方の経路で起き、束縛は一致した経路の後ろでだけ使えるという意味である。パターンに一致しない値は、`match` の `_` の腕と同じく使われずに終わる。

### その他の走査

網羅的な `match`（漏れるとコンパイルエラーになる）:

- `src/semantic/references.rs:143`、`src/semantic/evaluation.rs:447` と :969、`src/cnames.rs:1386`、:2117、:2318、`src/codegen.rs:987`、`src/semantic/returns.rs:19`。どれも `PatternLet` と同じ処理に、`alternative` の文の走査を足す。`alternative` の走査は、同じ関数が `Match` の腕の本体や `While` の本体を走査するのと同じ呼び方にする。

ワイルドカードで漏れてもコンパイルエラーにならない箇所（必ず手で足す）:

- `src/semantic/evaluation.rs:1891`: `PatternLet` の一時変数要求 `pattern_let_subject_request(token.span, model)` を `LetElse` にも出す。これがないと生成時に一時変数が見つからない。
- `src/semantic/generic_types/uses.rs:44` と :127: 型注釈 `value_type: Some(syntax)` の扱いに `LetElse` を足す。これがないと、`let P: Wrapper<i32> = … else …` の型引数が具体化されない。
- `src/semantic/evaluation.rs:471`（`statement()` の `PatternLet` 腕）: 同じく一時変数の計画を `LetElse` にも作る。`statement()` は intrinsic に敏感かどうかの `bool` を返すので、`LetElse` の腕は `self.expression(value) | self.block(alternative)` を返す（`|` は両方を必ず評価させるため）。
- `src/cnames.rs:513-519`: 文字列比較の補助関数名 `cytlus_str_eq` は、本体に文字列比較があるか、`match_sites()` の腕に文字列リテラルのパターンがあるときだけ割り当てられる。`let_patterns` は見ていない。今はパターン `let` の文字列パターンが反駁可能として拒否されるので問題にならないが、let-else では `render_match_condition` の `expect`（codegen/tagged_unions.rs:526-531）が異常終了する。`let_patterns` 全体を見てはならない。`let "a" | _ = s;` や仮引数の `(x, "a" | _)` のように、`|` の中に文字列を持つ反駁不能なパターンは今も受理され、`let_patterns` に記録されている。全体を見ると、これらのプログラムで名前が1つ増え、生成Cが変わる（要件5.1）。そこで `MatchTable`（semantic/tagged_unions.rs:144）に `let_else_sites: Vec<Span>` を足す。`finish_let_pattern` は `Else` のとき、`record_let_pattern` に加えてこの一覧へ `token_span` を積む。`BodyModel` に let-else の腕だけを返す accessor（`let_else_arms()`。`let_else_sites` の各位置を `let_pattern_at` で引く）を足し、cnames.rs の条件に `|| body.let_else_arms().any(|arm| arm.pattern.has_string_literal())` を加える。互換比較には `let "a" | _ = s;` を含む入力を1件足す。

実装の後に、`grep -rn "Statement::PatternLet" src` の全件に `LetElse` の対応があることを確かめる。

### C生成 (`src/codegen.rs`, `src/codegen/tagged_unions.rs`)

`generate_statement` の `PatternLet` の腕（codegen.rs:1039-1080）を `emit_pattern_let(token, value, alternative: Option<&BlockStatement>)` に移し、`PatternLet` は `None` で、`LetElse` は `Some(alternative)` で呼ぶ。

```c
t = <value>;                      /* 今と同じ */
if (!(<cond>)) {                  /* LetElse だけ */
    <alternative の文と defer>     /* emit_block_body */
}
const T v = <binding>; (void)v;   /* 今と同じ */
```

- `<cond>` は tagged_unions.rs に足す `pub(super) fn pattern_let_condition(&self, pattern: &ResolvedPattern, root_var: &str) -> String` で作る。`MatchPath { text: root_var, pointer: false }`（`pattern_binding_assignments` :760 と同じ）に `pattern_condition`（:514）を適用し、`render_match_condition`（:523）で文字列にする。`None` は反駁不能を意味し、型検査で拒否済みなので起きない。起きた場合は `"1"` を返す。
- ブロックの中身は `emit_block_body`（:867）で出す。`{` と `}` はこの腕が出す。最後の文が `return` / `break` / `continue` なら、`emit_block_body` は frame の defer を重ねない。外側の defer は `generate_return` と `break` / `continue` の既存の処理が出す（要件4.3）。
- 束縛は `if` の外、つまり let-else と同じCのスコープに宣言する。後続の文から見えるのはそのためである。
- 束縛のないパターン（`let Option::None() = o else { … };`）では、今の `PatternLet` と同じく `(void)t;` を出す。
- `PatternLet` の出力は変わらない。`alternative` が `None` なら、`emit_pattern_let` は今と同じ文字列を同じ順序で出す。

## Error Handling

| 要件 | 条件 | 診断 | 位置 |
|---|---|---|---|
| 1.3 | `else` の後が `{` でない | `` expected `{` after `else`, found … `` | そのトークン |
| 1.5 | 平坦な名前・`let mut`・平坦なタプルに `else` | `` `let`-`else` requires a refutable pattern `` | `else` |
| 2.2 | パターンが反駁不能 | `` irrefutable pattern in `let`-`else`: the `else` block can never run `` | パターン |
| 3.2 | `else` ブロックが抜けない | `` the `else` block of `let`-`else` must end with `return`, `break`, or `continue` `` | `else` |
| 2.1, 2.5, 3.3, 3.4, 3.6 | 既存の規則 | 既存の診断 | 既存の位置 |

## Testing Strategy

`tests/let_else.rs`（`tests/let_patterns.rs` の `rejects` と `run_c` を写す）:

- 受理と実行（gcc と clang、`-Werror=unused-label` を含む E2E のフラグ）: `Option` と `Result` の取り出し、`else { return …; }`、ループ中の `else { continue; }` と `else { break; }`、ネストしたパターン（`std.Option::Some((a, _))`）、型注釈付き、束縛のないパターン、整数リテラル・範囲・文字列・bool のパターン（文字列は、ほかに文字列比較のないプログラムで1件）、外側の `defer` と `else` ブロック内の `defer` の実行順（return と break の両方）、右辺の評価が1回であること（extern C のカウンタ）、右辺の trap が `else` より前で止まること、move 型の束縛を後続で使うこと。
- 拒否（メッセージと位置）: 上の表の4件の新しい診断。`else if`。`;` の欠落。抜けない `else` ブロックの例として、空のブロック、`if` だけで `else` のないもの、ネストしたループの中だけの `break`。ループ外の `else { break; }` が既存の診断1件だけを出すこと。`defer` の中で `else { return; }` が既存の診断1件だけを出すこと。`else` ブロック内と右辺で束縛名を使ったとき（外側に同名の変数がある場合も）。束縛の外へ出たスコープでの使用。パターンの型の誤りの後でも、`else` ブロック内の独立した誤りが報告されること。move 型の束縛を2回使うと既存の use-after-move 診断が出ること。
- `src/semantic/returns.rs` の単体テストに `block_always_leaves` を足す。
- 互換性: `tests/let_else/compat.ps1` を `tests/compound_assignment/compat.ps1` から写す。開始版と比べて、リポジトリの `.cyt` と生成した400件の C と診断が一致することを確かめる（要件5.1）。
- 文書: `tests/let_else/docs.py` を `tests/compound_assignment/docs.py` から写す。`<!-- let-else-example: name -->` の印が付いた例をすべてコンパイルし、期待する診断や終了値と照合する（要件5.3）。
