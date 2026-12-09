# Requirements Document

## Introduction

[float-pattern-approx](../float-pattern-approx/requirements.md) で追加した `std.approx_eq` の利用ガイドは、相対誤差で比べるときは値の大きさを掛けた許容誤差を渡すよう案内している。しかし同梱 `std` には絶対値を求める関数が無く、利用者は `if x < 0.0 { -x } else { x }` を型ごとに書いている。本仕様では、同梱 `std` に汎用の絶対値関数 `std.abs::<T>(x)` を追加する。

```cytlus
fn near(a: f64, b: f64) -> bool {
    let scale = std.max::<f64>(std.abs::<f64>(a), std.abs::<f64>(b));
    return std.approx_eq::<f64>(a, b, scale * 1e-9);
}

fn main() -> i32 {
    if !near(1.0e12, 1.0e12 + 1.0) { return 1; }
    if near(1.0, 1.1) { return 2; }
    return std.abs::<i32>(-42);
}
```

この例は終了コード42で終わる。

範囲は Claude の推奨案で、正式承認は保留する（[workflow-delegation.md](workflow-delegation.md)）。

## Boundary Context

- **In scope**: 同梱 `std` への `abs` の追加、その値の規則と停止条件、文書と掲載例の検証。
- **Out of scope**: 符号なし整数の `abs`（値を変えないので提供しない）、飽和・検査付き・wrapping の絶対値、ゼロの符号の規定、整数と浮動小数点で別名の関数。
- **Adjacent expectations**: 型検査・単相化・境界検査・到達可能性・生成 C は [std-core-functions](../std-core-functions/requirements.md) と [arithmetic-bounds](../arithmetic-bounds/requirements.md) に、単項 `-` の停止条件と浮動小数点の比較は既存の具体型の規則に従う。

## Requirements

### Requirement 1: 絶対値

**Objective:** 利用者として、整数と浮動小数点の絶対値を同じ関数で求めたい。

#### Acceptance Criteria

1. The compiler shall 同梱 `std` の公開関数 `abs<T>(x: T) -> T` を提供し、型引数が `i8`・`i16`・`i32`・`i64`・`f32`・`f64` の呼び出しを受理する。
2. When `x` が負の値（`x < -x` が成り立つ値）の場合、the generated program shall `-x` を返し、それ以外は `x` をそのまま返す。
3. When `x` が符号付き整数型の最小値の場合、the generated program shall 単項 `-` の既存の規則どおり停止する。
4. When `x` が浮動小数点の NaN の場合、the generated program shall NaN を返す。正負の無限大には正の無限大を返し、正負のゼロにはゼロ（`0.0` と比較上等しい値）を返す。ゼロの符号は規定しない。
5. If 型引数が `Neg` または `Ord` を満たさない型（符号なし整数・`bool` など）の場合、the compiler shall 既存の境界違反診断を呼び出し位置に1件報告する。
6. When プログラムが `std.abs` を参照しない場合、the compiler shall 生成 C に `abs` の具体化を出力せず、開始版と同じ生成 C と診断を保つ。`std.abs` を呼ばずに名前だけ参照する入力（`let _ = std.abs;` など）は、開始版の未定義名の診断に代えて、関数を値として使えない既存の診断になる。

### Requirement 2: 文書

**Objective:** 利用者として、絶対値と相対誤差での比較の書き方を知りたい。

#### Acceptance Criteria

1. The Cytlus project shall `docs/STD.md` に `abs` の値の規則と、相対誤差で `approx_eq` を使う例を載せ、掲載例を既存の文書検査と std-core の実行行列で検証する。
