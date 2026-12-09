# 実装計画 (Implementation Plan)

要件6群36基準（`requirements.md` UTF-8 LF SHA-256 `c7551fc3552caf9d82a176b5b9ae14b2d0929c858b0b40ad5dc85a12942e0228`）と設計（`design.md` SHA-256 `3dce9684bd5501f1fdd1c2f3508ee35821270a30970e0fb6ab879bee9c835c74`）に対応する。工程の進行許可は `workflow-delegation.md` による仮決定で、正式なhuman承認は保留する。

## 共通の規則

- AST・型検査・評価計画・所有権データフロー・Cコード生成の形式を共有するため、`(P)` を付けたものを除き記載順に直列で実装する。各sub-taskは1回の実装依頼で終わる大きさとする。
- 各sub-taskの完了時に `cargo build` と `cargo test`（既存テストを含む）が通り、Task 1の互換比較スクリプト `tests/compound_assignment/compat.ps1` が通る状態を保つ（要件6.1）。
- 10種類の複合代入演算子（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）は `TokenType` を新設せず、構文解析器 `parse_infix` において演算子トークン直後に `=` が空白なしで隣接（`cur_token.span.end == peek_token.span.start`）している場合のみ `Expression::CompoundAssign` として認識する。空白がある場合や既存プログラムの受理・診断・生成Cコードはバイト単位で一切変更しない（要件6.1）。
- 複合代入の左辺場所（Place）の評価順序は `EO-POLICY` および `EO-ASSIGN-ORDER` に厳格に従い、左辺場所固定（添字式・境界検査の1回評価）→ 旧値読み出し → 右辺式評価 → 検査付き二項演算 → 確定済み代入先への書き込みの順序を保証する（要件4.1〜4.7）。
- 複合代入の型付け・演算意味論・停止規則は `place = place op e;` と完全に同値とし、定数ゼロ除算/剰余検査を型不一致検査より先行させ、非受理型診断には基底演算子名（`%` 等）を用いる（要件3.1〜3.8）。
- 複合代入の対象値は数値型（Copy型）に限定し、左辺添字式および右辺式内の move 型データフロー（移動後使用）を正確に追跡し、`match` ガード内での代入は `check_guard_write` により先行拒否する（要件5.1, 5.2）。
- 不正な複合代入文（非場所、不変変数、型不一致等）を診断した後も、後続する独立した文の解析と診断を継続する（要件1.5）。
- `intrinsic_sensitive` の `CompoundAssign` は、基底演算子の `Infix` と同じ分類（`arithmetic_plan_at` または浮動小数除算の `float_plan_at`）を使う。シフトも `arithmetic_plan_at` に含まれる。
- 互換比較の目録（入力一覧・ハッシュ・期待される変化）は `tests/compound_assignment/compat/inventory.json` に配置する。基準の出力（生成C・診断）は `target/test-logs/compound-assignment/compat-baseline/` に記録し、破損・欠落時は開始版コミット `ddfefb2` から再構築する。

- [x] 1. 開始版の互換比較の基準を作る
  - 開始版 `ddfefb2`（`spec/loop-control` の先端コミット、当ブランチ上でコンパイラコード未変更）の `cytlusc` を `target/wt-ca-base` の専用worktreeでビルドする比較スクリプト `tests/compound_assignment/compat.ps1` を作る（`tests/loop_control/compat.ps1` を複製・適合）。基準の出力（生成C・診断・exitコード）は `target/test-logs/compound-assignment/compat-baseline/` に記録し、破損・欠落時はスクリプトが開始版から再構築する。
  - 比較対象目録 `tests/compound_assignment/compat/inventory.json` を用意する（`tests/loop_control/compat/inventory.json` を複製・適合）。比較対象は `examples/`、`tests/e2e/cases/*.cyt`、`tests/cli.rs`、`tests/tuple_let_bindings.rs`、`tests/loop_control.rs`、および既存の主要テストケースとする。
  - 開始版で受理された入力は生成Cのバイト完全一致、拒否された入力は診断の一致を要求し、1バイト改変した生成Cや欠落入力を検知する負対照（`-NegativeControls`）でスクリプトの検知力を確認する。
  - 開始版の `src/ast.rs`、`src/parser.rs`、`src/semantic/typing.rs`、`src/semantic/evaluation.rs`、`src/semantic/moves/flow.rs`、`src/semantic/references.rs`、`src/cnames.rs`、`src/codegen.rs`、`src/codegen/sequencing.rs` を `cccc --no-cache --table` で計測し、版・対象数・関数数・parse error数を記録する。
  - 完了時には、基準出力を削除して再実行しても同じハッシュの基準が再構築され、未変更ツリーとの比較がPASSし、負対照がすべて正しくFAILする。
  - _Boundary: Validation_
  - _Requirements: 6.1_

- [x] 2. AST 定義と構文解析・全網羅マッチへの適合
- [x] 2.1 AST への Expression::CompoundAssign 追加と全網羅 match アームの整合
  - `src/ast.rs` の `enum Expression` に `CompoundAssign { token: Token, operator: String, left: Box<Expression>, right: Box<Expression> }` バリアントを追加し、`Expression::span()` に `Span::new(left.span().start, right.span().end)` アームを追加する。
  - `Expression` を全網羅マッチしている各モジュールに初期アームを追加する：
    - `src/semantic/typing.rs` の `type_expression`（`:1695`）に仮アーム（`TypeResult::Poisoned` または後続タスクへの接続スタブ）を追加。
    - `src/semantic/references.rs` の `collect_uses`（`:273`）および `separated_by_evaluation`（`:344`）に仮アームを追加。
    - `src/semantic/evaluation.rs` の `intrinsic_sensitive`（`:292`）、`Planner::expression`（`:661`）、`walk_body::expression`（`:1060`）、`validate_completeness_with`（`:1440`）、計画検証ループ（`:1808`）に仮アームを追加。
    - `src/semantic/moves/flow.rs` の `expression_uses`（`:86`）、`check_expression_inputs`（`:452`）、`check_expression`（`:1227`）に仮アームを追加。
    - `src/cnames.rs` の `collect_expression_declarations`（`:2218`）にアームを追加。
    - `src/codegen.rs` の `render_expression_with`（`:1596`）および `expression_at`（`:1762`）に仮アームを追加。
  - 完了時には、`cargo check` および `cargo test` が既存の全テストで通過し、`tests/compound_assignment/compat.ps1` において既存プログラムの生成Cコードがバイト完全一致することが確認される。
  - _Boundary: AST, Semantic, Codegen_
  - _Depends: 1_
  - _Requirements: 1.1, 6.1_

- [x] 2.2 構文解析器における隣接 `=` 認識と式文・`for` 更新節での複合代入パース
  - `src/token.rs` および `src/lexer.rs` は一切変更せず、`TokenType` を維持する（要件6.1）。
  - `src/parser.rs` の `parse_infix`（`:1524`）において、二項演算子トークン（`Plus`, `Minus`, `Asterisk`, `Slash`, `Percent`, `Shl`, `Shr`, `BitAnd`, `BitOr`, `BitXor`）の直後に `TokenType::Assign` が空白なしで完全隣接（`self.cur_token.span.end == self.peek_token.span.start`）している判定を実装する。
  - 隣接時は `=` を消費し、`Precedence::Lowest` で右辺式をパースして `Expression::CompoundAssign` を構築する（要件1.1）。
  - 空白がある場合（`+ =` 等）は複合代入と認識せず、通常の二項演算として処理して既存と同一の構文エラー（`expected an expression, found =`）を出力する。
  - `++`, `--`, `&&=`, `||=` は隣接認識対象外とし、構文エラーとして拒否する（要件1.4）。
  - 結合優先度により `a + b *= c` が `a + (b *= c)`、`a * b += c` が `(a * b) += c` とパースされることを単体テストでピン留めする。
  - `(x) += 1` は `src/parser.rs:1486` の括弧 unwrap により `Identifier("x")` として左辺に渡され場所として受理され、非場所の括弧式 `(1 + 2) += 1` は `Infix` のまま渡されることを確認する（要件2.8）。
  - C形式 `for (init; cond; update)` ループの更新節（`parse_for_statement:1283`）で複合代入式が正常にパースされることを確認する（要件1.2）。
  - 構文エラー発生時も後続文の解析が継続されることを確認する（要件1.5）。
  - 完了時には、単体テストで10種類の複合代入が正しくパースされ、空白ありや `++` 等が期待どおり拒否され、`tests/compound_assignment/compat.ps1` が通過する。
  - _Boundary: Parser_
  - _Depends: 2.1_
  - _Requirements: 1.1, 1.2, 1.4, 1.5, 2.8, 6.1_

- [x] 3. 意味解析における場所妥当性・可変性・型付けと定数検査の実装
  - `src/semantic/typing.rs` に `type_compound_assign` を新設し、`type_expression` から `Expression::CompoundAssign` をディスパッチする。
  - `type_assign` および `type_infix` の実行順序を厳格にコピーして実装する：
    - 場所構文検証: `assignment_place(left)` で場所の妥当性を検査。非場所の場合は `invalid left-hand side of assignment` を `left.span()` に報告しつつ、右辺式を型付けして回復する（要件1.5, 2.8）。
    - 左辺の型付け: `operand_type(left, None, cx)` で型付けを実行し、`cx.strings.index_at(left.span())` を充填する。
    - `str` の代入禁止検査: `cx.strings.index_at` または `cx.strings.is_length` が存在する場合、``the bytes and length of a `str` cannot be assigned`` を `left.span()` に報告する（要件2.9）。
    - 可変性検査: `check_place_update(root, part, left.span(), PlaceUpdate::Assignment, cx)` により、可変ローカル変数（要件2.1）および可変参照仮引数（要件2.2）、構造体フィールド・配列要素・入れ子（要件2.3）を受理し、不変変数（要件2.4）、不変変数のフィールド/要素（要件2.5）、値/不変参照仮引数（要件2.6）、仮引数のフィールド/要素（要件2.7）を適切な診断で拒否する。
    - 右辺式の型付け: `operand_type(right, Some(&left_ty), cx)` を実行。左辺拒否時も右辺を型付けして診断を継続する（要件1.5）。
    - オペランド受理検査: `for (operand, ty) in [(left, &left_ty), (right, &right_ty)]` で `kind.accepts(ty)` を検査し、不適合な型に対して基底演算子名（`%` 等）を用いて `` `{base_op}` does not accept `{name}` `` を報告する（要件3.2, 3.3, 3.5）。非数値型（move型含む）の代入先を拒否する（要件5.1）。タプル型のオペランドを拒否する（要件3.8）。
    - 定数ゼロ除算/剰余検査: `report_zero_divisor(kind, base_op, right, cx)` を実行。型不一致検査より先行して `division by zero` または `remainder by zero` を報告する（要件3.6）。
    - 型一致検査: `left_ty != right_ty` の場合、``expected `{expected}`, found `{found}` `` を `token.span` に報告する（要件3.4）。
    - 定数シフト量検査: `report_shift_count` により範囲外シフト量を報告する（要件3.7）。
    - 計画登録: 整数演算は `ArithmeticPlan`、ビット演算は `BitwisePlan`、浮動小数演算は `FloatPlan` を登録する。`place_is_mutable` の場合のみ `cx.evaluation.assignments` に `AssignmentCandidate` を登録する。
    - 戻り値: `TypeResult::Known(ResolvedType::Unit)` を返却し、値位置（束縛初期値、実引数、条件式、二項演算オペランド等）に置かれた場合は外側の式から通常代入と同一の診断（`expected a value, found Unit`、`` `+` does not accept `Unit` `` 等）を出力させる（要件1.3）。
  - 完了時には、単体テストにおいて正常な型付け・各種診断（不変性、非場所、`str`、非受理型、ゼロ除算先行、型不一致、値位置誤用）が正確に動作し、`ArithmeticPlan` / `BitwisePlan` / `FloatPlan` が期待どおり記録される。
  - _Boundary: SemanticTyping_
  - _Depends: 2.2_
  - _Requirements: 1.3, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 5.1_

- [x] 4. 評価計画器・バリデータ・所有権解析・AST走査の統合
- [x] 4.1 評価計画器（evaluation.rs）での場所計画登録とバリデータの適合
  - `src/semantic/evaluation.rs` の `intrinsic_sensitive`（`:266`）に `CompoundAssign` アームを追加し、`arithmetic_plan_at(span).is_some() || float_plan_at(span).is_some_and(|p| p.op == FloatOp::Div)` を判定する。
  - `Planner::expression`（`:541`）において `CompoundAssign { left, right: value, .. }` を処理し、`self.access(left, false)` で代入場所の評価計画（`EvaluationPlan::AssignmentPlace { anchors }`）を登録し、`self.visited_assignments.push(site)` を呼び出して訪問を記録する（要件4.1, 4.3）。
  - `walk_body::expression`（`:1013`）において `CompoundAssign { left, right: value, .. }` の子式 `left` と `value` を再帰走査する。
  - `validate_completeness_with`（`:1440`）のアクセスチェーン代入場所判定に `Expression::CompoundAssign { left, .. } => left.span() == site` を追加し、不要な `ReadAccess` 計画要求によるパニックを防止する。
  - 計画検証ループ（`:1808`）のアサーションを `let (Expression::Assign { left, .. } | Expression::CompoundAssign { left, .. }) = expression else { panic!("place plan requires an assignment") }` に拡張する。
  - 完了時には、評価計画の単体テストにおいて `CompoundAssign` に対する `AssignmentPlace` 計画が正しく生成され、`visited_assignments` の完全消費アサーション（`:161`）および計画完全性バリデータが通過する。
  - _Boundary: EvaluationPlans_
  - _Depends: 3_
  - _Requirements: 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7_

- [x] 4.2 (P) 所有権解析（flow.rs）、参照解析（references.rs）、C名宣言走査（cnames.rs）の実装
  - `src/semantic/moves/flow.rs` に `check_compound_assignment(&mut self, left: &Expression, right: &Expression)` を新設する：
    - `self.inputs.references.place_path(left)` を取得し、まず `self.check_guard_write(&path, left.span())` を先行実行して `match` ガード内での代入に対して `` `match` guard cannot change or consume the observed place `` を診断する。
    - 単純変数（`projections.is_empty()`）の場合は `left` を `UseMode::PlaceRead`、`right` を `UseMode::Value` で走査する（コピー型のため `Availability::Available` への変更は不要）。
    - プロジェクション（フィールド・配列要素）の場合は `before` 状態を退避し、`left` を `UseMode::PlaceRead`、`right` を `UseMode::Value` で走査し、移動済み変数の読み出しを検知して `report_moved` を呼び出す（要件5.2）。
  - `src/semantic/moves/flow.rs` の `expression_uses`（`:86`）で `left` を `UseMode::PlaceRead`、`right` を `UseMode::Value` で走査し、`check_expression_inputs`（`:452`）で双方の入力を走査し、`check_expression`（`:1227`）から `check_compound_assignment` をディスパッチする。
  - `src/semantic/references.rs` の `collect_uses`（`:273`）および `separated_by_evaluation`（`:344`）に `CompoundAssign` アームを追加し、`left` と `right` の再帰的走査・順序分離判定を実装する。
  - `src/cnames.rs` の `collect_expression_declarations`（`:2218`）に `CompoundAssign` アームを追加し、`binary_sites`（`:266-312`）が登録された `ArithmeticPlan`、`BitwisePlan`、`FloatPlan(Div)` から一時変数 `temp_at(site)` を正しく供給することを確認する。
  - 完了時には、単体テストにおいて match guard 内の書込拒否、添字式や右辺式内の move 型データフロー（移動後使用）の検知が正確に動作し、所有権・参照・C名解析テスト全件がパスする。
  - _Boundary: Ownership, SemanticReferences, CNames_
  - _Depends: 3_
  - _Requirements: 4.1, 4.2, 5.1, 5.2_

- [x] 5. Cコード生成と制御シーケンス（Codegen & Sequencing）の実装
  - `src/codegen/sequencing.rs` に `pub(super) fn render_compound_assignment` を実装する：
    - `self.record_plan_if_present(site, EvaluationPlanKind::AssignmentPlace);` を呼び出し、`plan_ledger` 整合性を保持する。
    - `self.body().evaluation_plans_at(site)` からアンカーを取り出し、`render_place_access(place, anchors, replacements)` を呼び出して代入先場所を固定した `AccessRender` を取得する（要件4.3）。
    - アンカー（ポインタ変数 `cytlus_tempN = &place`）は `IndexAccess` ステージにのみ生成され、直接フィールド（`c.value`）や `&mut` 引数（`(*dest)`）にはポインタ prefix を生成しない（アンカー再利用）。
    - `Infix` ヘルパー選択ロジック（`src/codegen.rs:1466-1472` 準拠）を適用する：
      - 整数演算（`ArithmeticPlan`）、ビット演算（`BitwisePlan`）、浮動小数除算（`FloatPlan(Div)`）では `needs_temp = true` とし、`temp_at(site)` から一時変数 `t0` を取得して `Infix` 再利用形式 `access.assign(format!("({t0} = {lhs}, {helper}({t0}, {rhs}))"))` により、旧値退避 → 右辺評価 → 検査付きヘルパー呼び出し → 書き込みの順序を組み立てる（要件4.1, 4.2, 4.4, 4.5, 4.6, 4.7）。
      - 浮動小数加算・減算・乗算（`FloatPlan` の `Add`, `Sub`, `Mul`）では `needs_temp = false` とし、退避用一時変数を要求せず直接浮動小数ヘルパーを呼び出す `access.assign(format!("{helper}({lhs}, {rhs})"))` を組み立てる。
  - `src/codegen.rs` の `render_expression_with`（`:1307`, `:1596`）および `expression_at`（`:1762`）に `Expression::CompoundAssign` アームを追加し、`render_compound_assignment` を呼び出す。
  - C形式 `for` ループの更新節（`Statement::For`、`codegen.rs:1135`）において、`generate_expression_statement(update)` 経由で複合代入の式文が反復末尾で正しく出力されることを確認する（要件1.2）。
  - ブロック脱出時の既存 `defer` LIFO 実行（要件5.3）および、複合代入演算子の trap 時にプロセスが直ちに停止して代入先書込と後続 defer が抑止されること（要件4.5, 4.6, 5.4）を確認する。
  - 完了時には、単体テストにおいて単純変数、配列要素、構造体フィールド、`&mut` 引数、浮動小数演算から期待される C11 コードが出力され、`tests/compound_assignment/compat.ps1` がバイト完全一致でパスする。
  - _Boundary: Codegen, Sequencing_
  - _Depends: 4.1, 4.2_
  - _Requirements: 1.1, 1.2, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 5.3, 6.1, 6.2_

- [x] 6. 公開契約テストと利用者文書の検証
- [x] 6.1 (P) 公開コンパイル入口での包括的単体・結合テスト（tests/compound_assignment.rs）の実装
  - `tests/compound_assignment.rs` を新設し、要件1.1〜6.2を網羅する結合テストを実装する：
    - 10種類すべての二項演算子の正常系実行（整数8型 `i8..i64`, `u8..u64`、浮動小数2型 `f32, f64`）と終了コード検証（要件1.1, 3.1, 3.2, 3.3）。
    - 構造体フィールド、固定長配列要素、多重入れ子アクセス、`&mut T` 仮引数（`*` なし）の複合代入（要件2.1, 2.2, 2.3）。
    - C形式 `for (init; cond; update)` ループの更新節における複合代入（要件1.2）。
    - 括弧付き場所 `(x) += 1` の正常受理（要件2.8）。
    - 結合優先度のピン留め: `a + b *= c`（`+ does not accept Unit`）および `a * b += c`（`invalid left-hand side`）（要件1.1, 1.3, 2.8）。
    - `++`, `--`, `&&=`, `||=` の構文エラー拒否（要件1.4）。
    - 不変変数、不変変数のフィールド/要素、値/不変参照仮引数、仮引数のフィールド/要素、非場所の式、タプル添字、`str` のバイト・長さへの代入拒否診断（要件2.4, 2.5, 2.6, 2.7, 2.8, 2.9）。
    - 左右オペランド型不一致、非対応型（`bool`、浮動小数の剰余・ビット・シフト）、定数シフト量範囲外、タプル型の拒否診断（要件3.4, 3.5, 3.7, 3.8）。
    - 定数ゼロ除算/剰余（`/= 0`, `%= 0`）が型不一致に先行して報告されることの検証（要件3.6）。
    - 値位置（束縛初期値、実引数、戻り値、条件式、二項演算オペランド等）での複合代入に対する通常代入と同一の診断検証（要件1.3）。
    - 不正な複合代入診断後の後続文解析・型検査の継続検証（要件1.5）。
    - 添字式・境界検査の1回評価保証（副作用を持つ関数呼出を含む添字 `arr[f()] += 1` で呼出が厳密に1回であること）（要件4.1, 4.2, 4.3, 4.4）。
    - 実行時停止（配列境界外、整数オーバーフロー、ゼロ除算、範囲外シフト量）時に代入先が書き換えられずに直ちに trap することの検証（要件4.5, 4.6, 4.7）。
    - 数値型限定による move 型複合代入の拒否、添字式や右辺式内の move 型データフロー（移動後使用）の検知、match guard 内書込拒否（要件5.1, 5.2）。
    - ブロック脱出時の `defer` LIFO 実行、および実行時停止時の後続 defer 実行抑止（要件5.3, 5.4）。
    - 生成 C コードを `-pedantic-errors -Wall -Wextra -Werror` の GCC/Clang でコンパイルし、警告・エラーゼロであることを検証（要件6.2）。
  - 完了時には、`cargo test --test compound_assignment` が全件パスし、C バイナリ実行が期待通りの終了コードを返す。
  - _Boundary: Validation_
  - _Depends: 5_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 5.1, 5.2, 5.3, 5.4, 6.2_

- [x] 6.2 (P) 利用者文書の改訂とコード例検証（tests/compound_assignment/docs.py）の実装
  - `docs/LANGUAGE_SPEC.md` の式文、可変性、およびループ制御の節を改訂し、「複合代入は未対応です」の記述を解除する。10種類の二項複合代入演算子の使い方、指定可能な場所の制約（可変変数、可変参照仮引数、フィールド、要素）、評価順序（`EO-POLICY`）と添字式の1回評価保証、オーバーフロー・ゼロ除算・シフト量範囲外での停止規則、および C形式 `for` ループの更新節での使用方法を明記する（要件6.3）。
  - `tests/compound_assignment/docs.py` を新設し（`tests/loop_control/docs.py` を複製・適合）、`docs/LANGUAGE_SPEC.md` 内に記載された `<!-- compound-assignment-example: ... -->` マーカー付きのすべての受理コード例および拒否コード例を抽出し、コンパイル・実行および診断メッセージの完全一致を機械的に検証する（要件6.3）。
  - 完了時には、`python tests/compound_assignment/docs.py` が PASS し、仕様書内のコード例の正当性が自動検証される。
  - _Boundary: UserDocumentation, Validation_
  - _Depends: 5_
  - _Requirements: 6.3_

- [x] 7. 機能全体の最終統合検証
  - 標準検証セット `pwsh -NoProfile -File tests/run_compact.ps1` を単独実行し、全テスト群のパスと完全ログ出力を確認する。
  - 互換性比較スクリプト `pwsh -NoProfile -File tests/compound_assignment/compat.ps1` を実行し、既存全プログラムについて生成 C コードおよび診断が開始版コミット（`ddfefb2`）とバイト単位で 100% 一致することを確認する（要件6.1）。
  - `cargo fmt --check` および警告をエラー化する `cargo clippy --all-targets -- -D warnings` が通過することを確認する。
  - 変更対象ファイル（`src/ast.rs`, `src/parser.rs`, `src/semantic/typing.rs`, `src/semantic/evaluation.rs`, `src/semantic/moves/flow.rs`, `src/semantic/references.rs`, `src/cnames.rs`, `src/codegen.rs`, `src/codegen/sequencing.rs`）を `cccc --no-cache --table` で計測し、認知的複雑度・循環的複雑度の変化を記録する。
  - 要件 1.1〜6.3 の全 36 基準がテスト・ドキュメント・互換性検証のいずれかにトレースされていることを突合確認する。
  - 完了時には、全検証の終了コードが 0 であり、変更差分が仕様要件を完全に満たしていることが確認される。
  - _Boundary: Validation_
  - _Depends: 6.1, 6.2_
  - _Requirements: 6.1, 6.2, 6.3_
