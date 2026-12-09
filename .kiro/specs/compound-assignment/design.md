# Design Document: compound-assignment

## Overview

本仕様は、Cytlus コンパイラ（`cytlusc`）において、変数の更新、カウンタの加減算、ビットマスクの蓄積などを簡潔・安全に記述するための10種類の二項複合代入文 `place op= e;`（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）を導入する技術設計を定める。

現行の Cytlus（`docs/LANGUAGE_SPEC.md`「break/continue、`++`、複合代入は未対応です」）では複合代入文が未対応であり、`x += 1;` などの記述は構文エラー `error: expected an expression, found \`=\`` となる。そのため利用者は `i = i + 1` や `arr[idx()] = arr[idx()] + 1` のように代入先を冗長に重複記述する必要があった。特に配列添字アクセスを含む更新では、代入先を複製して記述すると添字式が2重評価され、副作用の多重発生や余分な実行時境界検査の実行という深刻な問題を引き起こしていた。

本仕様は、10種類の複合代入演算子を式文および C形式 `for (init; cond; update)` ループの更新節で利用可能にする。本設計の核心は以下の点にある：
1. **既存字句解析の完全保護**: 字句解析器（`TokenType`）を変更せず、構文解析器で「演算子と `=` が空白なしで隣接している」場合のみ複合代入として認識することで、空白なしで閉じた汎用型（`let x: Maybe<Maybe<i32>>= ...`）や既存プログラムとの完全な互換性（要件 6.1）を保証する。
2. **左辺場所（Place）の1回評価保証**: 単純脱糖（`place = place op e`）を退け、専用の AST ノード `Expression::CompoundAssign` を導入する。コード生成において代入先のアドレスを一時ポインタ変数（`cytlus_tempN = &place`）に1回だけ固定することで、添字式や境界検査の重複実行を完全に排除する（要件 4.3）。
3. **二項演算意味論の同値性と評価順序**: 既存の `src/semantic/typing.rs` の `BinaryKind` 機械およびゼロ除算・シフト量定数検査を再利用し、`place = place op e;` と完全に同一の型検査規則、オーバーフローやゼロ除算の実行時停止（trap）規則、および診断メッセージを提供する。評価順序は `EO-POLICY` に従い、場所固定 → 旧値読み出し → 右辺評価 → 検査付き二項演算 → 書き込みを厳格に保証する。

### Goals

- 10種類の二項複合代入演算子（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）を式文として受理する（要件 1.1）。
- C形式 `for (init; cond; update)` ループの更新節での複合代入を受理し、反復ごとに実行する（要件 1.2）。
- 値の位置（変数束縛初期値、実引数、戻り値式、二項演算オペランド、条件式等）に複合代入が置かれた場合、同じ位置に通常の代入 `place = e` を書いた場合と同じ診断を1件出力し、Cを出力しない（要件 1.3）。
- 単一代入と同一の場所分類（可変変数、可変参照仮引数、可変フィールド・要素、括弧付き場所 `(x) += 1`）を受理し、不変変数・仮引数・非場所・`str` への代入を既存と同一の診断で拒否する（要件 2.1〜2.9）。
- `place = place op e;` と完全に同一の型規則・暗黙変換不在・停止規則・定数検査・診断メッセージを提供する（要件 3.1〜3.8）。
- `EO-POLICY` および `EO-ASSIGN-ORDER` に従い、代入先場所を1回だけ評価・固定した後に右辺式を評価し、二項演算後に書き込む（要件 4.1〜4.7）。
- 複合代入の対象を数値型（Copy型）に限定し、添字式・右辺式内の Move 型のデータフロー（移動後使用）を追跡し、`defer` と整合させる（要件 5.1〜5.4）。
- 複合代入を使用しない既存プログラムの受理判定・診断・生成Cコードをバイト単位で完全維持する（要件 6.1）。
- `-pedantic-errors` 等の厳格なCコンパイラフラグ下で警告なくコンパイルできるクリーンなC11コードを出力する（要件 6.2）。

### Non-Goals

- `TokenType` の新設および字句解析器（`src/lexer.rs`）の改修（汎用型閉じとの競合を防ぎ、完全な後方互換性を保つため）。
- 単項インクリメント・デクリメント演算子（`++`, `--`）。
- 短絡論理演算子の複合代入（`&&=`, `||=`）。
- 式の値としての複合代入（代入は常に `Unit` 型であり、値を生成しない）。
- タプルの複合代入および分割代入（`(a, b) += (1, 2)` 等）。
- ラップ演算・飽和演算の複合代入（`wrapping_+=` 等）。
- ユーザー定義の演算子オーバーロード。
- 参照仮引数自体の付け替え（ポインタ変数のリバインド）。

---

## Boundary Commitments

### This Spec Owns

- 構文解析器（`src/parser.rs`）における10種類の複合代入演算子の隣接認識および式文・`for` 更新節でのパース。
- ASTノード `Expression::CompoundAssign` の定義（`src/ast.rs`）。
- 複合代入の型付け、場所検証、定数検査、評価計画の登録（`src/semantic/typing.rs`）。
- 評価計画器およびバリデータ（`src/semantic/evaluation.rs`）における `CompoundAssign` の場所計画検証、`intrinsic_sensitive`、`visited_assignments` 記録。
- 複合代入における Move データフロー追跡（`check_guard_write` 先行実行含む）および Move 型代入の拒否（`src/semantic/moves/flow.rs`）。
- AST 走査器（`references.rs`, `returns.rs`, `cnames.rs`）における `CompoundAssign` アームの追加。
- Cコード生成（`src/codegen.rs`, `src/codegen/sequencing.rs`）における代入先場所の1回固定（`record_plan_if_present` 呼出含む）・旧値読み出し・右辺評価・検査付き演算・書き込みのカンマ式生成。
- 互換性検証スクリプト `tests/compound_assignment/compat.ps1`（開始コミット `ddfefb2`）および仕様書コード例検査 `tests/compound_assignment/docs.py`。

### Out of Boundary

- 字句解析器（`src/lexer.rs`）およびトークン定義（`src/token.rs`）の変更（変更しないことが本仕様の重要決定事項）。
- 既存の二項演算ヘルパー（`cytlus_checked_add_i32` 等）やインデックス検査関数（`cytlus_index_i64`）の内部実装変更。
- 単一代入（`Expression::Assign`）の既存動作の変更。
- ループ制御構文（`break`, `continue`）の動作変更。

### Allowed Dependencies

- `src/token.rs`: 既存の `TokenType`（`Plus`, `Minus`, `Assign` 等）および `Token`, `Span`。
- `src/ast.rs`: 既存の `Expression`, `Statement`, `Identifier`。
- `src/semantic/typing.rs`: 既存の `BinaryKind`, `assignment_place`, `check_place_update`, `report_shift_count`, `report_zero_divisor`。
- `src/semantic/evaluation.rs`: 既存の `EvaluationPlan::AssignmentPlace`, `Planner::expression`, `intrinsic_sensitive`, `validate_completeness_with`。
- `src/cnames.rs`: 既存の `binary_sites` による一時変数割り当て機構。
- `src/codegen/sequencing.rs`: 既存の `render_place_access`, `AccessRender`, `record_plan_if_present`。
- `tests/loop_control/compat.ps1`: 互換性検証スクリプトの複製元テンプレート。

### Revalidation Triggers

- `src/parser/generic_types.rs` の型閉じ構文解析（`expect_type_close`）の改修。
- `src/semantic/typing.rs` の `BinaryKind` 分類やオペランド受容規則の変更。
- `src/semantic/evaluation.rs` のバリデータ契約変更。
- `src/codegen/sequencing.rs` の `render_place_access` や `AccessRender` の契約変更。
- `EO-POLICY`（評価順序契約）の改定。

---

## Architecture

### Existing Architecture Analysis

現行コンパイラにおける関連サブシステムのアーキテクチャと課題は以下の通りである：
1. **字句解析（`src/lexer.rs`）**:
   `>>=` は `TokenType::Shr`（`>>`）と `TokenType::Assign`（`=`）の2トークンとして切り出される（`src/lexer.rs:627-634`）。型引数解析（`src/parser/generic_types.rs:74-96`）の `expect_type_close` は、`peek_token` が `TokenType::Shr` のときに1文字目の `>` を消費し、2文字目の `>` を `pending_token` に格納することで `Maybe<Maybe<i32>>=` を正しく解釈している。ここに新トークン `TokenType::ShrEq` を足すとこの機構が壊れる。
2. **構文解析（`src/parser.rs`）**:
   Pratt パーサー（`parse_expression:1386`, `parse_infix:1524`）において、二項演算子 `+` 等に遭遇すると `parse_infix` が呼ばれ、`cur_token`（`+`）を消費して右辺式をパースしようとする。代入 `=` は `Precedence::Assign`（優先度1）として `parse_infix` 内で右結合の `Expression::Assign` を構築する。
3. **評価検証器（`src/semantic/evaluation.rs`）**:
   代入の場所解析では、`validate_completeness_with`（1440行目）がアクセスチェーンを代入場所として認識するかを `Expression::Assign` または `ReferenceArgument` でのみ判定している。また1808行目では `let Expression::Assign { left, .. } = expression else { panic!("place plan requires an assignment") }` という厳格なアサーションが存在し、161行目では `visited_assignments` の完全消費が検査される。
4. **Cコード生成と一時変数管理（`src/cnames.rs`, `src/codegen/sequencing.rs`）**:
   二項演算の旧値退避一時変数は `src/cnames.rs:266-312` の `binary_sites` により、各演算計画（`ArithmeticPlan`, `BitwisePlan`, `FloatPlan(Div)`）のサイトに対して `temp_at(site)` として割り当てられる。コード生成では `render_place_access`（`src/codegen/sequencing.rs:336`）によって代入先のアドレスが一時ポインタ変数（`cytlus_tempN = &a.cytlus_items[...]`）に固定される。

### Architecture Pattern & Boundary Map

コンパイラパイプライン全体における複合代入のコンポーネント配置と境界関係を以下に示す：

```mermaid
flowchart TD
    subgraph Frontend["1. Frontend (Parsing & AST)"]
        Lexer["src/lexer.rs & src/token.rs<br/>(変更なし: op と = を独立トークンとして供給)"]
        Lexer --> Parser["src/parser.rs<br/>parse_infix: 隣接スパン判定 (op.span.end == assign.span.start)<br/>for更新節でのパース"]
        Parser --> AST["src/ast.rs<br/>Expression::CompoundAssign (新規ASTノード)"]
    end

    subgraph SemanticAnalysis["2. Semantic Analysis & Flow"]
        AST --> Typing["src/semantic/typing.rs<br/>type_compound_assign<br/>型付け順序: 場所型付け → str検査 → 可変性検査 → 二項演算検査<br/>定数ゼロ除算を型不一致より先行"]
        Typing --> EvalPlans["src/semantic/evaluation.rs<br/>EvaluationPlan::AssignmentPlace 構築<br/>intrinsic_sensitive (266行目)<br/>Planner::expression & visited_assignments (541, 661行目)<br/>validate_completeness_with (1440行目)<br/>計画検証 (1808行目)"]
        AST --> MoveFlow["src/semantic/moves/flow.rs<br/>check_compound_assignment<br/>check_guard_write 先行実行<br/>PlaceRead + Value 順序走査 / Copy型制約"]
        AST --> References["src/semantic/references.rs<br/>collect_uses:273 / separated_by_evaluation:344"]
        AST --> CNames["src/cnames.rs<br/>binary_sites:266-312 による退避用一時変数供給<br/>collect_expression_declarations:2218"]
    end

    subgraph Backend["3. Backend (Codegen & Lowering)"]
        AST --> Codegen["src/codegen.rs & src/codegen/sequencing.rs<br/>render_compound_assignment<br/>1. record_plan_if_present 呼出<br/>2. render_place_access で場所ポインタ固定 (IndexAccessのみ)<br/>3. temp_at(site) による旧値退避 (float + - * は退避不要)<br/>4. 右辺式評価<br/>5. 検査付き二項演算ヘルパー実行<br/>6. 格納 (EO-POLICY 準拠カンマ式)"]
    end
```

### Technology Stack

- **実装言語**: Rust (2024 edition, MSRV 1.85+)
- **ターゲット言語**: Standard C (C11, ISO/IEC 9899:2011)
- **ビルド・テスト環境**: `cargo`, PowerShell (`pwsh`), Python 3

---

## File Structure Plan

### Directory Structure

```text
.kiro/specs/compound-assignment/
├── requirements.md
├── spec.json
├── workflow-delegation.md
├── research.md
└── design.md
src/
├── ast.rs
├── parser.rs
├── semantic.rs
├── semantic/
│   ├── typing.rs
│   ├── evaluation.rs
│   ├── references.rs
│   ├── moves/
│   │   └── flow.rs
│   └── returns.rs
├── cnames.rs
├── codegen.rs
└── codegen/
    └── sequencing.rs
tests/
├── compound_assignment.rs       # [新規] 複合代入のユニットテスト
└── compound_assignment/
    ├── compat.ps1               # [新規] 既存互換性完全一致検証スクリプト (start: ddfefb2)
    └── docs.py                  # [新規] 仕様書コード例の抽出・コンパイル検証
```

### Modified Files

1. `src/ast.rs`:
   - `enum Expression`（537行目付近）に新規バリアント `CompoundAssign { token: Token, operator: String, left: Box<Expression>, right: Box<Expression> }` を追加。
   - `Expression::span()`（Assignアームは625行目）に `CompoundAssign` アームを追加（`Span::new(left.span().start, right.span().end)`）。
2. `src/parser.rs`:
   - `parse_infix`（1524行目）において、二項演算子トークン（`Plus`, `Minus`, `Asterisk`, `Slash`, `Percent`, `Shl`, `Shr`, `BitAnd`, `BitOr`, `BitXor`）の直後に `TokenType::Assign` が空白なしで隣接（`self.cur_token.span.end == self.peek_token.span.start`）している場合の判定を追加。
   - 隣接している場合、`Assign` トークンを消費し、`Precedence::Lowest` で右辺式をパースして `Expression::CompoundAssign` を構築。
   - 空白がある場合は複合代入と認識せず、通常の二項演算として処理（右辺の式要求で `=` に遭遇し既存と同一の構文エラーを出力）。
   - 結合優先度により `a + b *= c` は `a + (b *= c)`、`a * b += c` は `(a * b) += c` とパースされる。
   - `(x) += 1` は `src/parser.rs:1486-1509` の透過的括弧 unwrap により `Expression::Identifier("x")` としてパースされ、場所として受理される。
3. `src/semantic/typing.rs`:
   - `type_expression`（1564行目、ディスパッチ match は1695行目）に `Expression::CompoundAssign` のアームを追加し、新設関数 `type_compound_assign` を呼び出す。
   - `type_compound_assign`:
     - 順序1: `assignment_place(left)` で場所の構文妥当性を検証（失敗時は `invalid left-hand side of assignment` を報告しつつ右辺を型付けして回復）。
     - 順序2: `operand_type(left, None, cx)` で左辺を型付け（この走査により `cx.strings.index_at(left.span())` が充填される）。
     - 順序3: `cx.strings.index_at` / `cx.strings.is_length` を検査（`the bytes and length of a \`str\` cannot be assigned`）。
     - 順序4: `check_place_update`（3870行目）で可変性を検査。
     - 順序5: 左辺の型 `left_ty` が数値型（8整数型 + 2浮動小数型）であるか検査。整数限定演算子に浮動小数型が指定された場合は `` `op` does not accept `float` `` を報告。
     - 順序6: 右辺式を期待型 `Expectation::Value(&left_ty)` で型付け。左辺拒否時も右辺を型付けして診断を継続（要件 1.5）。
     - 順序7: 定数ゼロ除算/剰余（`report_zero_divisor:2125`）を検査。ゼロ除算検査を型不一致検査より先行させる（`x = x / 0u8` で `division by zero` を優先）。
     - 順序8: 左右の型一致を検査（不一致時は ``expected `left_ty`, found `right_ty` ``）。非受理型エラー時は基底演算子名（`%` 等）を使用。
     - 順序9: 定数シフト量（`report_shift_count:2101`）を検査。
     - 順序10: 演算計画（`ArithmeticPlan`, `BitwisePlan`, `FloatPlan`）および評価候補（`AssignmentCandidate`）を登録。
     - 順序11: `TypeResult::Known(ResolvedType::Unit)` を返却（値位置では外側の式に応じて適切な診断が出力される）。
4. `src/semantic/evaluation.rs`:
   - `intrinsic_sensitive`（266行目、match は292行目）: `CompoundAssign` アームを追加し、`model.arithmetic_plan_at(expression.span()).is_some() || model.float_plan_at(expression.span()).is_some_and(|plan| plan.op == FloatOp::Div)` を返す。
   - `Planner::expression`（541行目、Assign アームは661行目）: `CompoundAssign` を同一アームで処理し、代入場所の評価計画（`EvaluationPlan::AssignmentPlace`）を構築し、`self.visited_assignments.push(site)`（674行目）を呼んで訪問を記録（161行目のアサーション通過のため）。
   - `walk_body` 内のローカル関数 `expression`（1013行目、Assign アームは1060行目）: `CompoundAssign { left, right, .. }` で `expression(left, result); expression(right, result);` を実行。
   - `validate_completeness_with`（1440行目）: アクセスチェーンの代入場所判定に `Expression::CompoundAssign { left, .. } => left.span() == site` を追加。
   - 計画検証ループ（1808行目）: アサーションを `let Expression::Assign { left, .. } | Expression::CompoundAssign { left, .. } = expression else { panic!("place plan requires an assignment") }` に拡張。
5. `src/semantic/moves/flow.rs`:
   - `expression_uses`（86行目）: `CompoundAssign { left, right, .. }` で `left` を `UseMode::PlaceRead`、`right` を `UseMode::Value` として走査。
   - `check_expression_inputs`（452行目）: `left` と `right` の入力を走査。
   - `check_expression`（1227行目）: `check_compound_assignment` を呼び出し。
   - `check_compound_assignment`: `src/semantic/moves/flow.rs:1411` の `check_assignment` に倣い、まず `check_guard_write(&path, left.span())`（"`match` guard cannot change or consume the observed place"）を実行し、次に `check_place_inputs` と右辺の `check_expression(right, UseMode::Value)`、最後にプロジェクションの利用可能性検証を実行。
6. `src/semantic/references.rs`:
   - `collect_uses`（273行目）: `left` と `right` の再帰的走査を追加。
   - `separated_by_evaluation`（344行目）: `left` と `right` の順序分離判定を追加。
7. `src/semantic/returns.rs`:
   - `statement_always_returns`（20-45行目）: 式文は `Statement::Expression { .. } => false` で包括されており変更不要。
8. `src/cnames.rs`:
   - `binary_sites`（266-312行目）: `CompoundAssign` のサイトに登録された `ArithmeticPlan`, `BitwisePlan`, `FloatPlan(Div)` から自動的に退避用一時変数 `temp_at(site)` を供給。
   - `collect_expression_declarations`（2218行目）: `left` と `right` を走査。
9. `src/codegen/sequencing.rs`:
   - `render_compound_assignment` を新設：
     - `self.record_plan_if_present(site, EvaluationPlanKind::AssignmentPlace);`（312行目同様）を呼び出し、`plan_ledger` 整合性を保持。
     - `render_place_access`（336行目）で代入先場所を固定し、`AccessRender` を取得。アンカー（ポインタ prefix）は単一代入 `=` と同様に境界検査/sensitive な `IndexAccess` ステージにのみ生成され、フィールド（`c.value`）や `&mut` 引数には生成されない。
     - カンマ演算子を用いて、旧値の読み出し → 右辺式の評価 → 二項演算ヘルパー（`cytlus_checked_op` 等）呼び出し → `access.assign(...)` の順序を組み立てる。
     - 整数演算・ビット演算・浮動小数除算では `temp_at(site)` に旧値を退避してヘルパーを呼ぶ。浮動小数 `+ - *` は trap せずエイリアスもないため退避用一時変数は不要（`needs_temp = false`）であるが、IEEE-754丸めをvolatileストア経由で保証するため通常二項演算と同様に浮動小数ヘルパー（`cytlus_float_add_f32`, `cytlus_float_mul_f32` 等）を呼び出す（`x = cytlus_float_add_f32(x, rhs);`, `(*t1) = cytlus_float_mul_f32((*t1), rhs);`）。
10. `src/codegen.rs`:
    - `emit_block_body`（867行目）: ブロック末尾での defer unwind 処理（変更不要、既存利用）。
    - `generate_statement` for `Statement::For`（1135行目）: `update` 節を `generate_expression_statement` で出力（変更不要、既存利用）。
    - `render_expression_with`（1307行目、Assign アームは1596行目）: `Expression::CompoundAssign` アームを追加し、`render_compound_assignment` を呼び出す。
    - `expression_at`（1762行目）: `left` と `right` の子式探索を追加。

---

## System Flows

### 構文解析・トークン隣接判定フロー

```mermaid
sequenceDiagram
    autonumber
    actor Caller as パーサー (parse_expression)
    participant Infix as parse_infix
    participant Lexer as 字句バッファ (cur_token / peek_token)
    participant AST as ASTビルダー

    Caller->>Infix: parse_infix(left_exp) 呼出
    Infix->>Lexer: cur_token (op) と peek_token (=) を確認
    alt peek_token が Assign かつ cur.span.end == peek.span.start (隣接)
        Infix->>Lexer: next_token() で Assign を消費
        Infix->>Caller: parse_expression(Precedence::Lowest) で右辺パース
        Caller-->>Infix: right_exp
        Infix->>AST: Expression::CompoundAssign(op=, left, right) 構築
        Infix-->>Caller: Ok(Expression::CompoundAssign)
    else 空白あり (cur.span.end < peek.span.start) または peek が Assign 以外
        Infix->>Caller: 通常の二項演算として parse_expression 呼出
        Note over Caller: 次のトークン (=) が式開始でないため<br/>"expected an expression, found =" 診断出力
    end
```

### 意味解析・型付け実行順序フロー

```mermaid
flowchart TD
    Start["type_compound_assign(place, op, right)"] --> Step1["1. assignment_place(place) で場所妥当性検査"]
    Step1 -- 非場所 --> ErrPlace["invalid left-hand side of assignment 報告<br/>(右辺は型付け継続して回復)"]
    Step1 -- 場所 --> Step2["2. operand_type(place, None) で左辺型付け<br/>(cx.strings.index_at が充填される)"]
    Step2 --> Step3{"3. str の添字 / 長さ?"}
    Step3 -- Yes --> ErrStr["the bytes and length of a str cannot be assigned 報告"]
    Step3 -- No --> Step4["4. check_place_update で可変性検証<br/>(place_is_mutable を記録、不変でも診断継続)"]
    Step4 --> Step5["5. operand_type(right, Expected(left_ty)) で右辺型付け"]
    Step5 --> Step6{"6. kind.accepts を左右両オペランドで検査<br/>(type_infix 準拠)"}
    Step6 -- 不適合オペランドあり --> ErrAccept["base_op does not accept ty を該当オペランドごとに報告<br/>(例: b += true では左右両方報告)"]
    Step6 -- 全オペランド適合 --> Step7{"7. 定数ゼロ除算 / 剰余?"}
    Step7 -- Yes --> ErrZero["division by zero / remainder by zero 報告<br/>(型不一致より優先)"]
    Step7 -- No --> Step8{"8. left_ty == right_ty?"}
    Step8 -- No --> ErrMismatch["expected left_ty, found right_ty 報告"]
    Step8 -- Yes --> Step9{"9. 定数シフト量範囲外?"}
    Step9 -- Yes --> ErrShift["shift count out of range 報告"]
    Step9 -- No --> Step10["10. Plan 登録 & (if place_is_mutable) AssignmentCandidate 登録"]
    Step10 --> Success["TypeResult::Known(ResolvedType::Unit) 返却"]
```

---

## Requirements Traceability

| 要件番号 | 要件概要 | 設計上の対応箇所・コンポーネント | 適合性・検証アプローチ |
|---|---|---|---|
| **1.1** | 10種類の二項複合代入演算子の式文受理 | `src/parser.rs` (`parse_infix`), `src/ast.rs` (`CompoundAssign`) | 10種すべての複合代入式文を受理しAST構築 |
| **1.2** | C形式 `for` ループ更新節での複合代入受理 | `src/parser.rs:1283` (`parse_for`), `src/codegen.rs:1168` | 更新節で `CompoundAssign` を受理し反復末尾で実行 |
| **1.3** | 値位置での複合代入は通常代入と同じ診断を1件出力 | `src/semantic/typing.rs` (`type_compound_assign` が `Known(Unit)` 返却) | 束縛初期値では `expected a value, found Unit`、二項演算オペランドでは `+ does not accept Unit` 等を出力 |
| **1.4** | `++`, `--`, `&&=`, `\|\|=` の未対応・構文エラー拒否 | `src/parser.rs`（隣接判定対象外） | 構文解析器で弾き `expected an expression...` 等を出力 |
| **1.5** | 不正な複合代入診断後の継続解析 | `src/parser.rs` / `src/semantic/typing.rs` のエラー回復 | 左辺拒否時も右辺の型付けを継続して後続文を解析 |
| **2.1** | 可変ローカル変数の代入先受理 | `src/semantic/typing.rs` (`check_place_update`) | `BindingOrigin::Local(Mutable)` を正常受理 |
| **2.2** | 可変参照仮引数の `*` なし代入受理 | `src/semantic/typing.rs` (`check_place_update`), `src/codegen/sequencing.rs` | `ReferenceBinding(Mutable)` を受理し `(*dest)` に展開 |
| **2.3** | 可変場所のフィールド・配列要素・入れ子受理 | `src/semantic/typing.rs` (`assignment_place`, `place_anchors`) | 任意の入れ子の lvalue を受理 |
| **2.4** | 不変ローカル変数への代入拒否 | `src/semantic/typing.rs:3900` (`check_place_update`) | ``cannot assign to immutable variable `...` `` 診断 |
| **2.5** | 不変変数のフィールド/要素への代入拒否 | `src/semantic/typing.rs:3900` (`check_place_update`) | ``cannot assign to a field or element of immutable variable `...` `` 診断 |
| **2.6** | 値仮引数・不変参照仮引数への代入拒否 | `src/semantic/typing.rs:3902` (`check_place_update`) | ``cannot assign to parameter `...`; parameters are immutable`` 診断 |
| **2.7** | 仮引数のフィールド/要素への代入拒否 | `src/semantic/typing.rs:3902` (`check_place_update`) | ``cannot assign to a field or element of parameter `...`; parameters are immutable`` 診断 |
| **2.8** | 非場所の式への代入拒否（括弧付き場所 `(x) += 1` は `(x) = v` と同様に受理） | `src/semantic/typing.rs:3794` (`assignment_place`), `src/parser.rs:1486` | 括弧付き場所は透過的に unwrap して受理、非場所のみ ``invalid left-hand side of assignment`` 診断 |
| **2.9** | `str` のバイト・長さへの代入拒否 | `src/semantic/typing.rs:3813` | 左辺型付け直後に検査し ``the bytes and length of a `str` cannot be assigned`` 診断 |
| **3.1** | `place = place op e;` との意味論の完全同値性 | `src/semantic/typing.rs` (`BinaryKind`, `ArithmeticPlan`) | 全身の意味論を既存の二項演算処理系と共有 |
| **3.2** | 算術（`+=`, `-=`, `*=`, `/=`）の同型数値型限定 | `src/semantic/typing.rs` (`BinaryKind::Arithmetic.accepts`) | 8整数型 + 2浮動小数型のみ受理 |
| **3.3** | 剰余・シフト・ビットの同型整数型限定 | `src/semantic/typing.rs` (`BinaryKind::Remainder/Shift/Bitwise.accepts`) | 8整数型のみ受理、浮動小数は演算子ごと拒否 |
| **3.4** | 左右オペランドの型不一致拒否 | `src/semantic/typing.rs` | ゼロ除算検査の後に ``expected `...`, found `...` `` 診断 |
| **3.5** | 演算子が受け入れない型（bool/str等）拒否 | `src/semantic/typing.rs` | 基底演算子名を用いて `` `...` does not accept `...` `` 診断 |
| **3.6** | 右辺定数 0 の `/=`, `%=` 拒否 | `src/semantic/typing.rs:2125` (`report_zero_divisor`) | 型不一致より先行して ``division by zero`` / ``remainder by zero`` 診断 |
| **3.7** | 右辺定数シフト量範囲外の拒否 | `src/semantic/typing.rs:2101` (`report_shift_count`) | ``shift count `...` is out of range for `...` `` 診断 |
| **3.8** | タプル型オペランドの拒否 | `src/semantic/typing.rs` | 未対応または型不一致診断 |
| **4.1** | EO-POLICY: 左辺場所固定 → 右辺評価の順序 | `src/codegen/sequencing.rs` (`render_compound_assignment`) | カンマ演算子で場所アドレス固定を右辺評価に先行 |
| **4.2** | 旧値の読み出しと演算の順序 | `src/codegen/sequencing.rs` (`Infix` 再利用形式) | `(*t1) = (t0 = (*t1), helper(t0, rhs))` により場所固定後に旧値読み出し・演算・書き込みを順序付け（浮動小数 `+ - *` は退避不要で直接ヘルパー呼出） |
| **4.3** | 添字式・境界検査の1回評価保証 | `src/codegen/sequencing.rs` (`render_place_access`) | 一時ポインタ変数 `cytlus_tempN = &arr[...]` で1回解決 |
| **4.4** | 演算結果の確定済み代入先への書き込み | `src/codegen/sequencing.rs` (`(*temp_ptr) = res`) | 固定されたポインタへ書き込み |
| **4.5** | 添字・右辺評価中の実行時停止（trap）時の代入不実行 | Cコード構造（先行式での `cytlus_trap()`） | 境界外等で abort し代入先は変更されない |
| **4.6** | 二項演算 trap 時の代入不実行 | Cコード構造（`cytlus_checked_op` 内の trap） | オーバーフロー等で abort し代入先は変更されない |
| **4.7** | 部分式完了前の後続処理・書込抑止 | C言語カンマ演算子の厳格な順序保証 | 先行式の完了がC標準規格により保証される |
| **5.1** | 複合代入の対象を数値型（Copy型）に限定 | `src/semantic/typing.rs` (`type_compound_assign`) | Move型の複合代入を型付けで拒否 |
| **5.2** | 添字・右辺内の Move データフロー追跡 | `src/semantic/moves/flow.rs` (`expression_uses`, `check_guard_write`) | `check_guard_write` を先行し、左から右へ走査して移動後使用を検知 |
| **5.3** | ブロック正常脱出時の defer LIFO 実行 | `src/codegen.rs:867` (`emit_block_body`) | 既存の defer unwind 機構が正常に動作 |
| **5.4** | 複合代入 trap 時の後続 defer 実行抑止 | ランタイム停止セマンティクス | `abort()` によりプロセス終了、後続 defer 不実行 |
| **6.1** | 複合代入を使わない既存プログラムの完全一致 | 全体設計（`TokenType` 不変・純粋拡張） | `tests/compound_assignment/compat.ps1` でバイト完全一致検証 |
| **6.2** | 厳格なCコンパイラ警告フリーC11出力 | `src/codegen/sequencing.rs` | `-pedantic-errors`, `-Wall`, `-Wextra` 下で警告ゼロ |
| **6.3** | 利用者向け言語仕様書・文書の整合 | `docs/LANGUAGE_SPEC.md` | `tests/compound_assignment/docs.py` でコード例を自動検証 |

---

## Components and Interfaces

### 1. Syntax & Parsing (`src/ast.rs`, `src/parser.rs`)

#### トークン定義および字句解析方針（TokenType を変更しない）
- `src/token.rs` の `TokenType` には複合代入トークン（`PlusEq` 等）を**新設しない**。
- `src/lexer.rs` の字句解析ロジックは**一切変更しない**。
- 理由: `a >>= 1` は `[Ident("a"), Shr, Assign, Int(1)]` として字句解析される。これにより、汎用型の入れ子 `let x: Maybe<Maybe<i32>>= ...` において `src/parser/generic_types.rs:74-96` の `expect_type_close` が `TokenType::Shr` を2つの `>` に正常に分割できる（要件 6.1 の完全維持）。

#### AST ノード定義 (`src/ast.rs`)
`src/ast.rs` の `enum Expression`（537行目付近）に以下を新設する：

```rust
    /// 複合代入式 (`x += 1`, `arr[i] <<= 2`)
    CompoundAssign {
        /// 演算子トークン（先頭演算子の位置を保持）
        token: Token,
        /// 複合代入演算子文字列 (`"+="`, `"-="`, `"<<="` 等)
        operator: String,
        /// 代入先の場所
        left: Box<Expression>,
        /// 右辺式
        right: Box<Expression>,
    },
```

`Expression::span()`（Assignアームは625行目）に以下のアームを追加する：
```rust
    Expression::CompoundAssign { left, right, .. } => {
        Span::new(left.span().start, right.span().end)
    }
```

#### 構文解析器 (`src/parser.rs`)
Pratt パーサーの `parse_infix`（`src/parser.rs:1524`）において、演算子トークン（`Plus`, `Minus`, `Asterisk`, `Slash`, `Percent`, `Shl`, `Shr`, `BitAnd`, `BitOr`, `BitXor`）を処理する際、直後のトークンとの隣接検査を行う：

```rust
    // src/parser.rs:1565 付近
    TokenType::Plus
    | TokenType::Minus
    | TokenType::Asterisk
    | TokenType::Slash
    | TokenType::Percent
    | TokenType::Shl
    | TokenType::Shr
    | TokenType::BitAnd
    | TokenType::BitOr
    | TokenType::BitXor => {
        let token = self.cur_token.clone();
        let op_str = self.cur_token.literal.clone();
        
        // 直後が '=' かつ空白なし（スパンが完全隣接）なら複合代入
        if self.peek_token_is(&TokenType::Assign)
            && self.cur_token.span.end == self.peek_token.span.start
        {
            self.next_token(); // '=' を消費
            let compound_op = format!("{op_str}=");
            let compound_token = Token {
                token_type: token.token_type.clone(),
                literal: compound_op.clone(),
                span: Span::new(token.span.start, self.cur_token.span.end),
            };
            // 代入は右結合・低優先度で右辺式をパース
            let right = self.parse_expression(Precedence::Lowest)?;
            return Ok(Expression::CompoundAssign {
                token: compound_token,
                operator: compound_op,
                left: Box::new(left),
                right: Box::new(right),
            });
        }

        // 空白がある、または '=' 以外なら通常の二項演算
        let precedence = self.cur_precedence();
        self.next_token();
        let right = self.parse_expression(precedence)?;
        Ok(Expression::Infix {
            token,
            left: Box::new(left),
            operator: op_str,
            right: Box::new(right),
        })
    }
```

- **結合優先度と診断**:
  - `a + b *= c`: `+` の右辺パース中に `Precedence::Product > Precedence::Sum` により `b *= c` が先に結合し、`a + (b *= c)` とパースされる。型付け時に `+` が `Unit` オペランドを受け取って `` `+` does not accept `Unit` `` を診断する。
  - `a * b += c`: `Precedence::Sum < Precedence::Product` により `a * b` が確定した後に `+=` が現れ、`(a * b) += c` とパースされる。型付け時に `(a * b)` が場所でないため `invalid left-hand side of assignment` を診断する。
  - これらの動作はテストでピン留めする。
- **括弧付き場所**:
  - `src/parser.rs:1486-1509` の透過的括弧 unwrap により、`(x) += 1` は `Expression::Identifier("x")` として左辺に渡され、通常の代入 `(x) = v` と同様に正当な場所として受理される。非場所を括弧で囲んだ `(1 + 2) += 1` は `Infix` となり拒否される（要件 2.8）。

---

### 2. Typing & Semantic Analysis (`src/semantic/typing.rs`)

#### 正確な型付け実行順序 (`type_compound_assign`)
`type_assign`（`src/semantic/typing.rs:3782-3830`）の順序を厳格にコピーして実行する：
1. **場所構文検証**: `assignment_place(left)` で場所の形を判定。非場所なら `invalid left-hand side of assignment` を `left.span()` に報告しつつ、右辺の式を型付けして回復（要件 1.5）。
2. **左辺の型付け**: `let Some(left_ty) = operand_type(left, None, cx) else { return TypeResult::Poisoned; };` を実行。**この走査により `cx.strings.index_at(left.span())` が充填される。**
3. **`str` の代入禁止検査**: `if cx.strings.index_at(left.span()).is_some() || cx.strings.is_length(left.span())` により、``the bytes and length of a `str` cannot be assigned`` を `left.span()` に報告。
4. **可変性検査**: `let place_is_mutable = check_place_update(root, part, left.span(), PlaceUpdate::Assignment, cx)` を実行（左辺の型付け完了を前提とする）。不変ならエラー報告（ただし後続の型付け・診断は継続）。
5. **右辺式の型付け**: `let right_ty = operand_type(right, Some(&left_ty), cx);` を実行。左辺が非場所・不変・型エラー等で拒否された場合でも右辺を型付けして診断を継続（要件 1.5）。
6. **オペランド受理検査 (`type_infix:1920-1931` 準拠)**:
   - `for (operand, ty) in [(left, &left_ty), (right, &right_ty)]` で `kind.accepts(ty)` を検査。
   - 不適合な型に対して基底演算子名（`%` 等）で `` `{base_op}` does not accept `{name}` `` を各 `operand.span()` に報告（`b += true` 等の非数値型では左右両方のエラーが2件出力され、`place = place op e` と完全一致）。いずれか拒否された場合は `TypeResult::Poisoned`。
7. **定数ゼロ除算/剰余検査**: `report_zero_divisor(kind, base_op, right, cx)`（2125行目）を実行。**型不一致検査より先行させる**（`x = x / 0u8` で `division by zero` を優先出力）。
8. **型一致検査**: `left_ty != right_ty` の場合、``expected `{expected}`, found `{found}` `` を `operator_span` に報告。
9. **定数シフト量検査**: `report_shift_count`（2101行目）を実行。
10. **計画登録**:
    - 整数演算: `cx.arithmetic.record(site, ArithmeticPlan { op: checked_op_of(base_op), ty: left_ty.clone() })`
    - ビット演算: `cx.arithmetic.record_bitwise(site, BitwisePlan { op: bitwise_op_of(base_op), width, signed })`
    - 浮動小数演算: `cx.arithmetic.record_float(site, FloatPlan { op: float_op_of(base_op), width })`
    - 代入場所候補登録（`typing.rs:3836` 準拠）: `if place_is_mutable` の場合のみ `cx.evaluation.assignments.push((site, AssignmentCandidate { place: TypedOperand { span: left.span(), ty: left_ty }, value: right.span() }))` を実行。
11. **戻り値**: `TypeResult::Known(ResolvedType::Unit)` を返却。
    - 値位置に置かれた場合は、外側の式（束縛初期値や `if` 条件式なら `expected a value, found Unit`、二項演算なら `` `+` does not accept `Unit` ``）が通常代入と全く同一の診断を出力する（要件 1.3）。

---

### 3. Move Flow & Ownership (`src/semantic/moves/flow.rs`)

#### `check_guard_write` 先行とオペランド走査順序
`check_compound_assignment` は `src/semantic/moves/flow.rs:1411` の `check_assignment` の全分岐を完全に踏襲する：

```rust
    fn check_compound_assignment(&mut self, left: &Expression, right: &Expression) -> Option<()> {
        let path = self.inputs.references.place_path(left)?;
        // 1. match guard による観測場所への書込を防止
        if self.check_guard_write(&path, left.span()) {
            self.check_place_inputs(left)?;
            return self.check_expression(right, UseMode::Value);
        }
        // 2. 単純変数 (projections が空)
        if path.projections.is_empty() {
            self.check_expression(left, UseMode::PlaceRead)?;
            self.check_expression(right, UseMode::Value)?;
            return Some(());
        }
        // 3. プロジェクション (配列要素・フィールド)
        let before = self.place_is_available(left)?;
        self.check_expression(left, UseMode::PlaceRead)?;
        self.check_expression(right, UseMode::Value)?;
        if before && !self.place_is_available(left)? {
            self.report_moved(left)?;
        }
        Some(())
    }
```

- `check_guard_write` を最初に走らせることで、`match` ガード内での複合代入に対して `` `match` guard cannot change or consume the observed place `` 診断を出力する。
- 左辺の添字式（`arr[idx()]`）および右辺式内の Move 型のデータフローを追跡し、移動後使用を検知する（要件 5.2）。
- 数値型限定であるため、代入先の値自体の移動は発生しない。

---

### 4. Evaluation Plans & AST Walkers (`src/semantic/evaluation.rs`, `src/semantic/references.rs`, `src/cnames.rs`)

#### 評価計画器およびバリデータの実装 (`src/semantic/evaluation.rs`)
1. **`intrinsic_sensitive`（266行目、match は292行目）**:
   ```rust
   Expression::CompoundAssign { .. } => {
       model.arithmetic_plan_at(expression.span()).is_some()
           || model
               .float_plan_at(expression.span())
               .is_some_and(|plan| plan.op == FloatOp::Div)
   }
   ```
   checked 算術演算およびゼロ除算トラップのある浮動小数除算は停止（trap）しうるため、対応する計画が存在する場合に `true` を返す。
2. **`Planner::expression`（541行目、Assign アームは661行目）**:
   `Expression::CompoundAssign { left, right: value, .. }` を `Expression::Assign` と同一アームで処理する：
   - `self.access(left, false)` により代入場所の sensitive 判定とインデックス収集を行う。
   - `EvaluationPlan::AssignmentPlace { anchors }` を登録する。
   - `self.visited_assignments.push(site)`（674行目）を実行し、訪問を記録する（161行目の `assert_eq!` を通過するため）。
3. **`walk_body` 内のローカル関数 `expression`（1013行目、Assign アームは1060行目）**:
   ```rust
   Expression::Assign { left, value, .. }
   | Expression::CompoundAssign { left, right: value, .. } => {
       expression(left, result);
       expression(value, result);
   }
   ```
4. **`validate_completeness_with`（1440行目）**:
   ```rust
   let place = expressions.iter().any(|expression| match expression {
       Expression::Assign { left, .. } => left.span() == site,
       Expression::CompoundAssign { left, .. } => left.span() == site,
       Expression::ReferenceArgument { place, .. } => place.span() == site,
       _ => false,
   });
   ```
   `CompoundAssign` を場所として認識させ、不要な `ReadAccess` 計画要求によるパニックを防止する。
5. **計画検証ループ（1808行目）**:
   ```rust
   let (Expression::Assign { left, .. } | Expression::CompoundAssign { left, .. }) = expression else {
       panic!("place plan requires an assignment")
   };
   ```

#### 参照解析と名前空間走査 (`src/semantic/references.rs`, `src/cnames.rs`)
- `src/semantic/references.rs:273` (`collect_uses`): `left` と `right` の再帰的走査を追加。
- `src/semantic/references.rs:344` (`separated_by_evaluation`): `left` と `right` の順序分離判定を追加。
- `src/cnames.rs:2218` (`collect_expression_declarations`): `left` と `right` の識別子宣言収集を追加。

---

### 5. C Lowering & Sequencing (`src/codegen.rs`, `src/codegen/sequencing.rs`)

#### アンカー選択と代入先場所固定 (`render_place_access`)
`render_compound_assignment` は単一代入 `=`（`render_assignment:305`）と全く同一のアンカー選択メカニズムを使用する：
- `self.record_plan_if_present(site, EvaluationPlanKind::AssignmentPlace);`（312行目）を必ず呼び出し、`plan_ledger` の未描画アサーション失敗を防ぐ。
- `render_place_access`（336行目）を呼び出して `AccessRender` を取得する。
- **アンカー生成ルール**: アンカー（一時ポインタ変数 `cytlus_tempN = &place`）が生成されるのは、境界検査または sensitive な式を伴う `IndexAccess` ステージ（`p.arr[i].f = 3` 等）のみである。
- **直接フィールドアクセス**: `c.value += 4` ではアンカーは生成されず、`access.prefix` は空、`access.rooted_tail` は直接 `c.value` となる。
- **可変参照仮引数**: `dest: &mut i32` では `access.prefix` は空、`access.rooted_tail` は `(*dest)` となる。

#### 退避用一時変数の供給源とヘルパーディスパッチ
- **一時変数 `t0` の供給と統一アンカー形状**:
  - `src/cnames.rs:266-312` の `binary_sites` は、`ArithmeticPlan`, `BitwisePlan`, `FloatPlan(Div)` が登録されたサイトに対して関数スコープの一時変数 `self.temp_at(site)` を割り当てる。
  - アンカー付き場所（`IndexAccess`）では、旧値の退避を prefix ではなく代入式の右辺カンマ式で行う **`Infix` 再利用形式 `(*t1) = (t0 = (*t1), helper(t0, rhs))` をすべての演算子で一貫して採用する**：
    ```c
    cytlus_temp1 = &place, (*cytlus_temp1) = (cytlus_temp0 = (*cytlus_temp1), helper(cytlus_temp0, rhs))
    ```
    これにより `access.assign(...)` の統一的なコード生成経路（`access.assign(infix_expr)`）が成立し、prefix への独自注入が不要となる。
- **浮動小数 `+ - *` の一時変数省略とヘルパー呼び出し**:
  - 浮動小数の `+ - *` は trap せず、`binary_sites`（`cnames.rs:266-312`）にも登録されないため退避用一時変数 `t0` は存在しない（`codegen.rs:1471` で `needs_temp = false`）。
  - `src/semantic/references.rs` により代入先を右辺が可変借用することは事前に禁止されているため、旧値読み出しは副作用がなく純粋である。
  - ただし、Cytlusでは浮動小数点演算の丸め精度を保証するため volatile ストアを行うヘルパー関数（`cytlus_float_add_f32`, `cytlus_float_mul_f32` 等）が常に使用される（`codegen.rs:1455-1489` の `Infix` と完全一致）。
  - したがって `t0` へのカンマ代入は行わず、ヘルパー関数を直接呼び出す：
    ```c
    x = cytlus_float_add_f32(x, 0x800000p-23f);
    (*t1) = cytlus_float_mul_f32((*t1), rhs);
    ```

#### 代表的な C コード生成形状

##### 1. 単純可変ローカル変数の更新: `x += 1`
（`i32 x = 10; x += 1;`）
- **intended shape**:
```c
x = (cytlus_temp0 = x, cytlus_checked_add_i32(cytlus_temp0, 1));
```

##### 2. 配列要素の更新と関数呼び出し: `a[i] += f()`
（`cytlus_array_i32_3 a; i32 i = 0; a[i] += f();`）
- **intended shape**:
```c
cytlus_temp1 = &a.cytlus_items[cytlus_index_i64(i, 3u)], (*cytlus_temp1) = (cytlus_temp0 = (*cytlus_temp1), cytlus_checked_add_i32(cytlus_temp0, f()));
```

##### 3. 構造体配列要素の更新とビットシフト: `s.v[g()] <<= 2`
（`struct S { v: [i32; 4] }; mut s: S; s.v[g()] <<= 2;`）
- **intended shape**:
```c
cytlus_temp1 = &s.v.cytlus_items[cytlus_index_i64(g(), 4u)], (*cytlus_temp1) = (cytlus_temp0 = (*cytlus_temp1), cytlus_checked_shl_i32(cytlus_temp0, 2));
```

##### 4. 構造体直接フィールドの更新: `c.value += 4`
（`struct Counter { value: i32 }; mut c: Counter; c.value += 4;`）
- **intended shape**:
```c
c.value = (cytlus_temp0 = c.value, cytlus_checked_add_i32(cytlus_temp0, 4));
```
（ポインタ prefix は生成されず、直接フィールドを更新）

##### 5. 浮動小数点数の除算: `x /= y`
（`f32 x = 1.0; f32 y = 2.0; x /= y;`）
- **intended shape**:
```c
x = (cytlus_temp0 = x, cytlus_float_div_f32(cytlus_temp0, y));
```

##### 6. 浮動小数点数の加算（退避変数不要、ヘルパー呼出）: `x += 1.0`
（`f32 x = 1.0; x += 1.0;`）
- **intended shape**:
```c
x = cytlus_float_add_f32(x, 0x800000p-23f);
```

##### 7. 可変参照仮引数の更新: `dest += delta`
（`fn add_assign(dest: &mut i32, delta: i32) { dest += delta; }`）
- **intended shape**:
```c
void add_assign(i32 *dest, i32 delta) {
    i32 cytlus_temp0;

    (*dest) = (cytlus_temp0 = (*dest), cytlus_checked_add_i32(cytlus_temp0, delta));
}
```

---

## Data Models

### Logical Data Model

```text
Expression::CompoundAssign
├── token: Token (演算子全体のspan, e.g. "+=")
├── operator: String ("+=", "-=", "*=", "/=", "%=", "<<=", ">>=", "&=", "|=", "^=")
├── left: Box<Expression> (代入先の場所式)
└── right: Box<Expression> (演算の右辺式)

Typing / Evaluation Models:
├── AssignmentCandidate { place: TypedOperand, value: Span }
├── ArithmeticPlan { op: CheckedOp, ty: ResolvedType }
├── BitwisePlan { op: BitwiseOp, width: IntWidth, signed: bool }
└── FloatPlan { op: FloatOp, width: FloatWidth }
```

---

## Error Handling

### Error Strategy

構文・意味解析におけるエラーは既存の診断収集器（`diagnostics: &mut Vec<Diagnostic>`）に記録し、不正な文を診断した後も後続の文の解析を可能な限り継続する（要件 1.5）。定数ゼロ除算は型不一致に先行して報告し、非受理型エラーのメッセージには基底演算子名（`%` 等）を用いる。

### Error Categories and Diagnostic Messages

| 検査分類 | 条件 | 正確な診断メッセージ文面 | 指摘 Span |
|---|---|---|---|
| **構文エラー** | `+ =` 等の空白あり | `expected an expression, found =` | `=` トークンの span |
| **場所妥当性** | 左辺が非場所の式 | `invalid left-hand side of assignment` | `left.span()` |
| **不変性検査** | 不変ローカル変数への代入 | `cannot assign to immutable variable \`...\`` | `left.span()` |
| **不変性検査** | 不変変数のフィールド/要素 | `cannot assign to a field or element of immutable variable \`...\`` | `left.span()` |
| **不変性検査** | 値/不変参照仮引数 | `cannot assign to parameter \`...\`; parameters are immutable` | `left.span()` |
| **不変性検査** | 仮引数のフィールド/要素 | `cannot assign to a field or element of parameter \`...\`; parameters are immutable` | `left.span()` |
| **型制約** | `str` のバイト・長さ | `the bytes and length of a \`str\` cannot be assigned` | `left.span()` |
| **型制約** | 演算子非受理型 | `` `...` does not accept `...` ``（基底演算子名） | `token.span` または `left.span()` |
| **型制約** | 左右オペランド型不一致 | `expected \`...\`, found \`...\`` | `token.span` |
| **値位置誤用** | 値要求位置での使用 | 外側の式に応じた診断（`expected a value, found \`Unit\``, `` `+` does not accept `Unit` `` 等） | 外側の式の診断 span |
| **定数検査** | 定数ゼロ除算（型不一致より先行） | `division by zero` | `right.span()` |
| **定数検査** | 定数ゼロ剰余（型不一致より先行） | `remainder by zero` | `right.span()` |
| **定数検査** | 定数シフト量範囲外 | `shift count \`...\` is out of range for \`...\`: expected 0 to ...` | `right.span()` |
| **所有権検査** | 添字/右辺内移動後使用 | `use of moved value: \`...\`` | 使用された式の span |
| **所有権検査** | match guard 内での書込 | `` `match` guard cannot change or consume the observed place `` | `left.span()` |

---

## Testing Strategy

### 1. 既存ピン留めテストの整合表 (Pinned Tests Continuity Table)

| テスト群 | 目的 | 影響の有無 | 理由・検証方法 |
|---|---|---|---|
| `tests/cli.rs` | CLI引数・モジュール解決 | なし | 構文・意味解析内部の変更のみであり、CLI挙動に影響なし |
| `src/lexer.rs` (ユニットテスト) | 字句解析の正確性 | なし | `TokenType` および字句解析器を変更しないため100%維持 |
| `src/parser.rs` (ユニットテスト) | 式・文の構文解析 | なし | 複合代入を含まない既存構文テストは完全に同一動作 |
| `src/semantic/typing.rs` (テスト) | 型付け・診断 | なし | 既存の単一代入および二項演算テストは完全に通過 |
| `tests/loop_control.rs` | ループ制御構文 | なし | `Statement::For` の更新節処理は既存と完全互換 |

### 2. ユニットテスト (`tests/compound_assignment.rs`)

新規に `tests/compound_assignment.rs` を設け、以下の項目を網羅的にテストする：
- 10種類すべての二項演算子の正常系（整数8型、浮動小数2型）。
- 構造体フィールド、配列要素、入れ子構造、`&mut` 仮引数の複合代入。
- C形式 `for` ループの更新節における複合代入。
- 括弧付き場所 `(x) += 1` の正常受理。
- 結合優先度テスト: `a + b *= c`（`+` does not accept `Unit`）および `a * b += c`（`invalid left-hand side`）のピン留め。
- 不変変数、仮引数、非場所、`str` に対する拒否診断（`s[0] += 1` の拒否確認含む）。
- 型不一致、非対応型（`bool`, 浮動小数剰余等）に対する拒否診断。
- 定数ゼロ除算が型不一致に先行することの検証（`x = x / 0u8` で `division by zero`）。
- 値位置での複合代入に対する各種診断（`expected a value, found \`Unit\``, `` `+` does not accept `Unit` `` 等）。
- 副作用を持つ添字式が1回だけ評価されることの検証。

### 3. E2Eテストおよび警告検証 (`tests/e2e/run_e2e.ps1`)

- `examples/` またはテスト用プログラムにおいて、複合代入を含むコードが C コードに正しく変換され、C コンパイラ（GCC/Clang）で `-pedantic-errors`, `-Wall`, `-Wextra` 下で警告なくコンパイルされ、実行結果が期待値通りになることを確認する。

### 4. 互換性完全一致検証 (`tests/compound_assignment/compat.ps1`)

- `tests/loop_control/compat.ps1` をベースとして `tests/compound_assignment/compat.ps1` を新設する。
- 開始コミット（`$startCommit`）として **`ddfefb2`**（`ddfefb25a7d1d36c7f179c460d318d25b49eccea`）を指定する。
- 複合代入を使用しない既存の全プログラムについて、現行コンパイラと新規コンパイラが出力する診断メッセージおよび生成Cコードが**バイト単位で完全一致**することを自動比較・検証する（要件 6.1）。

### 5. 仕様書コード例の検証 (`tests/compound_assignment/docs.py`)

- `tests/loop_control/docs.py` をベースとして `tests/compound_assignment/docs.py` を新設する。
- `docs/LANGUAGE_SPEC.md` 内に記載される `<!-- compound-assignment-example: ... -->` マーカー付きコード例を抽出し、それらが正しくコンパイルおよび実行できることを検証する（要件 6.3）。

---

## Supporting References

- `src/token.rs`: 既存のトークン定義（`TokenType`）
- `src/lexer.rs`: 字句解析器実装
- `src/parser.rs`: 構文解析器実装
- `src/parser/generic_types.rs`: 型引数閉じ構文解析器
- `src/ast.rs`: 抽象構文木定義
- `src/semantic/typing.rs`: 型検査・診断・演算計画
- `src/semantic/evaluation.rs`: 式評価計画・場所固定計画・バリデータ
- `src/semantic/moves/flow.rs`: Move データフロー解析
- `src/cnames.rs`: 一時変数割り当て・識別子走査
- `src/codegen.rs` & `src/codegen/sequencing.rs`: Cコード生成器
- `.kiro/specs/compound-assignment/requirements.md`: 改定済み要件仕様書
- `.kiro/specs/compound-assignment/research.md`: 調査・設計判断記録
- `.kiro/specs/loop-control/design.md`: 先行実装の設計仕様書
- `tests/loop_control/compat.ps1`: 互換性検証スクリプト
