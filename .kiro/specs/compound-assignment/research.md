# Research & Design Decisions: compound-assignment

---
**Purpose**: 複合代入文（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）の導入に向けた字句解析・構文解析・AST表現・意味解析・評価計画・評価順序・Cコード生成の技術的調査と設計判断の記録。

**Usage**:
- ディスカバリフェーズにおける調査活動と検証結果を記録する。
- `design.md` に収まりきらないトレードオフや実機プローブ結果を文書化する。
- レビューア指摘事項（全12項目）に対するコード検証結果と設計根拠を提供する。
---

## Summary
- **Feature**: `compound-assignment`
- **Discovery Scope**: Extension（既存コンパイラに対する機能拡張・軽度ディスカバリ）
- **Key Findings**:
  1. **字句解析と汎用型の両立**: 現行の `src/lexer.rs` において `>>=` は `TokenType::Shr`（`>>`）と `TokenType::Assign`（`=`）の2トークンとして字句解析される。汎用型構文 `let x: Maybe<Maybe<i32>>= Maybe::None();` は `src/parser/generic_types.rs:74-96` の `expect_type_close` による `TokenType::Shr` の2分割処理に依存しており、新トークン `TokenType::ShrEq` を字句解析器に導入すると汎用型閉じが破壊され要件 6.1 に違反する。字句解析器（`TokenType`）を変更せず、構文解析器で「二項演算子と代入 `=` が空白なしで隣接（`span.end == next.span.start`）」している場合のみ複合代入として認識する方式が最も安全で既存互換性が完全である。
  2. **AST表現と添字1回評価**: `place op= e` を構文レベルで単純脱糖（`place = place op e`）すると、左辺の場所式 `place`（特に配列添字式 `arr[i]` やその境界検査）が左辺と右辺で2重評価され、副作用の多重発生や余分な境界検査を招く（要件 4.3 違反）。そのため専用の AST ノード `Expression::CompoundAssign` を導入し、意味解析およびコード生成において代入先の場所評価・ポインタ固定を1回だけ実行する。
  3. **評価検証器（Evaluation Validators）との整合**: `src/semantic/evaluation.rs:1440` の `validate_completeness_with` および `1808` 行目のアサーションは、アクセスチェーンが代入場所であるかを `Expression::Assign` または `ReferenceArgument` でのみ判定している。`CompoundAssign` をこれらの判定アームに追加し、`visited_assignments`（161, 674行目）に訪問を記録しなければ、内部アサーションでパニックする。また演算自体の停止・非終了可能性を判定する `intrinsic_sensitive`（266行目）では、算術計画または浮動小数除算計画の有無を返す必要がある。
  4. **意味解析順序と診断整合**: `src/semantic/typing.rs` における型付け順序は、`type_assign`（3809-3821行目）の順序を厳格に踏襲し、(1) 左辺の場所型付け → (2) `str` 添字/長さ検査（`cx.strings.index_at` は型付け時に充填される）→ (3) `check_place_update` による可変性検証、の順に行う。また二項演算診断では `type_infix`（1920-1940行目）に従い、左右両オペランドを型付けして `kind.accepts(ty)` が false となる各オペランドをすべて報告し（例: `bool` への `b += true` では `+ does not accept bool` を左右両方で報告）、定数ゼロ除算を型不一致より先行させ、メッセージ中の演算子は基底演算子（`%` 等）を用いる。さらに `type_assign`（3836行目）に倣い、場所が可変（`place_is_mutable`）な場合にのみ `AssignmentCandidate` を登録する。左辺が非場所として拒否された場合も右辺の型付けを継続する（要件 1.5）。
  5. **Cコード生成と一時変数の供給源**: 旧値を退避する一時変数（`t0`）は、`src/cnames.rs:266-312` の `binary_sites` により、検査付き整数演算・ビット演算・浮動小数除算（`FloatOp::Div`）の各計画が登録されたサイトに対して自動的に割り当てられる（`temp_at(site)`）。アンカー付き場所では `Infix` 再利用形式 `(*t1) = (t0 = (*t1), helper(t0, rhs))` を一貫して採用する。浮動小数 `+ - *` は trap せず、右辺とのエイリアスも `src/semantic/references.rs` で禁止されているため退避用一時変数 `t0` は不要であるが、丸め精度を保証するため通常二項演算と同様に浮動小数ヘルパー（`cytlus_float_add_f32` 等）を呼び出す（`x = cytlus_float_add_f32(x, 0x800000p-23f);`, `(*t1) = cytlus_float_mul_f32((*t1), rhs);`）。アンカー生成は `IndexAccess` のみに適用され、フィールド（`c.value`）や `&mut` 引数はポインタ prefix を持たず直接描画される。

---

## Research Log

### 1. 字句解析およびトークン定義の調査（汎用型・空白・優先度との競合）
- **Context**: 複合代入演算子（特に `>>=`）を導入する際、汎用型の入れ子（`>>=`）や既存の二項演算子、比較演算子との競合が発生しないか確認する（Constraint 1, 要件 6.1）。
- **Sources Consulted**:
  - `src/token.rs:54-128`（`TokenType` の全定義）
  - `src/lexer.rs:240-266, 616-635`（`>` / `<` / `&` 等の字句解析と既存テスト）
  - `src/parser/generic_types.rs:74-96`（`expect_type_close` による型閉じ分割ロジック）
  - `src/parser.rs:1524-1577`（`parse_infix` の Pratt 構文解析ディスパッチ）
- **Findings**:
  - 現行の `src/token.rs` には複合代入トークン（`PlusEq` 等）は存在しない。
  - `src/lexer.rs:617-635` のテストが示す通り、現行では `a<<=b` は `[Ident("a"), Shl, Assign, Ident("b")]`、`a>>=b` は `[Ident("a"), Shr, Assign, Ident("b")]` として出力される。
  - `src/parser/generic_types.rs:74-96` では、型引数の閉じ括弧 `>` の位置で `peek_token` が `TokenType::Shr` のとき、1文字目の `>` を消費し、2文字目の `>` を `self.pending_token` に格納して分割する。また `TokenType::GtEq`（`>=`）の場合も同様に `>` と `=` に分割する。
  - もし仮に `src/lexer.rs` に `TokenType::ShrEq`（`>>=`）を導入した場合、`expect_type_close` は `TokenType::ShrEq` を認識できず `expected >, found >>=` エラーとなり、`let x: Maybe<Maybe<i32>>= ...` のような合法な既存コードが破壊される。また `pending_token` は現在1スロット（`Option<Token>`）しかないため、`>>=` を3分割（`>` + `>` + `=`）するにはパーサーの先読み構造の大幅な改修が必要となる。
  - 演算子優先度と結合関係:
    - 複合代入判定を `parse_infix` 内の基底演算子の位置で行う場合、基底演算子の結合優先度で右辺がパースされる。
    - 例えば `a + b *= c` は、`+` の右辺パース中に `b` に続く `*=` が `Precedence::Product > Precedence::Sum` により先に結合し、`a + (b *= c)` とパースされる。この式が型付けされると、`b *= c` は `Unit` 型を返すため、`+` のオペランド型検査により `` `+` does not accept `Unit` `` が診断される。
    - 逆に `a * b += c` は、`*` の右辺パース中に `Precedence::Sum < Precedence::Product` により `a * b` が確定した後に `+=` が現れるため、左辺が `(a * b)` となる。この式が型付けされると、`(a * b)` は場所ではないため ``invalid left-hand side of assignment`` が診断される。
    - 現行コンパイラではこれらの記述はすべて `expected an expression, found =` であり、既存の正当なプログラムには一切影響を与えない。
  - 括弧付きの場所:
    - `src/parser.rs:1486-1509` の `TokenType::LParen` 処理では、カンマを含まない括弧式 `(x)` は `Expression::Identifier("x")` へと透過的に unwrap される。そのため `(x) += 1` は通常の代入 `(x) = v` と同様に正当な場所として受理される（要件 2.8）。
- **Implications**:
  - `TokenType` および `src/lexer.rs` には手を加えない。
  - 構文解析器（Pratt Parser の `parse_infix`）において、演算子トークンと直後の `Assign`（`=`）トークンが「空白なしで隣接（`cur_token.span.end == peek_token.span.start`）」している場合に複合代入として解釈する。

#### 実機プローブ結果一覧（現行コンパイラでの動作検証）

| プローブ対象コード | 現行コンパイラの出力・診断 | 理由・動作解析 |
|---|---|---|
| `enum Maybe<T> { Some(T), None() } let x: Maybe<Maybe<i32>>= Maybe::None();` | **コンパイル成功**（エラーなし） | `>>=` が `Shr` + `Assign` として字句解析され、`expect_type_close` が `Shr` を2つの `>` に正しく分割したため。 |
| `a >>= 1` | `error: expected an expression, found =` | `>>` が二項演算子として解釈され、右辺式を要求する位置に `=` が現れたため。 |
| `a >> = 1` | `error: expected an expression, found =` | `>>` と `=` の間に空白がある。`>>` の右辺式要求で `=` に遭遇したため。 |
| `a < <= b` | `error: expected an expression, found <=` | `<` の右辺式要求で `<=` に遭遇したため。 |
| `x ==y` | **コンパイル成功**（C出力: `x == y`） | `==` は単一トークン `TokenType::Eq` として解釈される。空白の有無に影響されない。 |
| `x !=y` | **コンパイル成功**（C出力: `x != y`） | `!=` は単一トークン `TokenType::NotEq` として解釈される。 |
| `x <= y` | **コンパイル成功**（C出力: `x <= y`） | `<=` は単一トークン `TokenType::LtEq` として解釈される。 |
| `fn f(x: &mut i32) { }` | **コンパイル成功**（C出力: `void f(i32 *x)`） | `&` と `mut` が別トークンとして型構文で認識される。 |
| `a & =b` | `error: expected an expression, found =` | `&` の右辺式要求で `=` に遭遇したため。 |

---

### 2. AST表現と添字式の1回評価（Desugaring vs Dedicated Node）
- **Context**: `place op= e;` のAST表現において、`Expression::Assign` の再利用（脱糖）と新規ASTノード導入の得失を比較し、要件 4.3（添字式・境界検査の1回評価保証）の達成手段を確定する（Constraint 2）。
- **Sources Consulted**:
  - `src/ast.rs:537-544, 625`（`Expression::Assign` の定義および `span()` の実装）
  - `src/semantic/evaluation.rs:661-706`（代入式における `EvaluationPlan::AssignmentPlace` の構築）
  - `src/codegen/sequencing.rs:305-384`（`render_assignment` および `render_place_access`）
- **Findings**:
  - もし AST 構築時に `place op= e` を `place = place op e` に脱糖した場合、`place` の構文木が2箇所に現れる。例えば `a[idx()] += 1` は `a[idx()] = a[idx()] + 1` となり、意味解析やコード生成で特段の共通部分式除去を行わない限り、添字式 `idx()` は2回評価され、実行時境界検査 `cytlus_index_i64` も2回出力される（現行 `a[i] = a[i] + f()` のC生成プローブで境界検査が2回出力されることを確認済み）。
  - これは「添字式の評価および添字の境界検査をちょうど1回だけ実行し、右辺の評価時や演算結果の書き込み時に添字式を再評価したり重複した境界検査を実行したりしないコードを出力する」という要件 4.3 に明確に違反する。
  - 新規ASTノード `Expression::CompoundAssign { token: Token, operator: String, left: Box<Expression>, right: Box<Expression> }` を導入することで、構文上の意図が保たれ、意味解析フェーズで左辺の場所・右辺の値・二項演算計画を単一のコンテキストとして追跡できる。
- **Implications**:
  - 純粋な脱糖方式を退け、専用ノード `Expression::CompoundAssign` を導入する。
  - `Expression::CompoundAssign` は `Expression::Assign` と同様に `Unit` 型の式として扱い、式文や C形式 `for` ループの更新節で直接評価可能にしつつ、値位置に置かれた場合は外側のコンテキストに応じた適切な診断を出力する（要件 1.3 改定に適合）。

---

### 3. 評価検証器（Evaluation Validators）および計画登録の調査
- **Context**: `src/semantic/evaluation.rs` 内で実行される内部アサーションと整合性を調査し、設計不備によるパニックを防止する（Reviewer Blocker 1 & Major 4 & Minor 12）。
- **Sources Consulted**:
  - `src/semantic/evaluation.rs:264-295`（`intrinsic_sensitive`）
  - `src/semantic/evaluation.rs:541-708`（`Planner::expression`）
  - `src/semantic/evaluation.rs:1013-1065`（`walk_body` 内のローカル関数 `expression`）
  - `src/semantic/evaluation.rs:1438-1460`（`validate_completeness_with`）
  - `src/semantic/evaluation.rs:1803-1825`（計画検証ループ）
  - `src/semantic/evaluation.rs:161, 674`（`visited_assignments`）
  - `src/codegen/sequencing.rs:312`（`record_plan_if_present`）
- **Findings**:
  1. `evaluation.rs:1440` では、アクセスチェーンが代入場所であるかを以下のように判定している：
     ```rust
     let place = expressions.iter().any(|expression| match expression {
         Expression::Assign { left, .. } => left.span() == site,
         Expression::ReferenceArgument { place, .. } => place.span() == site,
         _ => false,
     });
     ```
     ここに `Expression::CompoundAssign { left, .. } => left.span() == site` を追加しないと、`s.v[g()] += 1` などのアクセスチェーンが読み取りチェーンと見なされ、存在しない `ReadAccess` 計画を要求してアサーションエラーとなる。
  2. `evaluation.rs:1808` では代入場所計画を検証する際、以下のアサーションが存在する：
     ```rust
     let Expression::Assign { left, .. } = expression else {
         panic!("place plan requires an assignment")
     };
     ```
     ここを `Expression::Assign { left, .. } | Expression::CompoundAssign { left, .. }` に拡張しなければ直ちにパニックする。
  3. `evaluation.rs:161` では `assert_eq!(planner.visited_assignments.len(), model.evaluation_candidates.assignments.len())` が検証される。`Planner::expression`（541行目）の代入処理（661行目）で `self.visited_assignments.push(site)` を行っているため、`CompoundAssign` も同一のアームで処理して訪問を記録する必要がある。
  4. `evaluation.rs:266` の `intrinsic_sensitive` は、演算自体の停止・非終了可能性を返す。`CompoundAssign` は checked 整数演算またはゼロ除算トラップのある浮動小数除算を行うため、`model.arithmetic_plan_at(expression.span()).is_some() || model.float_plan_at(expression.span()).is_some_and(|plan| plan.op == FloatOp::Div)` を返す必要がある。
  5. `src/codegen/sequencing.rs:312` において、`render_assignment` は `self.record_plan_if_present(site, EvaluationPlanKind::AssignmentPlace);` を呼び出している。`render_compound_assignment` でもこれを呼び出さなければ、コード生成完了時の `plan_ledger.assert_all_rendered` で未描画エラーとなる。

---

### 4. 意味解析順序と診断整合の調査
- **Context**: `type_assign` および `type_infix` の正確な実行順序と診断メッセージを特定する（Reviewer Blocker 2 & Minor 7）。
- **Sources Consulted**:
  - `src/semantic/typing.rs:1805-2015`（`type_infix`）
  - `src/semantic/typing.rs:2101-2135`（`report_shift_count`, `report_zero_divisor`）
  - `src/semantic/typing.rs:3782-3863`（`type_assign`）
  - `src/semantic/typing.rs:3870-3909`（`check_place_update`）
- **Findings**:
  1. `type_assign` の順序:
     - 3794行目: `assignment_place(left)` で場所妥当性を検証。非場所なら報告しつつ右辺を型付けして回復。
     - 3809行目: `operand_type(left, None, cx)` で左辺を型付け。この走査により `cx.strings.index_at(left.span())` が充填される。
     - 3813行目: `cx.strings.index_at` / `cx.strings.is_length` を検査。
     - 3821行目: `check_place_update`（3870行目）で可変性を検査（左辺型付けが完了している前提で動作）。
     - 左辺型付けの前に `str` 検査を行うと `cx.strings.index_at` が空のため `s[0] += 1` が誤って通過してしまう。
  2. `type_infix` の診断順序:
     - 1936行目: `report_zero_divisor` による定数ゼロ除算/剰余検査（`division by zero` / `remainder by zero`）。
     - 1940行目: `left_type != right_type` による型不一致検査（``expected `...`, found `...` ``）。
     - ゼロ除算検査が型不一致検査より先行するため、`x = x / 0u8` は `division by zero` のみを報告する。
  3. 診断メッセージ中の演算子名:
     - 非受理型の診断 `` `...` does not accept `...` `` は基底二項演算子名（`%` 等）を用いる。
  4. 左辺拒否時の回復:
     - 左辺が場所でない、あるいは不変である場合でも、要件 1.5 に従い右辺式の型付けを実行して診断を継続する。

---

### 5. Cコード生成形状・一時変数供給・アンカー選択の調査
- **Context**: Cコード生成における一時変数の割り当て元、アンカー選択、および代表的 C 形状を確定する（Reviewer Major 5 & Minor 9）。
- **Sources Consulted**:
  - `src/cnames.rs:266-312`（`binary_sites` による一時変数の割り当て）
  - `src/codegen.rs:1455-1489`（`Infix` のヘルパーおよび一時変数レンダリング）
  - `src/codegen/sequencing.rs:305-384`（`render_place_access` のアンカーレンダリング）
  - `src/semantic/typing.rs:3915-3970`（`place_anchors`）
- **Findings**:
  1. 一時変数の供給源:
     - `src/cnames.rs:266-291` では、`checked_operation_sites`、`bitwise_operation_sites`、および `float_operation_sites`（`FloatOp::Div` のみ）から `binary_sites` を収集し、それぞれに対して `cytlus_tempN` を関数スコープに割り当てている（305-313行目）。
     - `CompoundAssign` のサイトに `ArithmeticPlan`、`BitwisePlan`、または `FloatPlan(Div)` を登録することで、既存の `binary_sites` 機構により自動的に退避用一時変数 `self.temp_at(site)` が供給される。
     - 浮動小数の `+ - *` は trap せず（C11 標準の IEEE 754 動作）、`binary_sites` にも登録されないため一時変数は割り当てられない。また `src/semantic/references.rs` により右辺が代入先を可変借用することは事前に拒否されているため、退避なしで安全に直接演算できる。
  2. アンカー選択（`place_anchors`）:
     - `src/semantic/typing.rs:3956` の通り、アンカーが設定されるのは境界検査または sensitive な式を含む `IndexAccess` ステージのみである。
     - 単純なフィールドアクセス（`c.value`）や単純ローカル変数（`x`）にはアンカー（ポインタ prefix）は一切生成されない。
     - `&mut` 引数はルートとして `(*dest)` と描画される。
     - したがって複合代入は単一代入 `=` と全く同一のアンカー選択メカニズムを使用する。

---

## Architecture Pattern Evaluation

| 方式案 | 概要 | 長所 | リスク・欠点 | 採否 |
|---|---|---|---|---|
| **案1: 字句解析器で新トークン追加 + AST脱糖** | `TokenType::PlusEq` 等の10トークンを追加し、構文解析時に `place = place op e` へ脱糖する。 | ASTノードが増えない。 | 1. 汎用型閉じ括弧 `>>=` の分割処理が破綻し要件 6.1 に違反。<br/>2. 添字式・境界検査が2重評価され要件 4.3 に違反。 | **不採用** |
| **案2: 字句解析器変更なし + AST脱糖** | 字句解析器はそのまま、構文解析で隣接判定して `place = place op e` に脱糖する。 | トークン互換性は保たれる。 | 左辺場所の2重評価（副作用の多重発生・重複境界検査）が残り要件 4.3 に違反する。 | **不採用** |
| **案3: 字句解析器変更なし + 専用ASTノード + ポインタ固定C生成（採用）** | `TokenType` は変更せず構文解析器で隣接判定。専用ASTノード `Expression::CompoundAssign` を導入し、C生成で代入先場所を1回だけ一時ポインタに固定して演算・格納する。 | 1. 既存プログラムとトークン列の完全互換。<br/>2. 汎用型 `>>=` の解析に一切干渉しない。<br/>3. 添字式と境界検査の1回評価を厳格に保証。<br/>4. C生成で `EO-POLICY` を完全順守。 | 評価検証器（`evaluation.rs`）の全バリデータに正しく登録する必要がある（本設計で完全網羅）。 | **採用** |

---

## Design Decisions

### Decision 1: 字句解析器（`TokenType`）を変更せず、構文解析器でトークン隣接を判定する
- **Context**: `+=`, `-=`, ..., `>>=` などの複合代入演算子をどう字句・構文解析するか。特に `>>=` は汎用型の閉じ括弧（`let x: Maybe<Maybe<i32>>= ...`）と同一の字面を持つ。
- **Selected Approach**: `TokenType` および `src/lexer.rs` は一切変更せず、構文解析器（`src/parser.rs`）の Pratt パーサー（`parse_infix`）において、演算子トークンの直後に `=` トークンが「空白なしで隣接（`cur_token.span.end == peek_token.span.start`）」している場合のみ複合代入として認識する。
- **Rationale**:
  - `src/parser/generic_types.rs` の `expect_type_close` による `>>` 分割ロジックを100%保護できる。
  - C/Rust/Go 等の言語仕様と同様、`+ =` や `>> =` のように演算子と `=` の間に空白がある場合は複合代入として認めず、従来通りの構文エラー（`expected an expression, found =`）を出力するため、言語の整合性とエラー診断の明瞭性が保たれる。
  - 演算子優先度により、`a + b *= c` は `a + (b *= c)`（診断: `` `+` does not accept `Unit` ``）、`a * b += c` は `(a * b) += c`（診断: `invalid left-hand side of assignment`）としてパースされる。

### Decision 2: 脱糖（Desugaring）を退け、専用ASTノード `Expression::CompoundAssign` を導入する
- **Context**: 複合代入をコンパイラ内部でどう表現するか。
- **Selected Approach**: ASTに専用のノード `Expression::CompoundAssign` を追加する。
- **Rationale**:
  - 脱糖では `a[idx()] += 1` において `idx()` の評価と境界検査が左辺と右辺で2重に行われてしまい、要件 4.3 に明確に違反する。
  - 専用ノードを持つことで、代入先の「1回評価・場所固定」と「値の二項演算」を意味解析・コード生成の両フェーズで分離・制御できる。
  - `Expression::CompoundAssign` は `Unit` 型の式として扱われ、値位置に置かれた場合は外側の式に応じて通常の代入と同様の診断（例: 変数初期値では `expected a value, found \`Unit\``、二項演算オペランドでは `` `+` does not accept `Unit` ``）が出力される（要件 1.3 改定に整合）。

### Decision 3: `AssignmentPlace` / 一時ポインタ変数による代入先場所の1回固定と `EO-POLICY` 順序保証
- **Context**: 配列添字や構造体フィールドを含む複合代入において、場所の1回評価と記述順（左から右）の評価順序をC言語上でどう表現するか。
- **Selected Approach**: `src/codegen/sequencing.rs:336` の `render_place_access`（`EvaluationPlan::AssignmentPlace`）を再利用し、境界検査を伴う `IndexAccess` ステージのアドレスを一時ポインタ変数（`cytlus_tempN = &place`）に1回だけ固定する。旧値読み出し用の変数（`cytlus_tempM`）は `binary_sites` より供給され、`Infix` 再利用形式 `(*t1) = (t0 = (*t1), helper(t0, rhs))` によりカンマ代入式内で (1) 場所固定（prefix）→ (2) 旧値退避 → (3) 右辺評価 → (4) 検査付き演算・浮動小数ヘルパー呼出 → (5) 書き込み の順序を厳格に出力する（浮動小数 `+ - *` は退避不要で直接ヘルパー呼出）。
- **Rationale**:
  - 添字式・境界検査の評価が最初の1回で完結し、要件 4.3 が保証される。
  - `render_compound_assignment` 内で `record_plan_if_present(site, AssignmentPlace)` を呼び出すことで、コード生成の台帳検査（`plan_ledger.assert_all_rendered`）も完全に通過する。

---

## Risks & Mitigations

1. **リスク**: `evaluation.rs` 内の各種アサーション（`validate_completeness_with` 等）でのパニック。
   - **緩和策**: `evaluation.rs:1440` および `1808` の判定アームに `CompoundAssign` を追加し、`visited_assignments` への登録を網羅することで完全に整合させる。
2. **リスク**: `str` 添字への複合代入が誤って受理される懸念。
   - **緩和策**: `type_compound_assign` の処理順序を `type_assign` と完全一致させ、左辺型付けの直後に `cx.strings.index_at` を検査する。
3. **リスク**: 既存プログラムに対するリグレッション。
   - **緩和策**: `tests/compound_assignment/compat.ps1`（開始コミット `ddfefb2`）によりバイト完全一致を機械的に検証する。

---

## References
- `.kiro/specs/compound-assignment/requirements.md`（改定済み要件仕様書）
- `.kiro/specs/loop-control/design.md`（先行実装の設計書構成参考）
- `.kiro/steering/tech.md`（言語意味論・Cターゲット制約）
- `.kiro/steering/evaluation-order-review.md`（`EO-POLICY`, `EO-ASSIGN-ORDER`）
- `tests/loop_control/compat.ps1`（互換性検証スクリプトのベース）
