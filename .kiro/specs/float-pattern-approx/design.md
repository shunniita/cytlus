# Design Document

## Overview

浮動小数点リテラルパターンを意味解析で一律に拒否し、その照合値（`ResolvedPattern::Float`）を作らない。照合値が生まれなくなるため、網羅性・C 生成の浮動小数点専用経路を削除する。代わりに同梱 `std` に `approx_eq` を Cytlus で書き、型引数を組込み境界 `Float` で `f32`・`f64` に限る。

構文（`Pattern::Float`）は残す。構文エラーにすると「浮動小数点リテラルパターンは使えない」という理由と書き換え方を示せず、`|` や入れ子の後続パターンの解析も止まるため。

## Boundary Commitments

- 変更するのは `src/semantic/patterns.rs` の `Pattern::Float` 分岐、照合値・網羅性・C 生成の浮動小数点分岐、`src/semantic/traits.rs` と `src/semantic/typing.rs` の組込み境界表、`src/stdlib/std.cyt`、文書。
- 構文解析器、`==` などの式の型検査、浮動小数点演算の C 生成、他のリテラルパターンは変えない。

## Architecture

### 浮動小数点リテラルパターンの拒否（Req 1）

`match` の arm・`let`（`let-else`・反復変数を含む）・仮引数のパターン検査の入口で、パターン木を走査して浮動小数点リテラルごとに次の診断を1件出す。`PatternChecker::check` の `Pattern::Float` 分岐は `None` を返すだけにする。入口で走査するのは、参照仮引数のパターンや重複フィールドのように、別の誤りで検査器が子を調べない回復経路でもリテラルを拒否するため。

```text
floating-point literal patterns are not supported; bind the value and compare it in a guard, e.g. `v if std.approx_eq::<f64>(v, 0.3, 1e-9)`
```

位置は既存の `pattern_span` が返すリテラル（負号を含む）の範囲。`None` は既存の整数リテラルの値域違反と同じく「この照合値は不明」を表し、網羅性・到達性・反駁可能性の判定は照合値の欠けた `match`・`let` を判定しない既存経路に乗る（Req 1.2）。`let`・`let-else`・仮引数のパターンも同じ `PatternChecker` を通るため、同じ診断になる。`|` の各候補・入れ子の各要素は個別に検査されるので、リテラルごとに1件になる（Req 1.1）。

削除するもの:

- `ResolvedPattern::Float` と `typing::check_float_pattern_literal`、その単体テスト。
- 網羅性の `Constructor::Float`、`WitnessPattern::FloatNaN`、診断文字列化の浮動小数点分岐。照合値が無ければ浮動小数点の列は常に `by_constructor` が空で、`Wild` の証拠になる。
- C 生成の `PatternCheck::Float`。
- 浮動小数点パターンの受理を前提にした既存テスト（`tests/match_patterns_contract.rs` の float 系、`src/parser/patterns.rs`・`src/semantic/moves/flow.rs` の該当テスト）は、拒否の確認か、ガードへの書き換えで同じ観点（対象の1回評価、ガード経路の所有）を確かめる形にする。

`f32`・`f64` を対象とする `match` の受理（Req 1.4）は対象型の判定側にあり変更しない。

### 組込み境界 `Float`（Req 3）

`BuiltinBound` に `Float` を加え、次の4箇所を更新する。

| 箇所 | 変更 |
|---|---|
| `BuiltinBound::name` | `"Float"` |
| `GlobalContext::unshadowed_builtin_bound` | `"Float" => BuiltinBound::Float`。同名の利用者 trait があれば既存どおりそちらを選ぶ（Req 3.2）。明示 `impl` の拒否はこの関数を使う既存経路で得られる（Req 3.3） |
| `BuiltinBound::accepts_concrete` | `ResolvedType::Float(_)` のときだけ `true` |
| `Bound::is_guaranteed_by` | 変更しない。`Float` は他の境界を保証せず、他の境界も `Float` を保証しない（Req 3.4） |

境界違反の診断（``` `i32` does not satisfy built-in bound `Float` ```）と、宣言時・具体化時の検査順序は既存の組込み境界の経路をそのまま使う（Req 2.6）。

### `std.approx_eq`（Req 2）

```cytlus
pub fn approx_eq<T: Float + Copy + Ord + Sub>(a: T, b: T, tolerance: T) -> bool {
    return a == b || (a - b <= tolerance && b - a <= tolerance);
}
```

- `Float` を境界の先頭に置く。境界違反は記述順で最初の1件を報告するので、`bool` のように `Ord` も満たさない型でも `Float` の診断になる（Req 2.6）。
- `a == b` が同符号の無限大と正負のゼロを `true` にする。無限大どうしの差は NaN または無限大なので、異符号の無限大と、無限大と有限値は `tolerance` が正の無限大のときだけ `<=` が成り立つ（Req 2.4）。
- NaN を含む比較はすべて `false` になる。`a`・`b` が NaN なら `==` も `<=` も偽、`tolerance` が NaN なら `<=` が偽で `a == b` だけが残る（Req 2.3）。
- 負の `tolerance` では、`a - b` と `b - a` の少なくとも一方は0以上なので `<=` の両立は無く、`a == b` だけが残る（Req 2.5）。
- `||` と `&&` の短絡と、減算・比較の C 生成は既存の浮動小数点規則（volatile の演算 helper）に従う。
- 未使用時は既存の到達可能性で生成 C から除かれる（Req 2.7）。名前付き定数などのコンパイル時評価からの呼び出しは、既存の定数式の検査が型引数と浮動小数点の値を拒否する（Req 2.8）。

`std.cyt` に名前 `approx_eq` を足すことで、`std` を参照しない入力の結果は変わらない（std-prelude により同梱 `std` は使うときだけ読み込まれる）。

## Testing Strategy

- 単体: `PatternChecker` の拒否（`match` の arm・`|`・入れ子・`let`・`let-else`・仮引数・整数の照合位置・負号と接尾辞）で、診断1件ずつと位置、派生診断が無いこと。`Float` 境界の受理・拒否・同名 trait・明示 `impl`。
- 統合（`tests/float_pattern_approx.rs`）: `approx_eq` を gcc と clang、hosted と `--freestanding` で実行し、有限値・正負のゼロ・NaN（各引数）・同符号と異符号の無限大・負と NaN の `tolerance`・正の無限大の `tolerance` を `f32`・`f64` で確かめる。`approx_eq::<i32>` の境界診断。未使用時に生成 C に `approx_eq` が無いこと。
- 互換（Req 4.1・4.2）: 開始版との差分比較。`tests/` 以下の全 `.cyt` を開始版と現在で hosted・`--freestanding` でコンパイルし、浮動小数点リテラルパターンを含む入力を除いて終了コード・生成 C・stderr の一致を確かめる。除いた入力は、意図した拒否であることを一覧で記録する。
- 文書: 掲載例を抽出して実行結果と診断を照合する既存の文書検査に、新しい例を加える。
- 標準検証 `run_compact.ps1`。
