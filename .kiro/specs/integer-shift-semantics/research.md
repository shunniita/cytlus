# integer-shift-semantics 調査と設計判断

> 外部レビューを反映した改訂案。設計の正本はdesign.md、旧承認版と現在の再承認待ち範囲はapproval/revision.mdを参照する。本書は判断根拠を保存する。

## Summary

- **Feature**: `integer-shift-semantics`
- **Discovery Scope**: Extension（light discovery、2026-09-16）。`checked-integer-arithmetic` と
  `c-target-name-safety` が整備した経路への演算子 2 個の追加であり、外部依存は無い
- **Key Findings**:
  - 検査計画の引き口・命名レジストリ・一時変数・コンマ形・`needs_trap` は再利用する。
    演算子名の対応表、構文解析、型付け、harnessの列挙は追加が必要。CI更新のユーザー指示により、C11/C23の全件レーンと算術runnerのStd引数を整備する
  - 保留の持ち上げ経路（供給する期待型が無く、左右とも整数保留）では型が `finalize` まで
    決まらないため、定数 shift 量の診断（R2.5）は型確定時に行う必要がある。保留群の要素へ
    定数量を運ぶ欄を足す
  - 符号なし → 符号付きの範囲外変換は、既存調査で照合したC11 / C23では処理系定義（6.3.1.3p3）。
    C17本文も「C17本文の照合」節に記録したWG14最終草案で照合済みである。
    ビットモデルの符号付き左 shift を `(iW)bits` の cast で書くと R4 が閉じようとしている依存と
    同じ種類を持ち込む。範囲内の値だけを cast する形にした

## CI更新の根拠（2026-09-17）

- [GitHub公式Ubuntu 24.04イメージ一覧](https://github.com/actions/runner-images/blob/main/images/ubuntu/Ubuntu2404-Readme.md)にGCC 14系とClang 18系が同梱されている。既定のgccに依存せず、ジョブ専用PATHで選ぶ。
- [GCC 14変更履歴](https://gcc.gnu.org/gcc-14/changes.html)で`-std=c23`の追加を確認した。CI起動時には`__STDC_VERSION__ > 201710L`も検査する。[GCC 14公式文書](https://gcc.gnu.org/onlinedocs/gcc-14.3.0/cpp/Standard-Predefined-Macros.html)はC23モードの値を201710Lより大きい値と定め、202311Lは保証していない。最終規格値への一致ではなく、C17以前への後退を検出する。
- C23を手元だけの任意検証にはせず、C11/C23の8構成を必須にする。shiftは未実装のため、今の全件検証成功をshift自体の成功とは扱わない。

## Design Decisions

### Decision: 実装方式は Option C（計画は共有、ヘルパ本体だけ分ける）

- **Context**: shift 固有の検査（幅、量の符号）は算術の桁あふれ検査と形が違う
- **Alternatives Considered**: 下記「実装方式の選択肢」の Option A / B / C
- **Selected Approach**: `CheckedOp::Shl` / `Shr` を足し、`checked_helper` が `shift_helper` へ委譲する
- **Rationale**: 停止入口・命名・評価順序は共有し、ビット再解釈・算術右shiftの移植性を
  同moduleの局所関数で一緒に確認する。算術側にも乗算の個別処理はあり、分岐の形の違いだけを
  分離の根拠にはしない。公開interfaceや汎用化の層は追加しない
- **Trade-offs**: `ArithmeticPlan` の名前が shift を含んで実態とずれる。改名は本仕様の範囲外
- **Follow-up**: 既存44ヘルパの生成本体は既存単体テストで、実行結果は全既存harness行で確認する

### Decision: 定数畳み込みをしない

- **Context**: Research Needed 4。`1 << 3` を静的に計算するか
- **Selected Approach**: `eval_integer_const` に shift を足さない。定数式も実行時ヘルパを通る
- **Rationale**: Adjacent expectations が定数式の範囲を広げないと定めている。原則 8 との緊張は
  原則 10（C コンパイラのインライン化）で受ける
- **Trade-offs**: 生成 C の可読性。`checked-integer-arithmetic` が受け入れたものと同じ

### Decision: 定数 shift 量の診断は型不一致の後、保留経路では型確定時

- **Context**: `report_zero_divisor` は型不一致より前にあるが、ゼロは幅に依存しない
- **Selected Approach**: 既知経路は `left_type != right_type` の後、保留経路は `finalize` の
  リテラル値域判定の後で判定する。文面は 1 種類
- **Rationale**: 幅は左オペランドの型で定義されるので、型が食い違う式に幅の診断を重ねない。
  `1i8 << 200` はリテラル診断だけになり、要件 R2 の注記（F8）と一致する
- **Follow-up**: `let z = 1 << 40;`、比較相手からu64/u8を受け取る式で保留経路を固定する。
  注釈付きletとreturnは期待型を供給する別経路として検査する

### Decision: 整数限定の保留と診断境界

- `lift_pending` の整数限定条件は現状Remainderだけである。Shiftも同じ集合へ入れ、
  `PendingFloat` を合流させない。省くと `1.0 << 2.0` が `float_op_of` のpanicへ進む。
- 型確定後もRemainderと同じ演算子位置の非整数診断を出す。既存演算子の挙動は維持する。
- `PendingInt.operations` は `Vec<(Span, PendingIntOp)>` とする。enumのAdd/Sub/Mul/Div/Remは
  定数量を持たず、Shl/Shrだけが任意の定数量と右辺位置を持つ。演算位置は組の先頭のSpan。
  `CheckedOp` と任意の量を組にする案は、加算にshift量を付けられるため採らない。
- 保留群全体でリテラル診断が優先される場合と、期待型を供給して部分式ごとに診断する場合の
  診断の種類の差は許容する。注釈なしではリテラル診断1件、注釈付きで左のshiftが失敗すると右リテラルの確定へ進まずshift量診断1件となる。C非出力と既存の型付け順序を維持する。

### Decision: 左 shift は `u64` の中でずらし、符号付きの再解釈は範囲内の cast だけで行う

- **Context**: Research Needed 1。符号付き負値の `<<` は C で無条件に UB
- **Alternatives Considered**: 同幅の符号なし型で shift（狭い型は整数拡張で `int` に載り、
  `int` の幅に依存した論証が要る）、乗算へ落とす（`2^E2` の計算と桁あふれ検査が要る）、
  `~` による再解釈（2 の補数以外の表現で崩れる）
- **Selected Approach**: `(uW)((u64)lhs << rhs)`。符号付きは `bits <= INTW_MAX` ならそのまま、
  そうでなければ `(iW)(bits - INTW_MAX - 1) + INTW_MIN`
- **Rationale**: `u64` は整数拡張を受けず、2^64 ≡ 0 (mod 2^W) なので負値の 2 の補数列がそのまま
  ずれる。範囲外の符号なし → 符号付き cast を避ける
- **Follow-up**: 16 通りの本体を単体テストで固定し、harness の `-Wall -Wextra -Werror` で警告を拒否する

### Decision: 負値の右 shift は `-(-(lhs + 1) >> rhs) - 1`

- **Context**: Research Needed 2。C は処理系定義。ギャップ分析の恒等式 `-((-E1 - 1) >> E2) - 1` は
  `E1 == MIN` で `-E1` が桁あふれする
- **Selected Approach**: `lhs + 1` を先に計算してから符号反転する。`~` を使わない
- **Rationale**: すべての中間値が型の範囲に収まり、表現形式に依存しない
- **Trade-offs**: 除算へ落とす案はゼロ除算・`MIN / -1` の検査を持ち込むので採らない

### Decision: `>>` は 1 トークン

- **Context**: Research Needed 5。将来のジェネリクスで `Vec<Vec<T>>` と衝突する
- **Selected Approach**: 字句解析は 1 トークンにし、ジェネリクス spec が構文解析側で
  `Shr` を `Gt` 2 個として消費する（Rust 方式）
- **Rationale**: 字句解析へ文脈を持ち込まない。C++11 の文法側特例と同じ方向
- **Follow-up**: design.md の Revalidation Triggers に記録した

### Decision: 同時に変える件数記述

- Research Needed 6。`emit_arith_harness` の 3 か所、`run_arith.ps1` 3 行目、`tech.md` の
  Arithmetic Harness に加え、`there_are_exactly_44_valid_arithmetic_plans` の演算子配列・
  関数名・assertion・説明を60通りへ変える。harness内の `match op` も更新する。
  `--count`と判定を再利用する。StdでC11/C23を選択し、実装時にrunnerの件数コメントを60へ揃える。

### Decision: 継続検証と再検証の範囲

- `src/semantic.rs` の保留・入れ子・左右合流の既存テストと、typing・診断・算術統合テストの
  既存入力とassertionを維持する。ファイル全体の編集禁止ではなく、shiftケースの追加を許す。
- `checked-integer-arithmetic` と `core-type-checking-and-inference` の再検証条件に該当する。
  対象テスト名と完了条件の正本はdesign.mdのRevalidationに置く。
- `u64` typedefの先行出力を依存関係として明示し、u8だけのshiftでも生成Cが成立することを検査する。
- 本体16通りの独立した期待文字列との完全一致と、C11/C23のgcc/clang × O0/O2の8構成の実行を併用する。
  実測値だけでは負値への直接 `>>` を排除できない。UB sanitizerは任意とする。
- ユーザーはCI側のGCC更新を選択し、設定・文書の変更を指示した。Ubuntu 24.04のGCC 14 / Clang 18を明示し、C11/C23の全件レーンと算術runnerのStd引数を用意する。値・停止の両fixtureを同じ命名で追加し、既存レーンが両方を含むことを確認する。
- 旧案の規格版別16構成は任意調査へ移す。C99以上を対象とする生成Cの制約、規格本文の論証、本体完全一致は維持する。必須8構成のSKIPは完了証拠へ数えない。

## Risks & Mitigations

- `PendingInt.operations` の構造変更が先行2仕様の中核に触れる — design.mdのRevalidationで
  指定した既存入力・assertionを維持して再検証する
- 符号なしヘルパに `rhs < 0` を書くと `-Wextra` で落ちる — 本体の綴りを単体テストで固定する
- snapshot の既存 64 件が変わる — 7.2 違反の徴候として扱い、更新しない
- `CBinaryOp::from_operator` に shift が届くと panic — 受理された shift に必ず計画が付く
  ことを統合テストで固定する

### C17本文の照合（2026-09-17）

- [WG14 C17最終草案N2176の公開保存版](https://web.archive.org/web/20181230041359if_/http://www.open-std.org/jtc1/sc22/wg14/www/abq/c17_updated_proposed_fdis.pdf)を取得し、本文を照合した。刊行済みISO規格そのものではなく、WG14の最終投票用草案である。
- 6.5.7（PDF 87ページ、本文68ページ）: 不正な量と符号付き左shiftの未定義動作、負の符号付き右shiftの処理系定義、符号なし左shiftの剰余規則を確認した。
- 6.3.1.3（PDF 57ページ、本文38ページ）: 符号なしへの剰余変換と、範囲外の符号付き変換が処理系定義の結果または処理系定義のsignalになることを確認した。採用済みのヘルパ式はこれらの依存を避ける。
- 取得PDFのSHA-256: `092e6b30d661892b6d7a9f264f74b839e75e028976c81b28202fbbe62708da56`。抽出本文と取得記録は `target/shift-review-20260917/` にあるローカル補助証拠で、再取得には上の出典を使う。
- 以下の旧調査にある「C17未確認」は調査当時の状態である。今回の照合は承認済みの意味・生成方式を変更せず、その根拠を補う。

## References

- 一次資料は文末の「一次資料」節を参照
- 実装方式の比較と現状調査は下記ギャップ分析（2026-09-12 時点）を参照

---

# ギャップ分析（2026-09-12、要件改訂前の記録）

本書は情報の提示であって決定ではない。実装方式の選択は design フェーズが、意味の選択は
[`requirements-review.md`](requirements-review.md) の選択ゲートが持つ。

> **2026-09-16 注記**: 以下は `SHIFT-LEFT-MODEL` の承認前に書いた記録である。算術モデル
> （候補 1）を前提にした記述、旧 R3 の参照、「`wrapping_shl` の前提」節はビットモデルの採用により
> 設計上の効力を持たない。承認済みの意味はrequirements.md、設計の正本と現在の承認状態はdesign.mdとspec.jsonを参照する。

## 結論の先出し

1. **塞ぐべき既存経路は無い。** `<<` と `>>` は字句解析へ到達せず、`a << b` は
   `error: expected an expression, found `<`` で終了コード 1 になる。roadmap の
   「Cのshiftに残る未定義動作と処理系定義動作を閉じる」という記述は、既存 UB 経路の
   修復ではなく演算子 2 個の新規導入を指す。本 spec は greenfield である。
2. **C の規定は C99 から C23 まで変わっていない。** C23 でも符号付き左 shift の overflow は
   未定義動作、負値の右 shift は処理系定義、shift 量の値域外は未定義動作のままで、節番号が
   6.5.7 から 6.5.8 へ動いただけである。C23 lane を通すことは解決策にならない。
3. **幅の意味が最大の実装リスクである。** C は整数拡張後の幅で判定するため、Cyan の
   `i8`/`u8`/`i16`/`u16` では C の判定と Cyan の判定が食い違う。既存の `checked_helper` が
   採っている「引数と戻り値を Cyan の型にし、境界マクロも Cyan の型のものを使う」形が
   そのまま効く。
4. **既存資産の再利用率が高い。** 型検査、検査計画の受け渡し、ヘルパ命名、停止入口、
   4 通りの検証レーンはすべて `checked-integer-arithmetic` と `c-target-name-safety` が
   整備済みである。新規に必要なのは字句・構文・優先順位の 3 点と、shift 固有のヘルパ本体。

## 現状調査

### 字句・構文

| 資産 | 現状 | 判定 |
|---|---|---|
| `src/lexer.rs:201-219` | `<` は次が `=` のときだけ `LtEq`、それ以外は `Lt`。`>` も同様 | **Missing**: `<<` / `>>` のトークン化が無い |
| `src/token.rs:41-` `TokenType` | 演算子は `Assign Plus Minus Bang Asterisk Slash Percent Lt Gt Eq NotEq LtEq GtEq And Or Dot`。`Amp`・`Pipe`・`Caret`・`Tilde` も無い | **Missing**: `Shl` / `Shr` 相当が無い |
| `src/parser.rs:29-50` `Precedence` | `Lowest < Assign < LogicalOr < LogicalAnd < Equals < LessGreater < Sum < Product < Cast < Prefix < Call` | **Constraint**: `LessGreater` と `Sum` の間へ 1 段挿入すれば C・Rust と同じ結合になる。Pratt parser なので機構の変更は不要 |
| `src/parser.rs:713-728` `get_precedence` | トークンから優先順位への写像 | **Missing**: 新トークンの登録が無い |
| `src/ast.rs:161-167` `Expression::Infix` | `operator: String` で演算子を保持する | **Constraint**: 演算子は文字列なので AST の形は変えずに済む。同時に型付けの `unreachable!` 経路（下記）を踏まないよう全分岐の更新が要る |
| 複合代入 | `Assign` 以外の代入トークンが 1 つも無い | **Constraint**: `<<=` は代入演算子の一群として別に決める。本 spec のスコープ外 |

### 型検査

| 資産 | 現状 | 判定 |
|---|---|---|
| `src/semantic/typing.rs:841-850` `BinaryKind::of` | `+ - * /` → `Arithmetic`、`%` → `Remainder`、`< <= > >=` → `Ordering`、`== !=` → `Equality`、`&& \|\|` → `Logical` | **Missing**: shift の種別が無い |
| 同 `:1004-1005` | `BinaryKind::of(operator).unwrap_or_else(\|\| unreachable!(...))` | **Constraint**: 新演算子を parser が通した時点で種別を足さないと panic する。字句・構文と型検査を同じ波で変える必要がある |
| 同 `:1134-1141` `checked_op_of` | `unreachable!("`{other}` is not a checked binary operator")` | **Constraint**: 同上 |
| 同 `:853-860` `accepts` | 種別ごとに受理する型を判定。`Remainder` は `is_integer()` | **Constraint**: shift は `Remainder` と同じ整数限定で足りる |
| 同 `:863-868` `result` | 種別から式の型を決める。`Arithmetic`/`Remainder` はオペランド型 | **Constraint**: shift も左オペランド型を返す。ただし現在の `result(operand)` は「左右が同型」を前提に 1 引数しか取らない。左右異型を許す案（`SHIFT-OPERAND-TYPE`）を採るとこの signature が変わる |
| 同 `:1177-1180` | `left_type != right_type` で型不一致診断 | **Constraint**: 左右同型の案ならそのまま流用できる |
| 同 `:1250-1266` `report_zero_divisor` | 右オペランドが定数 0 ならコンパイル時診断 | **Reusable**: 定数の shift 量に対するコンパイル時診断（`SHIFT-COUNT-CONSTANT`）の型どおりの前例 |
| 同 `:28-40` `eval_integer_const` | 整数定数式の評価 | **Reusable**: shift 量の定数判定に使える。ただし `<<`/`>>` 自体を定数畳み込みするかは未定（Research Needed） |

### 検査計画と生成

| 資産 | 現状 | 判定 |
|---|---|---|
| `src/types.rs:99-115` `CheckedOp` / `ArithmeticPlan` | `Add Sub Mul Div Rem Neg` の 6 種と `(op, ty)` の組 | **Constraint**: `Shl` / `Shr` を足す形が最小。意味解析と生成の共有点という設計意図に合う |
| `src/codegen/arithmetic.rs:20-` `checked_helper` | `(plan, name, trap)` から `static inline` ヘルパ本体を組み立てる。引数と戻り値を Cyan の型にし、境界は `INT{bits}_MAX` 等の `<stdint.h>` マクロを使う | **Reusable**: この形が幅の食い違いを吸収する既存の答えである。「狭い型はCの整数拡張で `int` へ載るが、比較する境界も Cyan の型の限界マクロなので検査は常に Cyan の型の範囲に対して行われる」と同ファイルの doc comment が明記している |
| `src/cnames.rs:83-226` | `cast_helpers` / `arithmetic_helpers` / `trap` を `ValidatedProgram` から収集し、`registry.allocate` で名前を配る | **Reusable**: shift ヘルパの命名もここから受け取る。`c-target-name-safety` R2.9 が既にこれを定めている |
| `src/cnames.rs:138` `trap` | `cyan_trap` を 1 点として確保 | **Reusable**: 停止入口を共有する |
| `src/codegen/casts.rs:26-30` | `1u128 << (target_bits - 1)` 等で境界値を計算 | **Note**: これは Rust 側の計算であり生成 C には現れない。shift の実装と混同しないこと |

### 検証レーン

| レーン | 現状 | shift 追加時の影響 |
|---|---|---|
| `cargo test --all-targets` | 572 件 | 字句・構文・型検査・生成の unit test が増える |
| `tests/arith/run_arith.ps1` | 44 通り（二項 5 演算 × 8 型 + 単項マイナス × 符号付き 4 型）を生成からコンパイル・実行まで通す | 二項 2 演算 × 8 型 = 16 通り増えて 60 通りになる。`run_arith.ps1:3` の「44通り」という記述と `harness --count` の下限検査がこの数に触れる |
| `tests/snapshot/` | 56 ケース | shift ケースを追加する。**既存 56 件は変わらないことが期待値**（requirements R7.2）。prelude へ無条件にヘルパを出す実装を選ぶと 56 件全件が変わる |
| `tests/e2e/` | 56 ケース、gcc / clang × `-O0` / `-O2`、C11。予約名の版間差分は C99/C17/C23 | shift ケースを追加する。`-O2` は特に重要で、符号付き左 shift の UB は最適化器の前提として表面化する |
| `tests/run_compact.ps1` | 10 レーンの一括入口 | 変更不要 |

## 要件と資産の対応

| 要件 | 必要な資産 | 状態 |
|---|---|---|
| R1.1 `<<` / `>>` の受理 | lexer トークン、`TokenType`、`get_precedence` | **Missing** |
| R1.2 整数型限定 | `BinaryKind::accepts` | **Reusable**（`Remainder` と同形） |
| R1.3-1.4 結果は Cyan の左オペランド型 | `BinaryKind::result`、`checked_helper` の戻り値キャスト | **Reusable**（signature 変更の可能性は `SHIFT-OPERAND-TYPE` 依存） |
| R1.5-1.7 結合の強さ | `Precedence` へ 1 段挿入 | **Missing**、機構は既存 |
| R1.8 ビット論理演算を導入しない | -- | **Constraint**（`SHIFT-SCOPE`） |
| R1.9 左右同型 | `left_type != right_type` 診断 | **Reusable** |
| R2.1-2.2 shift 量の実行時検査 | `ArithmeticPlan`、shift 用 `checked_helper` | **Missing**（ヘルパ本体のみ） |
| R2.3 幅は Cyan の型の幅 | `integer_bits`、`<stdint.h>` 境界マクロ | **Reusable** |
| R2.5 定数 shift 量のコンパイル時診断 | `eval_integer_const`、`report_zero_divisor` の形 | **Reusable** |
| R3 左 shift の値 | shift 用ヘルパ本体 | **Missing**、方式は `SHIFT-LEFT-MODEL` 依存 |
| R4 右 shift の値 | shift 用ヘルパ本体 | **Missing**、方式は `SHIFT-RIGHT-NEGATIVE` 依存 |
| R5 停止の意味 | `cnames` の `trap` 1 点 | **Reusable** |
| R6 評価順序と回数 | `checked-integer-arithmetic` が確立した一時変数＋コンマ演算子の順序点 | **Reusable** |
| R7 既存の維持 | snapshot 56 / e2e 56 / arith 44 | **Reusable**、R7.2 の文字単位一致がヘルパ出力条件を縛る |

## 実装方式の選択肢

### Option A: `CheckedOp` を拡張する（既存 module を延長）

`CheckedOp` へ `Shl` / `Shr` を足し、`checked_helper` の `match (plan.op, signed)` へ
分岐を足す。`BinaryKind` へ `Shift` を足す。

- ✅ 命名、検査計画の受け渡し、停止入口、harness の枠組みをそのまま使える
- ✅ 診断・生成の経路が 1 本に保たれ、利用者から見て停止の意味が 1 種類のまま
- ✅ `codegen-modularization` が切り出した `codegen/arithmetic.rs` の責務に素直に収まる
- ❌ `checked_helper` が既に 6 演算 × 符号 2 通りの分岐を持ち、shift で 2 演算増える。
  shift のヘルパは引数 2 個の型が同じでも検査の形が算術と違う（幅の検査がある）ため、
  1 関数の分岐が読みにくくなる
- ❌ `ArithmeticPlan` という名前が shift を含むと実態とずれる

### Option B: shift 専用の計画と生成 module を作る

`ShiftPlan` と `codegen/shift.rs` を新設し、`ArithmeticPlan` とは別経路にする。

- ✅ `checked_helper` を触らないので既存 44 通りの harness へ影響しない
- ✅ shift 固有の検査（幅、shift 量の符号）を 1 箇所に集められる
- ❌ 停止入口・命名・評価順序の規則を 2 経路が共有するので、規則の写しが増える
- ❌ `codegen-modularization` は「結合度を再計測してから分割を判断する」方針であり、
  新しい子 module の追加は同 spec の判断待ちの領域へ踏み込む
- ❌ 検査計画の型が 2 つになり、`ValidatedProgram` の収集と `cnames` の配布も 2 系統になる

### Option C: 計画は共有、生成だけ分ける（Hybrid）

`CheckedOp` へ `Shl` / `Shr` を足して計画と命名は Option A のまま共有し、ヘルパ本体の
組み立てだけ `checked_helper` から別関数（同一 module 内）へ分ける。

- ✅ 共有すべきもの（停止入口、命名、評価順序、harness の枠組み）を 1 本に保つ
- ✅ shift 固有の検査の形を独立した関数に置けるので、算術側の分岐が増えない
- ✅ `codegen-modularization` の「まず切り出し、結合度を測ってから分割」に沿う
- ❌ `ArithmeticPlan` の名前のずれは残る
- ❌ harness の表は 44 → 60 へ拡張するので、`run_arith.ps1` の件数記述に触れる

**design フェーズへの推奨**: Option C から検討する。共有すべき契約（停止の意味、命名、
評価順序）が `checked-integer-arithmetic` で 1 点へ集約済みであり、それを 2 経路へ
割るのは同 spec の成果を崩す。一方で shift の検査は算術と形が違うので、本体の分離は
読みやすさに効く。ただしこれは分析であって決定ではない。

## 工数と risk

- **工数: M（3〜7 日）**。字句・構文・優先順位は既存機構への追加で小さい。型検査は
  `BinaryKind` の 1 種別追加だが、`unreachable!` を持つ分岐を漏れなく更新する必要がある。
  生成は shift 2 種 × 8 型のヘルパと harness 16 通りの追加。検証は 4 コンパイラ構成 ×
  2 最適化レベルで、既存レーンへケースを足すだけである。
- **risk: Medium**。技術的な未知は小さいが、意味の選択が 8 件未承認（うち
  `SHIFT-TRAP-SHARING` は形式上のゲート）であり、そのうち
  `SHIFT-LEFT-MODEL` と `SHIFT-OPERAND-TYPE` は要件の形そのものを変える。
  承認前に実装へ進むと手戻りが大きい。
  - **High に振れる条件**: `SHIFT-OPERAND-TYPE` で左右異型を許す案が選ばれると、
    `BinaryKind::result` の signature、型不一致診断、検査計画の型の組が変わり、
    `core-type-checking-and-inference` の「暗黙変換は一律禁止」への明示的な例外を
    要件化する必要が生じる。
  - **Low に振れる条件**: 推奨案（左右同型、算術左 shift、算術右 shift、定数は
    コンパイル時診断）がそのまま承認されれば、既存パターンの延長だけで閉じる。

## Research Needed

design フェーズへ持ち越す調査項目。要件の選択とは独立している。

1. **符号付き左 shift の移植可能な生成方式**。C は符号付き負値の左 shift を無条件に UB と
   するため（C11 6.5.7p4）、`SHIFT-LEFT-MODEL` で算術モデルを採ると、生成 C は符号付き
   オペランドに対して `<<` を直接使えない。符号なしへ変換して shift し戻す方式、乗算
   （`E1 * 2^E2`）へ落とす方式、条件分岐で符号を分ける方式のどれが `-O2` で正しく、
   かつ原則 6「Readable Generated Code」を保つかを実測する。
2. **負値の右 shift の移植可能な生成方式**。C は処理系定義なので（C11 6.5.7p5）、
   gcc / clang が算術 shift を選ぶことを証拠にできない。負値を分けて
   `-((-E1 - 1) >> E2) - 1` 等の恒等式で表す方式、除算へ落とす方式のコストを測る。
   除算へ落とす場合は `checked-integer-arithmetic` のゼロ除算検査と `MIN / -1` 検査へ
   不要な停止経路を持ち込まないことを確認する。
3. **shift 量の型が狭い場合のヘルパ signature**。`u8 << u8` のヘルパは shift 量の引数も
   `u8` で受けることになるが、C 側で `<<` へ渡す前に幅の検査を済ませている前提が要る。
   既存 `checked_helper` の引数キャスト方針との整合を確認する。
4. **`<<` / `>>` の定数畳み込みの範囲**。`eval_integer_const` へ shift を足すかどうか。
   足さない場合、`1 << 3` のような定数式が実行時ヘルパを通ることになり、
   原則 8「Compile-time capability」との整合が論点になる。足す場合は
   `core-type-checking-and-inference` が定めた定数式の範囲を広げることになるので、
   requirements の Adjacent expectations（範囲を広げない）と矛盾しないか確認する。
5. **`>>` トークンと入れ子ジェネリクスの衝突**。単相化ジェネリクスが入ると
   `Vec<Vec<T>>` の閉じ括弧が `>>` として字句解析される。Rust は token splitting で、
   C++ は C++11 で文法側の特例で解決した。ジェネリクスは本 roadmap のスコープ外だが、
   `>>` を 1 トークンにする決定は将来その解決方式を強制する。字句解析器の設計で
   どちらの逃げ道を残すかを記録する。
6. **`run_arith.ps1` の件数記述**。同ファイル 3 行目が「44通り」を固定文字列で持ち、
   `harness --count` の下限検査もある。60 通りへの変更を同じ波で行う。
7. **`wrapping_shl` / `wrapping_shr` の前提**。調査済み。下記
   「`wrapping_shl` の前提と `explicit-wrapping-operations` への依存」節が持つ。

## 生成 C の忠実性に関する実測メモ

`u8` / `i8` / `u16` / `i16` について、C の判定と Cyan の判定が食い違う具体例。
いずれも C としては合法にコンパイルできてしまうので、テストで捕まえる対象である。

| Cyan の式 | C が計算する値と型 | Cyan の型で期待する扱い |
|---|---|---|
| `x: u8` の `x << 8` | `int` の幅 32 に対する合法な shift。`x` が 1 なら 256 | shift 量 8 が `u8` の幅 8 以上なので停止（R2.2） |
| `3u8 << 7` | `int` で 384 | `u8` に収まらない（R3.2 の算術モデル案では停止） |
| `1i16 << 15` | `int` で 32768 | `i16` に収まらない（同上） |
| `x: i8 = -1` の `x << 2` | 符号付き負値の左 shift は UB | `-4` は `i8` に収まるので値として定義（R3.4） |
| `x: i32 = -1` の `x >> 1` | 処理系定義。gcc / clang は `-1` | `-1`（R4.1 の負の無限大方向への丸め） |
| `x: i32 = -1` の `x / 2` | `0`（C11 6.5.5p6 の 0 方向への切り捨て） | `0`。`>>` と意図的に食い違う（R4 の注記） |

## `wrapping_shl` の前提と `explicit-wrapping-operations` への依存

`SHIFT-LEFT-MODEL` で算術モデル（候補 1）を選ぶ場合、桁が失われる左 shift の逃げ道は
`wrapping_shl` である。その逃げ道が「いつ使えるか」を決める前提を調べた。

実測はすべて `target/debug/cyanc.exe`（HEAD `b7eda92` 時点のビルド、2026-09-12 23:25）で
行った。

### 事実 1: 現在の Cyan には上位ビットを捨てる手段が 1 つも無い

`core-type-checking-and-inference` の要件は、通常の `as` を範囲検査付きとし、
「上位ビットを捨てる変換は `wrapping_*` として別の明示操作に分ける」と定めている。
実装もそうなっている。

```
let n: i32 = 300;
let x: u8 = n as u8;
```

は診断なしに通るが、生成 C は範囲検査付きヘルパを出す。

```c
static inline u8 cyan_cast_i32_to_u8(i32 cyan_value) {
    if (cyan_value < (i32)0) { cyan_trap(); }
    if (cyan_value > (i32)255) { cyan_trap(); }
    return (u8)cyan_value;
}
```

gcc `-std=c11 -O0` でビルドして実行すると終了状態は `0xC0000409`（`-1073740791`）で、
`cyan_trap` の `abort()` が発火している。**`as` は切り詰めではなく停止である。**

### 事実 2: 算術モデルが失うのは書き方であって、到達できる値ではない

算術モデルが停止させる式には、同じビット列を作る別の書き方が必ずある。
算術モデルの許容条件は「`E1 × 2^E2` がその型に収まること」なので、目的のビット列
そのものを値として持つ式は定義上その型に収まる。

| やりたいこと | 停止する書き方 | 算術モデルで通る書き方 | 結果 |
|---|---|---|---|
| `i32` の最上位ビットを立てる | `1i32 << 31`（`2147483648` が収まらない） | `-1i32 << 31`（`-2147483648`） | `i32::MIN` |
| 同上（別の書き方） | -- | `-2i32 << 30`（`-2147483648`） | `i32::MIN` |
| `u8` の最上位ビットを立てる | `3u8 << 7`（`384` が収まらない） | `1u8 << 7`（`128`） | `0x80` |

したがって「算術モデルを採ると `i32::MIN` がビット操作で作れない」は**誤りである**。
`-1i32 << 31` は算術値がちょうど `i32::MIN` なので収まり、停止しない。

算術モデルで実際に失われるのは、**桁が落ちることを前提にした書き方**だけである。

- C や Rust から移植したコードで `1 << 31`（正の 1）や `3u8 << 7` と書いてある箇所は、
  書き換えが必要になる
- 桁落ちを意図的に使うアルゴリズム（ビット回転、一部のハッシュ、固定小数の丸め）は、
  中間値が型に収まる形へ組み替えるか、`wrapping_shl` を待つ

ビットモデル（候補 2）を選ぶ場合、この書き換えは不要になる。**`SHIFT-LEFT-MODEL` の
選択と本節の同時／後続の判断は独立ではない**が、事実 2 により算術モデルを選んだ場合の
不便は「到達不能な値がある」ではなく「移植時に書き換えが要る」の水準である。

### 事実 3: `explicit-wrapping-operations` は未起票で、表面が steering の未承認ゲートにある

| 所在 | 記述 |
|---|---|
| `roadmap.md` Superseded Ownership（2 行） | 明示的 wrap は将来の `explicit-wrapping-operations`（未起票）が持つ |
| `overflow-profile-review.md` 選択ゲート | **`SG-WRAPPING-SURFACE`: 未承認**。「明示的 wrap 操作の構文、型規則、定数評価、runtime 評価を requirements で承認する」 |
| 同 未確認・別判断 | 「`wrapping_*` という名前、関数・演算子・組み込みのどれにするか、符号・幅ごとの型規則は後続 requirements で決める」 |
| 同 確認できた事実 | 「現在の言語表面には `wrapping_*` または `saturating_*` 操作がない。名前を予約する方針はあるが、API の形は未決定である」 |

つまり `wrapping_shl` は「未実装の関数」ではなく、**表面の形そのものが未承認**である。

### 事実 4: 同じ表面を待っている消費者が既に 3 系統ある

1. `wrapping_add` / `wrapping_sub` / `wrapping_mul` — `SG-OVERFLOW` の承認が
   「wrap は明示的な `wrapping_*` 演算に限る」と定めたことで必要になった
2. 上位ビットを捨てる変換 — `core-type-checking-and-inference` が `as` から分離して
   `wrapping_*` へ委譲済み
3. `wrapping_shl` / `wrapping_shr` — 本 spec が算術モデルを採る場合に必要になる

`checked_*` は `Option` を要するため後続だが、`wrapping_*` と `saturating_*` は
`Option` を待たない。

### 事実 5: 表面の実装コストは形によって大きく違う（実測）

| 候補の表面 | 実測した現在の応答 | 意味 |
|---|---|---|
| `x.wrapping_shl(2)` | `error: member access does not accept `i32`` | 構文は通るが、プリミティブ型のメソッドという**新しい言語機能**が要る。前例が無い |
| `wrapping_shl(x, 2)` | `error: undefined function `wrapping_shl`` | 既存の関数呼び出し経路と名前解決に届いている。コンパイラ提供の関数として型規則を足すだけで済む |

自由関数・組み込みの形が明らかに安い。かつ、検査を持たない演算計画として
既存の `CheckedOp` / `ArithmeticPlan` と `cnames` のヘルパ命名をそのまま再利用できる
（`ArithmeticPlan` は `(op, ResolvedType)` の組なので、ジェネリクス無しで幅ごとの
実体を配れる）。ただしこの観測はコストの比較であって、`SG-WRAPPING-SURFACE` の
結論ではない。

### 事実 6: 予約名は今も空いている（実測）

```
fn wrapping_add(a: i32, b: i32) -> i32 { return a; }
```

は診断なし・終了コード 0 で通る。`src/creserved.rs` の `RULES` に 3 接頭辞が無いためで、
`overflow-profile-review.md` は「`SG-OVERFLOW` を待たずに直せる既存規則の実装漏れ」として
`roadmap.md` の Direct Implementation Candidates へ記録している。

これは**表面の設計とは独立に先に塞げる**。塞いでおかないと、後から表面を足すときに
利用者コードが既にその名前を取っている可能性が残る。

### 同時導入と後続導入の材料

#### 案 1: 同時導入（本 spec が `wrapping_shl` / `wrapping_shr` も実装する）

- ✅ 算術モデルの逃げ道が同じ波で揃い、桁落ち前提の書き方をそのまま書ける
- ❌ `SG-WRAPPING-SURFACE` は steering が所有する未承認ゲートである。本 spec がこれを
  決めると、`wrapping_add` 系と切り詰め cast の表面まで 1 spec が先に固定することになる。
  事実 4 の他 2 系統の要件をレビューせずに表面を決める形になる
- ❌ roadmap の Boundary Strategy「承認ゲートを増やして 1 spec あたりの検証面積を
  小さく保つ」に反する。本 spec は既に字句・構文・優先順位・型検査・生成・harness 16 通り
  追加を抱えている
- ❌ 事実 6 の予約名の実装漏れも巻き込むことになる

#### 案 2: 後続導入（`explicit-wrapping-operations` を別 spec で起票する）

- ✅ 表面を 3 系統の消費者の要件で一度に決められる
- ✅ 本 spec の検証面積が小さいまま保たれる
- ❌ 算術モデルを承認する場合、逃げ道の無い期間が生じる。ただし事実 2 のとおり
  失われるのは桁落ち前提の書き方だけで、到達できる値は減らない

#### 案 3: 3 分割（推奨する検討順）

1. **予約名だけ先に塞ぐ**。事実 6 のとおり本 spec とも `SG-WRAPPING-SURFACE` とも
   独立で、roadmap が既に単独修正候補として記録している
2. **本 spec は bare な shift だけを持つ**
3. **`explicit-wrapping-operations` を起票し `SG-WRAPPING-SURFACE` を承認する**。
   消費者は `wrapping_add`/`sub`/`mul`、`wrapping_shl`/`shr`、切り詰め cast の 3 系統。
   事実 5 のコスト比較を入力にする

- ✅ 名前の占有リスクを最小のコストで先に消せる
- ✅ 表面の設計を、それを必要とする 3 系統が揃った状態で 1 度だけ行える
- ❌ 算術モデルを承認する場合、案 2 と同じ「逃げ道の無い期間」は残る

#### 判断に必要な組み合わせ

| `SHIFT-LEFT-MODEL` | 逃げ道の必要性 | 同時／後続の判断 |
|---|---|---|
| 候補 1 算術モデル | **あると望ましい**。無い期間は桁落ち前提の書き方が書けない。事実 2 のとおり到達できる値は減らない | 案 2・3 で期間を受け入れられる。案 1 は `SG-WRAPPING-SURFACE` の先取りを伴う |
| 候補 2 ビットモデル | 不要。桁落ちが bare `<<` の仕様の一部になる | `explicit-wrapping-operations` は本 spec と無関係に進められる。依存が消える |

**結論（推奨）: 後続導入（案 3）。** 算術モデルを選んだ場合でも同時導入を必要とする
根拠は無い。事実 2 により逃げ道の欠落は機能の欠落ではなく、書き方の制約だからである。
一方で同時導入は `SG-WRAPPING-SURFACE` を本 spec が先取りする承認を伴い、事実 4 の
他 2 系統の要件をレビューせずに表面を固定することになる。コストが便益を上回る。

承認時に明示すべきことは次の 1 点に絞られる。

- 算術モデル（候補 1）を選ぶ場合、`explicit-wrapping-operations` が入るまで
  **桁落ちを前提にした書き方ができない**ことを承認済みの制約とする。
  `1i32 << 31` は停止し、同じビット列は `-1i32 << 31` で書く

ビットモデル（候補 2）を選ぶ場合、この制約も依存も生じない。

案 1（同時導入）は、`SG-WRAPPING-SURFACE` を本 spec の中で承認する判断を伴うため、
steering のゲートを 1 spec が先取りしてよいかという別の承認が要る。

## 一次資料

- C99 N1256 6.5.7 Bitwise shift operators: `http://port70.net/~nsz/c/c99/n1256.html`
- C11 N1570 6.5.7 Bitwise shift operators: `http://port70.net/~nsz/c/c11/n1570.html`
- C23 N3220 6.5.8 Bitwise shift operators: `https://www.iso-9899.info/n3220.html`
  （WebFetch は 403。`curl -sSL -A "Mozilla/5.0"` で取得し、タグを落としてから読む）

上記 3 版の本文を照合した結果、規定は同一で、C23 で節番号だけが 6.5.7 から 6.5.8 へ移った。

C17 は一次資料を参照できていない。N2176 の PDF（`https://www.open-std.org/jtc1/sc22/wg14/www/docs/n2176.pdf`）は
取得できるが読み取り保護されており、`port70.net` に C17 版は無い。C99 と C23 の両端で
規定が一致しているため C17 も同一である可能性が高いが、本作業では確認していない。
C17も設計上の実行行列に含めるが、実測と本文照合を混同しない。移植性根拠を閉じる前に
6.5.7 / 6.3.1.3の節番号・本文を一次資料で確認し、出典を記録すること。
