# Requirements Document

> 2026-09-19 に `BITWISE-PRECEDENCE` を承認した（A案。ビット演算子を比較・等値比較より強くする）。
> 承認の範囲と根拠は [`requirements-review.md`](requirements-review.md) に記録する。
> 2026-09-20 に本要件全体（R1〜R6、受入基準59件）の承認を受けた。設計・タスクの承認は含まない。

## Project Description (Input)

Cyanで固定幅整数のビット列をマスク・合成・反転したい開発者を対象とする。現在は`&`、`|`、`^`、`~`が未知文字として拒否され、導入済みの整数shiftと組み合わせたビット操作を書けない。これら4演算子を、C処理系に依存しない固定幅の意味、既存の型規則と評価順序、明確な優先順位とともに言語へ導入する。

### 現状

実測（`target/debug/cyanc.exe`、2026-09-19 に `cargo build` 後）:

| 入力 | 結果 |
|---|---|
| `let c: i32 = a & b;` | ``error: unknown character `&`` / 終了コード 1 |
| `let c: i32 = a \| b;` | ``error: unknown character `\|`` / 終了コード 1 |
| `let c: i32 = a ^ b;` | ``error: unknown character `^`` / 終了コード 1 |
| `let c: i32 = ~a;` | ``error: unknown character `~`` / 終了コード 1 |

4 演算子はいずれも字句解析で拒否される。`&&` と `||` は bool の論理演算子として既に存在し、
整数を渡すと ``error: `&&` does not accept `i32`` になる。前置 `!` も bool 専用で、
``error: `!` does not accept `i32`` を返す。

したがって本仕様は既存経路の修復ではなく、**演算子 4 個の新規導入**である。
`integer-shift-semantics` が `<<` と `>>` について確認したのと同じ性質であり、
既存の受理を狭めないという制約が無い。

### 何を変えるか

`&`、`|`、`^`、`~` を Cyan の演算子として導入する。値は Cyan の型の幅で定義し、
C の整数拡張後の幅には依存させない。他の演算子との結合の強さを決める。

## Introduction

Cyan のビット単位の論理演算は、整数型の全値について結果を定める。shift 量のような
値域の制約は無く、桁あふれも起きない。ただし生成 C では未定義動作を避ける必要がある。
閉じるべき穴は 3 つある。

1 つめは**幅**である。以下の値の比較は、実測した 32 bit の `int` と 2 の補数を用いる環境について述べる。
C は各オペランドへ整数拡張を行うため、`u8` の値は `int` として計算される。
`~` はこの差が観測できる唯一の演算子で、`~(uint8_t)3` は C では `-4`（32 bit の `int`）に
なるが、Cyan の `u8` では `252` でなければならない。`integer-shift-semantics` が
「判定に使う幅は Cyan の型の幅であり、C の整数拡張後の幅ではない」と定めたのと同じ落とし穴である。
`&`、`|`、`^` は両オペランドが同じ Cyan 型であれば拡張後も結果が元の幅に収まるため
（実測で確認済み）、値の差は生じない。

2 つめは**結合の強さ**である。C では `x & 1 == 0` が `x & (1 == 0)` と読まれる。
これは C で広く知られた落とし穴であり、gcc と clang は両方ともこの式へ警告を出す（実測）。
2026-09-19 に `BITWISE-PRECEDENCE` として、ビット演算子を比較・等値比較より強くする案を承認した。
`x & 1 == 0` は `(x & 1) == 0` と読まれる。

3 つめは**符号付き整数の表現**である。C99 と C11 は符号付き整数の表現を実装定義とし、
2 の補数のほかに 1 の補数と符号・絶対値を許している。さらに、負のゼロを支持しない処理系で
`&`、`|`、`^`、`~`、`<<`、`>>` が負のゼロを生む値を与えられた場合の動作を、明確に
**未定義**としている（C99 N1256 6.2.6.2p2-p4、C11 N1570 6.2.6.2p2-p4。いずれも一次資料で照合）。
C23 は 2 の補数を規定し、この 2 つの段落を削除した（C23 N3220 6.2.6.2p2。同じく照合）。
C17（ISO/IEC 9899:2018）の本体は読み取り手段が無いが、C23 N3220 6.2.6.2 NOTE 2 が
「この文書より前の版、具体的には ISO/IEC 9899:2018 とそれ以前は、他の符号表現も許していた」と
名指ししている。したがって C17 が他の符号表現を許すことも一次資料で確認できる。

上記 p4 の対象には `<<` と `>>` も含まれる。`integer-shift-semantics` はこの穴を、対象を
狭めることではなく、生成 C の組み方で閉じた。符号付き左 shift を符号なし型の中で行い、
法 2^W の変換と範囲内の算術だけで Cyan の値へ戻し、符号付き右 shift では `~` を使わない。
Cyan の値の定義が 2 の補数であることと、C 処理系に 2 の補数の表現を要求することは別である。
本仕様も同じ区別に従い、生成 C が C 処理系の符号表現に依存しないことを求める
（Requirement 3 criteria 9-10）。gcc と clang での実測は、その 2 つの処理系での確認であって、
C 規格全体に対する保証ではない。

`&&` と `||` は bool 専用の短絡演算子として既に存在し、本仕様はこれを変更しない。
`&` と `|` は整数専用で短絡しない。名前が似た 4 演算子が別の型と別の評価規則を持つため、
Requirement 1 と Requirement 5 でそれぞれを観測可能な形で固定する。

## Boundary Context

- **In scope**:
  - `&`、`|`、`^` の二項演算子としての導入と、`~` の前置演算子としての導入
  - 受理するオペランドの型、結果の型、左右オペランドの型の一致
  - 他の演算子との結合の強さと結合方向（`BITWISE-PRECEDENCE`）
  - Cyan の型の幅における、各演算子のビット単位の結果
  - 本仕様の演算子が停止も診断も行わないこと
  - 左右オペランドの評価回数と評価順序、および短絡しないこと
  - 本仕様が既存の受理・実行結果・生成 C を変えないこと

- **Out of scope**:
  - 複合代入 `&=`、`|=`、`^=`。Cyan には `+=` を含む複合代入が 1 つも存在しないため、
    代入演算子の一群として別に決める
  - 整数定数式の範囲を広げること。本仕様はビット演算子を定数畳み込みの対象に加えない
  - bool へのビット演算と、短絡しない論理演算子。`&&` と `||` の短絡は維持する
  - 浮動小数への本仕様の演算子の適用
  - `count_ones`、`leading_zeros` などのビット操作関数。標準ライブラリを導入する仕様が持つ
  - shift の意味。`integer-shift-semantics` が定め、実装済みである
  - 生成 C の識別子の命名（`c-target-name-safety` が持つ）
  - `i128` / `u128` へのビット演算（Phase 6 の Deferred Decision）
  - ビルド profile を選ぶコンパイラフラグ（Phase 3）

- **Adjacent expectations**:
  - 二項演算のオペランドの型が一致していることの要求は、`core-type-checking-and-inference`
    が実装した暗黙変換禁止が既に持つ。本仕様はその規則を 3 つの二項演算子へ適用する
  - サフィックス無し整数リテラルが文脈の型を取ることは steering `tech.md` の
    Unsuffixed Literal Typing が定める。`x: u8` に対する `x & 3` の `3` はこの規則で `u8` になる
  - 評価の順序と回数は steering `tech.md` の Evaluation Order（`EO-POLICY`）が言語全体の規則として
    定める。本仕様はそれを 3 つの二項演算子と 1 つの前置演算子へ適用する
  - 生成 C が保存すべき括弧の条件は `c-target-fidelity` の Requirement 5 が定める。本仕様は
    同要件の対象へ新しい演算子を加えるのであって、条件そのものを変更しない
  - 本仕様は実行時の停止を新設しないため、`checked-integer-arithmetic` の停止入口を
    利用しない。shift 量の検査による停止は shift 式の側に属し、本仕様は変更しない
  - 本仕様がコンパイラ導入識別子を必要とする場合、`c-target-name-safety` の
    Requirement 2 criterion 9 が定める命名レジストリから名前を受け取り、命名規則を自前で持たない
  - C 処理系の符号表現に依存しない生成 C を組む手法は `integer-shift-semantics` が
    shift について確立した。本仕様は同じ水準（Requirement 3 criteria 9-10）を要求するが、
    具体的な組み方は設計で決める。本仕様は対象 C 処理系への新しい制限を設けない

## Requirements

### Requirement 1: ビット演算子の導入と型

**Objective:** As a Cyan を書く開発者, I want ビット列を直接扱う演算子が言語にあること, so that マスク・合成・反転を Cyan の中で書ける

#### Acceptance Criteria

1. The Cyan Compiler shall ビット積を `&`、ビット和を `|`、排他的ビット和を `^` として、二項演算子として受理する
2. The Cyan Compiler shall ビット反転を `~` として、前置演算子として受理する
3. If `&`、`|`、`^` のどちらかのオペランドの型が整数型でないとき, then the Cyan Compiler shall 診断を報告し、C を出力しない
4. If `~` のオペランドの型が整数型でないとき, then the Cyan Compiler shall 診断を報告し、C を出力しない
5. If `&`、`|`、`^` の右オペランドの型が左オペランドの型と異なるとき, then the Cyan Compiler shall `core-type-checking-and-inference` が定めた型不一致の診断を報告し、C を出力しない
6. The Cyan Compiler shall `&`、`|`、`^` の式全体の型を、左オペランドの Cyan の型と同じにする
7. The Cyan Compiler shall `~` の式全体の型を、そのオペランドの Cyan の型と同じにする
8. The Cyan Compiler shall criteria 6-7 の型を、C の整数拡張後の型によって変えない
9. If `&`、`|`、`^` の両オペランドの型が `bool` であるとき, then the Cyan Compiler shall 診断を報告し、短絡しない論理演算として受理しない
10. The Cyan Compiler shall `&&`、`||`、`!` の受理する型を bool のままとし、整数を受理するように変えない

criterion 9 は criteria 3-4 の一般規則だけでは足りない箇所を埋める。C、Java、Rust は
`&`、`|`、`^` を bool にも許し、短絡しない論理演算として使う。これらの言語から来た読み手には
bool が「整数型でないオペランド」ではなく「別の正当な用法」に見える。承認済みの
「同一整数型のみ」に従って拒否することを、用法の側から明示する。
受理してしまうと、`&&` を `&` と書き間違えたコードが型検査を通り、短絡の有無だけが静かに変わる。

criterion 8 が必要なのは、C が単項演算子のオペランドへ整数拡張を行い、結果の型を拡張後の型と
するためである。`x: u8` に対する `~x` の C 上の型は `int` だが、Cyan 上の型は `u8` である。
gcc と clang で `~(uint8_t)3` が `-4` になることを実測で確認した。C 規格の該当段落は
一次資料で照合していない。値の差は Requirement 3 criterion 5 が扱う。

criterion 10 は本仕様が既存の論理演算子へ触れないことを観測可能にする。`&` と `|` を単独の
トークンとして導入するため、`a && b` が `&` 2 個として読まれ、意味が短絡から非短絡へ
静かに変わる事故が起こりうる。`&&` と `||` を 1 つのトークンとして読み続けることを固定する。

### Requirement 2: 他の演算子との結合の強さ

**Objective:** As a Cyan を書く開発者, I want ビットマスクの判定を括弧なしで意図どおりに書けること, so that C で繰り返されてきた優先順位の誤りを踏まない

#### Acceptance Criteria

1. The Cyan Compiler shall `&`、`|`、`^` の結合の強さを、shift (`<<`、`>>`) より弱く、比較 (`<`、`<=`、`>`、`>=`) より強くする（`BITWISE-PRECEDENCE`）
2. The Cyan Compiler shall `&` を `^` より強く、`^` を `|` より強くする（`BITWISE-PRECEDENCE`）
3. The Cyan Compiler shall `&`、`|`、`^` を左結合とする
4. The Cyan Compiler shall `~` の結合の強さを、既存の前置演算子 `-` および `!` と同じにする（`BITWISE-PRECEDENCE`）
5. When `2 & 3 == 2` を評価するとき, the Cyan Compiler shall `true` を結果とする（`BITWISE-PRECEDENCE`）
6. When `6 ^ 3 == 5` を評価するとき, the Cyan Compiler shall `true` を結果とする（`BITWISE-PRECEDENCE`）
7. When `4 | 2 == 6` を評価するとき, the Cyan Compiler shall `true` を結果とする（`BITWISE-PRECEDENCE`）
8. When `1 & 3 < 2` を評価するとき, the Cyan Compiler shall `true` を結果とする（`BITWISE-PRECEDENCE`）
9. When `6 & 3 | 8` を評価するとき, the Cyan Compiler shall `10` を結果とする（`BITWISE-PRECEDENCE`）
10. When `6 & 3 ^ 1` を評価するとき, the Cyan Compiler shall `3` を結果とする（`BITWISE-PRECEDENCE`）
11. When `1 ^ 1 | 1` を評価するとき, the Cyan Compiler shall `1` を結果とする（`BITWISE-PRECEDENCE`）
12. When `1 + 1 & 1` を評価するとき, the Cyan Compiler shall `0` を結果とする（`BITWISE-PRECEDENCE`）
13. When `1 << 2 & 3` を評価するとき, the Cyan Compiler shall `0` を結果とする（`BITWISE-PRECEDENCE`）
14. When `~0i32 & 255` を評価するとき, the Cyan Compiler shall `255` を結果とする（`BITWISE-PRECEDENCE`）
15. The Cyan Compiler shall `&`、`^`、`|` のそれぞれについて、`a op b op c` の構文木を `(a op b) op c` の形にする

criteria 5-14 は観測可能な形で結合の強さを固定する。criteria 1-4 だけでは実装者が C の規則を
採ったか本仕様の規則を採ったか判別できない。criteria 5-8 は 3 つの二項ビット演算子それぞれと、
等値比較・順序比較の両方について、この差を観測できるようにしてある。C では criterion 5 の
`2 & 3 == 2` が `2 & (3 == 2)` と読まれ、右オペランドが bool になるため
Requirement 1 criterion 3 の診断になる。本仕様では `(2 & 3) == 2` と読まれ `true` になる。
criteria 6-8 も同様に、C の規則では診断、本仕様では `true` になる。

criteria 9-14 の値はすべて、対応する順位を入れ替えると別の値になる。値が一致してしまう
組み合わせは誤った実装を検出できないため、受入基準に置かない。

| 基準 | 本仕様の読み | 順位を入れ替えた読み |
|---|---|---|
| 9 | `(6 & 3) \| 8` = 10 | `6 & (3 \| 8)` = 2 |
| 10 | `(6 & 3) ^ 1` = 3 | `6 & (3 ^ 1)` = 2 |
| 11 | `(1 ^ 1) \| 1` = 1 | `1 ^ (1 \| 1)` = 0 |
| 12 | `(1 + 1) & 1` = 0 | `1 + (1 & 1)` = 2 |
| 13 | `(1 << 2) & 3` = 0 | `1 << (2 & 3)` = 4 |
| 14 | `(~0i32) & 255` = 255 | `~(0i32 & 255)` = -1 |

criterion 15 は criterion 3 の左結合を固定する。`&`、`^`、`|` はいずれも結合的なので、
値では結合方向を観測できない。`1 ^ 2 ^ 3` は左結合でも右結合でも `0` になる。
結合方向は構文木の形で確認する。生成 C の括弧は Requirement 6 criterion 4 に従う。
`integer-shift-semantics` も shift の結合方向を、値ではなく解釈の形で固定している。

`BITWISE-PRECEDENCE` の採用により、高い順の全体は次のとおりになる。

| 順位 | 演算子 |
|---|---|
| 1 | 関数呼び出し `()`、メンバアクセス `.`、配列アクセス `[]` |
| 2 | 前置 `-`、`!`、`~` |
| 3 | 明示変換 `as` |
| 4 | `*`、`/`、`%` |
| 5 | `+`、`-` |
| 6 | `<<`、`>>` |
| 7 | `&` |
| 8 | `^` |
| 9 | `\|` |
| 10 | `<`、`<=`、`>`、`>=` |
| 11 | `==`、`!=` |
| 12 | `&&` |
| 13 | `\|\|` |
| 14 | 代入 `=` |

順位 6 までは既存の規則であり、本仕様は変更しない。本仕様が決めたのは順位 7〜9 の位置だけである。
`&` `^` `|` の相対順（順位 7〜9）と shift との関係（順位 6 が強い）は C と Rust で一致しており、
選択の対象ではなかった。選択したのは順位 7〜9 を順位 10〜11 より強くしたことである。

### Requirement 3: ビット単位の値と幅

**Objective:** As a Cyan を書く開発者, I want 演算の結果が型の幅で決まること, so that 狭い型でも C 処理系の整数拡張に結果を左右されない

#### Acceptance Criteria

1. The Cyan Compiler shall `a & b` の結果を、幅 `W` のビット列の各位について、両方が 1 なら 1、それ以外は 0 とする
2. The Cyan Compiler shall `a | b` の結果を、幅 `W` のビット列の各位について、少なくとも一方が 1 なら 1、それ以外は 0 とする
3. The Cyan Compiler shall `a ^ b` の結果を、幅 `W` のビット列の各位について、ちょうど一方が 1 なら 1、それ以外は 0 とする
4. The Cyan Compiler shall `~a` の結果を、幅 `W` のビット列の各位を反転した値とする
5. The Cyan Compiler shall criteria 1-4 の `W` を、オペランドの Cyan の型のビット数とし、C の整数拡張後のビット数によって変えない
6. The Cyan Compiler shall 符号付きのオペランドと結果を、幅 `W` の 2 の補数ビット列として扱う
7. The Cyan Compiler shall criteria 1-6 を `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` のすべてに適用する
8. The Cyan Compiler shall criteria 1-7 の結果を、C 処理系と最適化設定によって変えない
9. The Cyan Compiler shall criteria 1-7 の結果を、C 処理系が符号付き整数へ用いる表現によって変えない
10. The Cyan Compiler shall criteria 1-7 の結果を、C 処理系が負のゼロを支持するかどうかによって変えない

criteria 1-4 はビット列の定義であり、生成 C の計算手順を指定しない。

criterion 6 は **Cyan の値の定義**である。Cyan の符号付き整数の値がどうビット列に対応するかを
定めるものであって、C 処理系に 2 の補数の表現を要求するものではない。この 2 つは別の契約である。

criteria 9-10 は、Introduction の 3 つめの穴を閉じる。C99 と C11 は符号付き整数の表現を
実装定義とし、負のゼロを支持しない処理系で `&`、`|`、`^`、`~`、`<<`、`>>` が負のゼロを生む値を
与えられた場合の動作を未定義としている。criteria 9-10 は、生成 C がこの未定義動作へ
依存しないことを求める。対象を 2 の補数の C 処理系へ狭めることでは満たさない。

これは `integer-shift-semantics` が shift について既に達成している水準である。同 spec の
設計は、符号付き左 shift を符号なし型の中で行って法 2^W の変換（C11 6.3.1.3p2）と
範囲内の算術だけで Cyan の値へ戻し、符号付き右 shift では `~` を使わず恒等式で負値を扱う。
生成された helper は負の符号付き値を直接 shift せず、範囲外の符号なしから
符号付きへの変換も行わない（実測で確認）。その結果、同 spec のビットモデルは
2 の補数以外の表現でも成り立つ。本仕様も同じ水準を要求する。

満たし方は設計で決める。`&`、`|`、`^` は、非負の値どうしに適用される限り負のゼロを生まない。
`~` だけは全ビットが 1 になる結果を作りうるため、別の扱いが要る可能性がある。

criterion 5 は整数拡張による幅の差を扱う。実測環境（32 bit の `int`、2 の補数）では、
`~(uint8_t)3` が `-4` になるが、Cyan の `u8` では `252` である。
同環境では `&`、`|`、`^` は左右が同じ Cyan 型であれば、C の整数拡張を経ても結果が
元の幅に収まるため値の差は生じない。それでも criterion 5 は 4 演算子すべてに適用する。
この実測だけで他の符号表現での正しさは示せないため、criteria 9-10 も満たす必要がある。

| 式 | 結果 | 確認する境界 |
|---|---|---|
| `~3u8` | `252u8` | 符号なしの狭い型。C の整数拡張では `-4` |
| `~0u8` | `255u8` | 全ビットが 1 になる |
| `~0i32` | `-1i32` | 符号付きで全ビットが 1 |
| `~(-128i8)` | `127i8` | 符号付き最小値。単項 `-` と違い停止しない |
| `~(-1i8)` | `0i8` | 反転して 0 になる |
| `-1i32 & 255` | `255i32` | 負値のビット列をマスクする |
| `-1i8 & -2i8` | `-2i8` | 符号付き同士で結果も負 |
| `-128i8 ^ 127i8` | `-1i8` | 符号ビットを含む排他的ビット和 |

### Requirement 4: 停止と診断を行わないこと

**Objective:** As a Cyan を書く開発者, I want ビット演算が値を理由に止まらないこと, so that マスク処理へ検査の分岐が入らない

#### Acceptance Criteria

1. The Cyan Compiler shall `&`、`|`、`^`、`~` の結果の値を理由に、実行経路を停止させない
2. The Cyan Compiler shall `&`、`|`、`^`、`~` のオペランドの値を理由に、実行経路を停止させない
3. The Cyan Compiler shall 符号の変化、または符号付き最小値のオペランドを理由に、実行経路を停止させない
4. The Cyan Compiler shall criteria 1-3 に該当する式を、その値を理由にコンパイル時に拒否しない
5. The Cyan Compiler shall ビット演算子を含む式を整数定数式の範囲へ加えない
6. When 既存の型検査を通過する shift の右オペランドがビット演算子を含む式であるとき, the Cyan Compiler shall その shift 量を `integer-shift-semantics` が定める実行時の検査で扱い、値域外になり得ることを理由にコンパイル時に拒否しない
7. The Cyan Compiler shall criterion 6 を、`integer-shift-semantics` が定めた左右同型の規則に違反する式へ適用しない
8. The Cyan Compiler shall `checked-integer-arithmetic` が定めた `+`、`-`、`*`、単項 `-`、`/`、`%` の検査と停止を変えない
9. The Cyan Compiler shall `integer-shift-semantics` が定めた shift 量の検査と停止を変えない

criterion 3 は単項 `-` との差を固定する。`-(-128i8)` は `i8` で表現できないため
`checked-integer-arithmetic` の規則で停止するが、`~(-128i8)` は `127i8` であって停止しない。
ビット反転に桁あふれは無い。

criteria 5-7 は、承認済みの「新たな定数畳み込みは対象外」を観測可能にしたものである。
`1i8 << (8 & 15)` は shift 量が `8` で `i8` の幅以上だが、`8 & 15` が整数定数式でないため
`integer-shift-semantics` の Requirement 2 criterion 5 が定めるコンパイル時診断にはならず、
同 Requirement criteria 1-2 の実行時の検査で停止する。

criterion 7 は criterion 6 の範囲を限る。criterion 6 は「値域外になり得ること」を理由とする
コンパイル時の拒否だけを禁じるのであって、他の理由による拒否まで禁じない。
`1i8 << (1u8 & 1u8)` は shift 量の型が `u8` で左オペランドの `i8` と異なるため、
`integer-shift-semantics` の Requirement 1 criterion 9（左右同型）の診断で拒否される。
criterion 7 は、criterion 6 の「既存の型検査を通過する」という適用条件を明示し直している。
この 2 つは対にして検証できる。`1i8 << (1u8 & 1u8)` はコンパイル時に拒否され、
`1i8 << (8 & 15)` は C を出力して実行時に停止する。

これは本仕様が新たに持ち込む不整合ではない。現在の整数定数式の範囲はリテラルに限られており、
`1i8 << 8` と `1i8 << -1` はコンパイル時診断になる一方、`1i8 << (4 + 4)` は診断なしに通って
実行時の検査へ回る（いずれも実測）。ビット演算子は既存の `+` と同じ扱いになる。
定数畳み込みを後から広げる道は残るが、本仕様では広げない。広げる場合は `+` を含む既存の式も
同時に変わるため、本仕様ではなく定数式の範囲を決める作業として扱う。

### Requirement 5: オペランドの評価回数と評価順序

**Objective:** As a Cyan を書く開発者, I want ビット演算のオペランドが必ず評価されること, so that 名前の似た `&&` と `&` を取り違えたときに評価の有無が静かに変わらない

#### Acceptance Criteria

1. When `&`、`|`、`^` を評価するとき, the Cyan Compiler shall 左オペランドを先に評価する
2. When 左オペランドの評価が正常に完了したとき, the Cyan Compiler shall 続けて右オペランドを評価する
3. The Cyan Compiler shall 左オペランドの値にかかわらず右オペランドを評価し、`&`、`|`、`^` を短絡させない
4. When 演算へ到達したとき, the Cyan Compiler shall 各オペランドがそれぞれちょうど 1 回だけ評価済みであるようにする
5. If 左オペランドの評価中に停止が起きたとき, then the Cyan Compiler shall 右オペランドを評価しない
6. When `~` を評価するとき, the Cyan Compiler shall そのオペランドをちょうど 1 回評価する
7. The Cyan Compiler shall criteria 1-6 を、本仕様の演算子が他の演算と入れ子になっている場合にも各段について守る
8. The Cyan Compiler shall 評価の回数と順序を、C 処理系と最適化設定によって変えない
9. The Cyan Compiler shall `&&` と `||` の短絡を維持する

criteria 1-2 と 4-8 は `EO-POLICY` を本仕様の演算子へ適用した受入基準であり、本仕様独自の
順序規則ではない。C は `&`、`|`、`^` の部分式の評価順序を順序付けない。

criterion 3 が本 Requirement 固有の部分である。`0 & f()` は結果が必ず 0 になるが、`f()` は
評価される。`f()` が停止するなら停止する。criterion 9 と対にすることで、`&` と `&&` の違いが
型だけでなく評価にも現れることを固定する。criterion 5 は criterion 3 と矛盾しない。
左が停止した時点でその実行経路は継続しないためである。

### Requirement 6: 既存の受理と生成 C の維持

**Objective:** As a Cyan コンパイラを利用する開発者, I want 本仕様の追加が既存の結果を変えないこと, so that 対象外のソースを同じ結果でコンパイルできる

#### Acceptance Criteria

1. When リポジトリに含まれる既存の E2E テスト入力の Cyan ソースをコンパイルするとき, the Cyan Compiler shall それらすべてを診断なしに受理し、同じ終了コードで実行できる C コードを生成する
2. The Cyan Compiler shall 本仕様の演算子を含まないプログラムの生成 C を、本仕様の追加によって変えない
3. The Cyan Compiler shall `core-type-checking-and-inference` が定めた型検査の受理と拒否を、本仕様の演算子を含まない式について変えない
4. The Cyan Compiler shall 本仕様の演算子を含む式の生成 C について、`c-target-fidelity` の Requirement 5 が定める括弧の条件を満たす
5. When 本仕様の演算子を含むプログラムの生成 C を gcc と clang でコンパイルするとき, the Cyan Compiler shall 括弧に関する警告が出ない C を出力する
6. The Cyan Compiler shall criterion 5 の生成 C の値を、Cyan 上の結合の強さと結合方向どおりにする

criterion 2 は生成 C の文字単位の一致を求めている。本仕様の演算子は現在どの fixture にも
現れないため、既存 snapshot が変わる理由が無い。変わった場合は本仕様が意図しない経路へ
触れた徴候である。ヘルパを prelude へ無条件に出力する実装を選んだ場合はこの criterion を
満たせない。その場合は設計で「本仕様の演算子を含むプログラムだけがヘルパを持つ」ことを示す
必要がある。`integer-shift-semantics` と `checked-integer-arithmetic` が未使用のヘルパを
抑止した判断と同じ形である。

criteria 4-5 が必要なのは、C の優先順位が本仕様と異なるため、生成 C に括弧が要る箇所が
新たに生じるからである。実測では、gcc と clang は次の形すべてへ括弧の警告を出す
（`-Wall -Wextra -Wparentheses`、clang は `-Wparentheses-equality` を追加）。

| C の式 | 警告 |
|---|---|
| `x & 1 == 0` | gcc・clang とも警告 |
| `a == b & c` | gcc・clang とも警告 |
| `a & b \| c` | gcc・clang とも警告 |
| `a ^ b \| c` | gcc・clang とも警告 |
| `a & b ^ c` | gcc・clang とも警告 |
| `a << b \| c` | 警告なし |
| `(a & b) \| c` | 警告なし |

このため、生成 C はビット演算子と比較が混在する式と、異なるビット演算子が入れ子になる式へ
括弧を置く。本仕様の結合の強さを C と同じにしても、これらの括弧は同じだけ必要になる。
生成 C の括弧の数は `BITWISE-PRECEDENCE` の選択理由にならない。この点は
`integer-shift-semantics` の `SHIFT-PRECEDENCE` と異なる。shift は C と同じ結合の強さを採ることで
追加の括弧を避けられたが、ビット演算子ではどちらを選んでも括弧が必要になる。

criteria 5-6 は既存の parentheses 検証 lane（`tests/parentheses/`）と同じ警告フラグを想定している。
同 lane は現在、算術・浮動小数・比較・論理の組み合わせを対象としており、shift とビット演算子は
含まれていない。本仕様の演算子を同 lane へ加えるか、別の検証で criteria 5-6 を満たすかは
設計とタスクで決める。
