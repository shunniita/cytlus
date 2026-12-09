# Design Document

## Overview

`src/stdlib/std.cyt` に次の関数を加える。コンパイラは変更しない。

```cytlus
pub fn abs<T: Copy + Ord + Neg>(x: T) -> T {
    let negated = -x;
    if x < negated { return negated; }
    return x;
}
```

- 境界の並びは `Copy + Ord + Neg`。符号なし整数は `Ord` を満たし `Neg` を満たさないので `Neg` の診断、`bool` は `Ord` の診断になる（Req 1.5、既存の記述順の規則）。
- `-x` を先に1回だけ計算する。符号付き最小値では単項 `-` の既存の検査で停止する（Req 1.3）。正の値でも `-x` を計算するが、最小値以外では停止しない。
- NaN では `x < negated` が偽で `x` を返す。`-0.0` では `-0.0 < 0.0` が偽で `-0.0` を返す。Cytlus の式ではゼロの符号を観測できない（ゼロ除算は停止する）ので、要件はゼロを返すことだけを定める。負の無限大では `-inf < inf` が真で正の無限大を返す（Req 1.4）。
- 未使用時は既存の到達可能性で具体化を出さない（Req 1.6）。`std` を参照しない入力は std-prelude により同梱 `std` を読み込まないので結果は変わらない。

## Testing Strategy

- `tests/std_abs.rs`: 6型の正・負・0、`-0.0`（結果が `0.0` と等しいこと）、NaN、無限大を gcc・clang、hosted・`--freestanding` で実行する。`i32` の最小値で停止すること。`u8`・`bool` の境界診断。未使用時に関数の数が増えないこと。
- 文書: `docs/STD.md` の掲載例を `tests/traits/docs.py` と `tests/std_core_functions/matrix.ps1` で検証する。
- 互換: `cargo test` 全件と `run_compact.ps1`。
