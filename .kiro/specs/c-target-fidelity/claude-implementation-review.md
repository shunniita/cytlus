# c-target-fidelity 実装レビュー（8040dad..8ff47cc、読み取り専用）

## 状態

- レビュー種別: **読み取り専用**。共有 `src`・`tests`・steering、`spec.json` の承認状態、Git の
  index と commit は変更していない。記録先は本ファイルのみ
- 対象範囲: `8040dad..8ff47cc`（9 commit）。tasks.md の Task 1〜9 に対応する
- **判定対象外**: Task 10（掲載済み record の検査と標準検証への接続）。実装中のため、
  working tree の未 commit 分（`tests/float/FloatRelease.psm1`、`test_release.ps1`、
  `run_compact.ps1`、`test_output_contract.ps1` ほか）は一切評価していない
- レビュー時の `HEAD` は `8ff47cc`。`git status` では `src` に未 commit の変更が無く、
  範囲末尾の `src` と working tree の `src` は一致していた
- 検証環境の分離: `git archive 8ff47cc` を専用 scratchpad へ展開し、`CARGO_TARGET_DIR` を
  scratchpad 内へ向けて `cargo build --locked` した。共有 `target/` は触らず、
  Codex 側の build と lock が競合しないようにした。重いテストスイート全体は実行していない
- probe と成果物: `<scratchpad>/ctf-review/{tree,target,probe}`

## 検証方法

Cyan 入力 → 生成 C → `gcc` / `clang` × `-O0` / `-O2` でビルド → 実行し、期待値は Python の
`struct` と `fractions` で独立に計算した。生成 C の文面だけで済む項目（plan の網羅、
括弧の形）は文面も直接確認した。

### 測定上の注意（先に共有する）

Windows では `abort()` が Windows Error Reporting のダイアログで**ブロックすることがある**。
`WaitForExit` だけで判定すると、trap が正しく発火していても「HANG」と誤判定する。
本レビューでは停止と無限ループを **CPU 時間**で切り分けた（1.2 秒あたりの
`TotalProcessorTime` 増分が 400ms 超なら spin、ほぼ 0 なら trap でブロック）。

実際にこの誤判定が起きた。`while` の 2 周目で除算が zero に当たる入力を、当初
「gcc で HANG、clang で trap」と測ったが、CPU 増分 0ms で **gcc も trap 済み**だった。
Task 10 の runner で同種の観測を行うなら、timeout だけに頼らないことを勧める。

## 判定サマリ

| 攻撃対象 | 結果 |
|---|---|
| 型推論での literal 欠落 | **破れず**。12/12 の literal が exact bit 一致 |
| 型推論での演算計画欠落 | **破れず**。除算 10 箇所すべてが helper 経由 |
| 括弧削減による意味変化 | **破れず**。18/18 が期待値一致、括弧警告 0 |
| 演算ごとの丸め・contraction 抑止 | **破れず**。16/16 構成で保持 |
| 短絡と loop の評価順序 | **破れず**。`&&`・`||` の guard、loop 内 trap とも正しい |
| nested 除算の評価順序 | **破れず**。内側→外側の temp 連鎖が正しい |
| **加減乗算 operand の評価順序** | **F1: 再現する compiler 差**（下記） |

破れなかった項目にも証拠を残した。「試していない」と「試して破れなかった」は
レビューとして別物なので、後者は件数付きで下に書いてある。

## F1: 除算の停止が、加減乗算の operand に置かれると compiler 依存で起きなくなる

### 再現入力

`<scratchpad>/ctf-review/probe/p5_float_add_order.cyan`

```cyan
fn boom() -> f32 { return 1.0f32 / 0.0f32; }
fn spin() -> f32 { while true { } return 1.0f32; }
fn main() -> i32 {
    let x: f32 = boom() + spin();
    return 0;
}
```

既存の e2e ケース `62_float_left_trap_precedes_right_spin.cyan` と同じ形で、
**演算子を `/` から `+` へ変えただけ**である。

### 期待値と実測値

`boom()` の中の除算は右オペランドが `0.0f32` なので、Requirement 4 criterion 6 により
その実行経路は停止する。criterion 10 は停止結果が
「C処理系と最適化設定によって変わらず」であることを求めている。

| 入力 | gcc -O0 | gcc -O2 | clang -O0 | clang -O2 |
|---|---|---|---|---|
| `boom() + spin()`（f32） | **SPIN** | **SPIN** | trap | trap |
| `boom() + spin()`（i32 版、`p6_int_add_order.cyan`） | trap | trap | trap | trap |

SPIN は CPU 時間で確認した（1500ms 中 1500ms を消費、`spin()` が実行中）。trap は
終了状態 `0xC0000409`（`-1073740791`、Windows の `abort()`）またはダイアログでの
ブロックを CPU 時間 0 で確認した。

同じ形の整数版は 4 構成すべてで trap する。**型が `f32` か `i32` かで、停止するか
無限ループになるかが変わる。**

### 原因箇所

`src/codegen.rs` の `render_expression`、Infix の plan 分岐:

```rust
if integer.is_some() || float.is_some_and(|p| p.op == FloatOp::Div) {
    let temp = self.names.temp_at(expr.span());
    (format!("{temp} = {lhs}, {helper}({temp}, {rhs})"), Comma)
} else {
    (format!("{helper}({lhs}, {rhs})"), Postfix)
}
```

整数の全演算と浮動小数の除算は `temp = lhs, helper(temp, rhs)` を出す。コンマ演算子の
順序点（C11 6.5.17）が左→右を固定する。一方、浮動小数の加算・減算・乗算は
`helper(lhs, rhs)` を出す。C は関数呼び出しの実引数どうしの評価順序を順序付けない
（C11 6.5.2.2p10）ため、gcc は右の実引数を先に評価する。

生成 C の該当行（実測）:

```c
f32 x = cyan_float_add_f32(boom(), spin());                                  /* f32: 順序なし */
i32 x = (cyan_temp1 = boom(), cyan_checked_add_i32(cyan_temp1, spin()));     /* i32: 順序あり */
```

### 分類: 仕様違反ではない。仕様の書き方の問題として人間の判断が要る

requirements.md の Out of scope が
「浮動小数の加算、減算、乗算に左から右のoperand評価順序を**新設**すること」を明示的に
除外している。実装はこの承認済み境界に**一致している**。Task 1〜9 の欠陥ではない。

ただし次の緊張が残る。

- Requirement 4 criterion 10 は、停止結果が「C処理系と最適化設定によって変わらず」と
  読める。上の実測では、除算が加算の operand に入った瞬間にこの性質が成り立たない
- criterion 10 が「除算へ到達した実行経路」に限定されることは、本文に書かれていない
- e2e 62 のコメントは「左停止を先に行わない退行は既存runnerの5秒timeoutで失敗する」と
  書いており、除算に対しては timeout で順序を守っている。加減乗算に同じ試験は無く、
  **62 を読んだ人は保証が合成されると誤読しやすい**

判断の選択肢は 2 つある。どちらを採るかは承認者の判断である。

1. Requirement 4 に注記を足し、criterion 10 の保証を「除算のオペランド評価へ到達した
   実行経路」に限定すると明記する。実装変更は不要
2. 加減乗算の operand 順序を in scope へ移し、除算と同じ `temp = lhs, ...` 形にする。
   R5 の注記が「意味保存に必要な一時変数」を禁止していないので R5 とは衝突しないが、
   生成 C の全浮動小数演算が comma 形になり snapshot が広く変わる

## 攻撃したが破れなかった項目

### 演算計画の網羅（除算 10 箇所）

`probe/p4_div_positions.cyan` で、浮動小数除算を 10 の構文位置へ置いた。
`let` 初期化子、関数実引数、nested 除算、加算の operand、struct literal のフィールド、
配列要素、代入右辺、`if` 条件、`while` 条件。生成 C の除算 10 箇所すべてが
`cyan_float_div_f64` を経由し、生の `/` は helper 本体以外に 1 つも現れなかった。

nested 除算 `(1.0 / d) / d` の生成も正しい:

```c
f64 c = (cyan_temp2 = (cyan_temp3 = 0x10000000000000p-52,
         cyan_float_div_f64(cyan_temp3, d)), cyan_float_div_f64(cyan_temp2, d));
```

内側の除算が外側の temp へ代入される前に完了するので、R4 criteria 1〜4 を満たす。

### literal の確定値（12/12 exact）

`probe/l1_literals.cyan` と `probe/l1_check.c`。生成された hex float literal を
C で bit 列へ戻し、Python の `struct` が返す exact な IEEE bit 列と比較した。

| 入力 | 生成 C | bit 列 | 一致 |
|---|---|---|---|
| `0.1` (f64) | `0x1999999999999ap-56` | `3fb999999999999a` | ✓ |
| `-0.0` (f64) | `-0x0p+0` | `8000000000000000` | ✓ |
| `5e-324` (f64、最小 subnormal) | `0x1p-1074` | `0000000000000001` | ✓ |
| `1.7976931348623157e308` | `0x1fffffffffffffp+971` | `7fefffffffffffff` | ✓ |
| `2.2250738585072014e-308`（最小 normal） | `0x10000000000000p-1074` | `0010000000000000` | ✓ |
| `0.1` (f32) | `0xcccccdp-27f` | `3dcccccd` | ✓ |
| `-0.0` (f32) | `-0x0p+0f` | `80000000` | ✓ |
| `1e-45` (f32、最小 subnormal) | `0x1p-149f` | `00000001` | ✓ |
| `1.1754944e-38` (f32、最小 normal) | `0x800000p-149f` | `00800000` | ✓ |

負の zero と subnormal の保持（`FLOAT-EDGE`）が bit 単位で成立している。
f32 は `parse::<f32>()` で直接丸めるので二重丸めも無い。

### 演算ごとの丸めと contraction 抑止（16/16 構成）

`float_helper` が出す `volatile {ty} result = lhs {op} rhs;` が実際に効くかを、
2 つの判別ケースで確かめた。どちらも逐次丸めと一括丸めで結果が変わる。

- `probe/r1_stepwise.cyan`: `one + b + b + b`（`b = 2^-25`）。
  逐次 f32 丸めなら `1.0`、余分な精度を保つと `1.0000001192092896`
- `probe/r2_fma.cyan`: `a * b + c`（`a = b = 1.000244140625`、`c = -1.00048828125`）。
  乗算を丸めてから加算すると `0.0`、FMA へ contraction すると `5.960464477539063e-08`

`gcc` / `clang` × `-O0` / `-O2` / `-O2 -ffp-contract=fast` / `-O2 -march=x86-64-v3`
の 16 構成すべてで、要求どおりの逐次丸めの値になった。**FMA を明示的に許可した構成でも
破れない。** `volatile` 経由の store/load が contraction の境界として機能している。

### 括弧削減（18/18）

`probe/x1_parens.cyan`。plan が付かず生の中置として出るのは比較演算子と `&&`・`||`、
前置 `!`・`-` だけなので、そこへ集中して 18 式を並べ、Cyan の優先順位・結合で計算した
期待値をビットマスクで突き合わせた。

`gcc` / `clang` × `-O0` / `-O2` の 4 構成すべてで `60283` を返し期待値と一致した。
`-Wparentheses` と clang の `-Wparentheses-equality` の警告は全 probe で 0 件である
（R5 criterion 2）。

代表例（左が Cyan、右が生成 C）:

| Cyan | 生成 C | 備考 |
|---|---|---|
| `p && q \|\| r` | `(p && q) \|\| r` | 警告回避の括弧 |
| `i <= j && j >= i` | `i <= j && j >= i` | 比較は `&&` より強いので括弧不要 |
| `i < j == p` | `(i < j) == p` | 比較の入れ子に括弧 |
| `p && q == r` | `p && q == r` | Cyan と C の優先順位が一致 |
| `!!p` | `!!p` | 前置の入れ子 |

`if`・`while` の条件も二重括弧になっていない（R5 criterion 3）。

### 短絡と loop

| probe | 期待 | 実測（4 構成） |
|---|---|---|
| `s1_and_guard`: `p && (1.0 / z > 0.0)`、`p = false` | trap せず exit 7 | 一致 |
| `s2_or_guard`: `p \|\| (1.0 / z > 0.0)`、`p = true` | trap せず exit 7 | 一致 |
| `s3_while_guard`: `n < 0 && (1.0 / z > 0.0)` | trap せず exit 7 | 一致 |
| `s4_loop_traps_late`: loop 2 周目で分母が `0.0` | trap | 一致 |

除算の comma 形は `&&`・`||` の右辺に入るとき括弧で包まれる（Comma の優先順位 0 が
比較より弱いため）。短絡の内側に留まるので、左辺が false のとき除算は評価されない。

### trap entry の出し分け

`probe/y2_addonly_notrap.cyan`（加算のみ）では `cyan_trap` が 1 度も出力されず、
helper は `cyan_float_add_f32` だけになる。`-Wall -Wextra -Werror` でも
未使用 static 関数の警告が出ない。除算を含む probe では trap が出る。
`needs_trap` の条件に `plan.op == FloatOp::Div` を足した変更と、`float_helper` 側の
`trap.expect(...)` が整合している。

## 潜在的な結合（現時点では欠陥ではない）

### L1: `unreachable!("array literal requires initializer context")` の到達性が他 spec に依存する

`render_expression` の `Expression::ArrayLiteral` は `unreachable!` である。初期化子の
文脈は `generate_initializer` が別経路で処理するので、現在この分岐へは到達しない。
到達しうる 3 経路を実測したが、すべて先に診断で止まる。

| 入力 | 現在の診断 |
|---|---|
| `fn make() -> [i32; 3] { return [1,2,3]; }` | `array return type is unsupported` |
| `fn take(a: [i32; 3])` へ `take([1,2,3])` | `array parameter is unsupported` |
| `[1, 2, 3][0]` | `an array literal without a type annotation is unsupported` |

つまり `unreachable!` を守っているのは、`array-parameter-semantics`（未着手）が
将来外す予定の診断である。配列引数が入った時点で `take([1,2,3])` は
診断ではなく **panic** になる。同 spec の着手時に、この分岐を診断へ変えるか
初期化子文脈へ通すかを決める必要がある。範囲内の欠陥ではないので修正は提案しない。

### L2: `emit_float` が符号 bit を読まない

`emit_float` は仮数と指数だけを取り出し、`bits` の符号 bit を使わない。負の値は
前置 `-` が生成側で付く。これが安全なのは、`type_literal_expression` が
`token.literal`（トークン自身の字面）を渡し、単項マイナスを字面へ持ち込まないためで、
同関数のコメントもそう書いている。実測でも `-0.0` と `-0.1` が正しい bit 列になる。

現状は正しいが、将来 literal の畳み込みなどで**符号付きの bit を span へ記録する経路**が
増えると、符号が黙って落ちる。`emit_float` 側で符号 bit を出力に反映するか、
`debug_assert` で符号 bit が 0 であることを表明しておくと、この経路が塞がる。

### L3: clang の `-Wcomma` は comma 形に反応する

`-Wall` / `-Wextra` に含まれないため現行レーンには影響しない。`y1_index_comma` と
`s1_and_guard` でそれぞれ 3 件出る。将来 `-Wcomma` を追加するなら、整数演算と
浮動小数除算の comma 形が全面的に当たることを見込む必要がある。なお添字位置の
comma 形 `arr[cyan_temp0 = i, cyan_checked_add_i32(cyan_temp0, 2)]` は
C の comma 演算子として意味が正しく、`-Wall -Wextra -Werror` でも通り、
値も期待どおり（`40`）だった。

## probe 一覧

すべて `<scratchpad>/ctf-review/probe/` にある。`.cyan` が入力、`.c` が生成 C、
`.exe` が各構成のビルド結果。

| probe | 目的 |
|---|---|
| `p1_ret_array` / `p2_arg_array` / `p3_index_array_lit` | L1 の到達性 |
| `p4_div_positions` | 除算 plan の網羅（10 位置） |
| `p5_float_add_order` / `p6_int_add_order` | F1 |
| `s1_and_guard` / `s2_or_guard` / `s3_while_guard` / `s4_loop_traps_late` | 短絡と loop |
| `l1_literals` + `l1_check.c` | literal の exact bit 検証 |
| `r1_stepwise` / `r2_fma` | 逐次丸めと contraction 抑止 |
| `x1_parens` | 括弧削減の差分検証（18 式） |
| `y1_index_comma` / `y2_addonly_notrap` | 添字の comma 形、trap の出し分け |

---

# 追記: kiro-review 判定と過剰設計レビュー（2026-09-13）

前節は probe による敵対的レビューである。本節はユーザー指示により、steering
`skill-routing.md` の「主工程1つ＋観点0〜2個」に従って
主工程 `kiro-review`、観点 `ponytail-review` を適用した結果である。
対象は同じ `8040dad..8ff47cc`（Task 1〜9）で、Task 10 は判定対象外のまま、
読み取り専用である。

## Review Verdict

- VERDICT: **APPROVED**
- TASK: c-target-fidelity Task 1〜9（Task 10 は対象外）
- MECHANICAL_RESULTS:
  - Tests: **PASS（部分実行）**。隔離ツリーで `cargo test --all-targets --locked` exit 0、
    598 passed / 0 failed。`pwsh tests/snapshot/run_snapshot.ps1` exit 0、64/64 PASS。
    arith harness・gcc/clang E2E・float 認定レーン・C23 レーンは**再実行していない**
    （「重いテストスイートを Codex と並走させない」制約）。下の「検証の限界」を参照
  - TBD/TODO grep: **CLEAN**。範囲内の追加行に `TBD`・`TODO`・`FIXME`・`HACK`・`XXX` は無い
  - Secrets grep: **CLEAN**。一致したのは `token`（`Span`・`Token` のフィールド名）と
    `run_float.ps1` の `recordToken`（command テンプレートの置換子）で、秘密情報ではない
  - Static checks: **PASS**。`cargo fmt --check` exit 0、
    `cargo clippy --all-targets --locked -- -D warnings` 警告 0
  - Boundary: **WITHIN**。変更ファイルは全件 task の `_Boundary:_` に対応する（下表）
  - Boundary audit: **CLEAN**。他 spec のファイル、steering、共有設定への spillover は無い
  - RED phase: **VERIFIED**。`implementation-review.md` に Task 1〜9 それぞれの RED が
    command・exit 1・失敗件数付きで記録されている（例: Task 1「一時 flag OFF で exit 1、
    3 failed / 1 passed」、Task 5「旧 `if ((1 < 2))` で失敗」）

### 境界の対応

| 変更ファイル | 対応する `_Boundary:_` |
|---|---|
| `src/semantic/typing.rs`、`src/semantic.rs`、`src/types.rs`、`src/validated.rs` | Task 1（FloatTyping、SemanticModel、ValidatedProgram、共有 types） |
| `src/codegen/floats.rs`、`src/codegen.rs` | Task 2〜5（FloatCEmitter、CExpressionEmitter） |
| `src/cnames.rs` | Task 3・4（CNames） |
| `src/creserved.rs`、`src/semantic.rs` の `RejectedKind::Builtin` | Task 6（PreludeManifest） |
| `src/codegen/tests.rs` | 各 task の同モジュール test |
| `tests/compile.rs`、`tests/arithmetic_checks.rs` | 「既存 runner 回帰」。design 98 行が `tests/compile.rs` を公開境界 test として明記している |
| `tests/e2e/cases/57〜64`、`tests/snapshot/expected/*` | 「当該 snapshot」 |
| `tests/float/*`、`tests/parentheses/run_parentheses.ps1` | Task 5・7〜9 の fixture と runner |

`tests/compile.rs` と `tests/arithmetic_checks.rs` の差分は、括弧削減（R5）と
float helper 導入（R3）に伴う期待値更新だけである。test の意図を弱める書き換えは無い。
`float_arithmetic_and_a_comparison_keep_their_raw_c_operator` →
`float_add_uses_a_helper_and_comparison_keeps_its_operator` の改名は、
意図的な挙動変更を test 名へ反映したものとして妥当である。

## 判断チェック

### Requirements alignment

| 要件 | 判定 | 根拠 |
|---|---|---|
| 1.1・1.2（binary32/64 の形式） | 満たす | literal 12/12 が exact bit 一致（前節） |
| 2.5・2.6（決定的 hex 定数、全使用位置） | 満たす | 生成 C が `0x…p±…[f]` 形、比較・call・return・struct・配列・index・unary で保存 |
| 3.1・3.2（各演算後の丸め、contraction 抑止） | 満たす | `-ffp-contract=fast` と `-march=x86-64-v3` を含む 16 構成で逐次丸めを保持（前節） |
| 3.3〜3.15（特殊値） | 満たす（部分確認） | `±0.0`・subnormal は bit 単位で確認。NaN・無限大の分類は Task 7・8 の認定 fixture が担当し、本レビューでは再実行していない |
| 4.1〜4.5（除算の順序・単一評価・検査位置） | 満たす | 除算 10 位置すべてが `temp = lhs, helper(temp, rhs)` 形。nested は内側→外側 |
| 4.6〜4.9（±zero 分母で停止） | 満たす | helper 内 `if (rhs == 0.0)` が除算前。`s4` で loop 2 周目の停止を実測 |
| 4.10（停止入口が 1 点、置換不能） | 満たす | 整数 overflow ＋ cast ＋ float 除算を同時に含む入力で `cyan_trap` 定義が **1 件**、呼び出し 5 箇所 |
| 5.1〜5.4（括弧） | 満たす | 18 式で期待値一致、`-Wparentheses` と `-Wparentheses-equality` の警告 0 |
| 6.1〜6.4（`Unit` typedef 削除） | 満たす | 生成 C に `typedef void Unit;` が 0 件、snapshot 64 が PASS |

### Design alignment

design が指定した構造と実装が一致している。silent substitution は見つからなかった。

- design 79 行「自動変数の volatile 保存・読み戻し、comma による順序」→
  `float_helper` の `volatile {ty} result = lhs {op} rhs; return result;` と
  除算の comma lowering が一致
- design 107 行「`src/codegen/floats.rs` = FloatCEmitter」→ 同じ位置に実装
- design 186 行「5.1 → CExpressionEmitter / `render_expression`」→ 関数名まで一致
- design 222 行「欠損を f64 や raw C へ fallback しない。内部不変条件違反は既存の
  検証済み accessor と同じく panic とする」→ `SemanticModel::float_emission_at` の
  panic はこの指定どおりである。**前節 L2 で挙げた panic は design 準拠であり、欠陥ではない**

### Boundary audit

前節 L1（`unreachable!("array literal requires initializer context")` の到達性が
`array-parameter-semantics` の診断に依存する）は、tasks.md の Implementation Notes が
「既存の全配列代入は型検査を通り不適法な C brace 代入を生成する。Task 5 では専用
initializer 経路へ接続し受理と出力を保持した。**配列値の受理境界の修復は本 spec 外**」と
既に開示している。隠れた結合ではなく申告済みの範囲外事項なので、
**Boundary audit は CLEAN**、L1 の severity は `FYI` へ下げる。

### Test quality

RED 証拠が各 task にあり、実装を壊せば落ちることが示されている。加えて Task 7 の
「volatile 保存だけを除いた FMA 陰性対照が失敗することを確認できる runnable test」は、
本 range の中核機構に対する変異テストであり、scaffolding ではない。

## FINDINGS

Critical・Important は無い。

1. `Suggestion` — **e2e 62 の保証は合成されない**。前節 F1 のとおり、
   `boom() + spin()` は gcc（-O0/-O2）で spin し clang で trap する。requirements の
   Out of scope が加減乗算の operand 順序を除外しているため**仕様違反ではない**が、
   e2e 62 のコメントが timeout で除算の順序退行を捕まえる設計であるため、
   読者が保証の合成を仮定しやすい。62 の近傍に「この順序保証は除算に限る」旨の
   1 行を置くか、R4 criterion 10 の適用範囲を注記で限定することを提案する
2. `Suggestion` — **`different_association` に到達しない分岐がある**（下の過剰設計レビュー ①）
3. `FYI` — 前節 L1（配列 literal の `unreachable!`）。申告済み範囲外
4. `FYI` — 前節 L2（`emit_float` が符号 bit を読まない）。design 222 行の
   「fallback しない」方針と整合しており、現状の字面経路では符号が落ちない
5. `FYI` — 前節 L3（clang `-Wcomma`）。現行レーン外

## REMEDIATION

不要（APPROVED）。上の `Suggestion` 2 件は受入をブロックしない。

## SUMMARY

Task 1〜9 は承認済み requirements・design・task 境界に適合し、機械チェックと
判断チェックのいずれにも受入をブロックする欠陥は見つからなかった。

## 検証の限界

本判定が**再実行していない**もの。Codex と重いレーンを並走させない制約による。

- arith harness（544 件）、gcc/clang E2E（O0/O2 各 64 件）、C23 レーン、
  `tests/float/*` の認定レーン、`tests/run_compact.ps1` の 10 レーン一括
- これらは `implementation-review.md` に task ごとの exit 0 とログ path が記録されており、
  本レビューはその記録を**引用**している。独立に再現したのは
  `cargo test`（598）、snapshot（64）、および前節の gcc/clang × 16 構成 probe である
- NaN・無限大の分類（R3.9・3.10・3.14・3.15）は Task 7・8 の fixture が担当で、
  本レビューは独立検証していない

## 過剰設計レビュー（ponytail-review）

対象は本 range が追加した実装コードのみ。correctness は上の主工程が扱う。

`codegen.rs:L112-113: delete:` 到達しない親パターン 2 件。`operand(...)` の呼び出しは
親が `Binary`・`Prefix`・`Postfix`・`Assign` の 4 種だけで、`Prefix` は常に
`OperandSide::Right`、`Comma` は親として一度も渡されない。したがって
`CExprForm::Binary(_) | CExprForm::Comma => side == Right` の `Comma` 側と
`CExprForm::Assign | CExprForm::Prefix => side == Left` の `Prefix` 側はどちらも常に false。
`Binary(_) => side == Right` と `Assign => side == Left` に縮めれば、
行数は変わらないが「prefix に左オペランドがある」という誤った示唆が消える。

`codegen.rs:L19-60: 切らないことを推奨` — `CBinaryOp` の算術 variant は実際には
到達しない。全演算子を並べた入力（`w1_all_ops.cyan`）で実測したところ、整数
`+ - * / %`・単項 `-`・浮動小数 `+ - * /` はすべて helper 経由になり、raw な中置として
出るのは比較 6 種と `&&`・`||` だけだった。厳密に読めば `Mul`・`Div`・`Rem`・`Add`・`Sub`
と `precedence()` の 7・6 の腕で計 9 行削れる。**それでも削るべきではない。**
この表は R5.1 が保存を要求する C の優先順位関係そのものであり、比較演算子の
4・5 という数値は算術の 6・7 との相対でしか意味を持たない。また将来 plan の付かない
算術演算（`wrapping_*` など）が raw 描画へ来た瞬間、`from_operator` の
`unreachable!()` が panic する。副作用の無い純関数の 9 行は保険として安い。

`floats.rs:L20-22: 切らないことを推奨` — zero の早期 return 3 行は削っても動く
（subnormal 経路が `0x0p-1074` を出し、値は厳密に 0.0 で C としても合法）。
生成 C の可読性（原則 6）と snapshot の読みやすさのために残す判断が妥当である。

`typing.rs:L157-161: yagni（行数削減なし）` — `LiteralEntry` が
`emission: Option<IntegerEmission>` と `float_emission: Option<FloatEmission>` を
並べて持ち、常に一方だけが `Some` になる。1 つの enum にすれば違法状態が表現不能に
なり accessor も 1 本になるが、行数はほぼ変わらない。型の締め方の話であって
過剰設計ではないので、本 range で直す必要は無い。

net: -0 lines recommended（到達しない親パターン 2 件の削除のみ。行数は不変で、
誤った示唆が消える）。厳密なポニーテール読みなら -9 lines possible だが、
上記の理由で推奨しない。

差分 3501 行の大半は snapshot 64 件と認定 fixture である。新規実装コード自体は絞られており、
speculative な抽象・再発明・未使用の柔軟性は見つからなかった。
