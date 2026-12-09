# Requirements Document

## Introduction

[float-literal-patterns](../float-literal-patterns/requirements.md) により、`match` と `let` のパターンに浮動小数点リテラル（`0.3 => ...`）を書けるようになった。しかし `match` の arm は値の対応表として読まれるため、`let x: f64 = 0.1 + 0.2;` が `0.3 =>` に一致せず `_` に落ちる不一致を表の形が隠す（2026-12-03 に現行版で確認）。

本仕様では、利用者の決定（[brief.md](brief.md)、2026-12-03）に従い、浮動小数点リテラルパターンを拒否する。代わりに、許容誤差を呼び出し側が渡す近似比較関数 `std.approx_eq::<T>(a, b, tolerance)` を同梱 `std` に追加する。小数どうしの `==`・`!=` はそのまま受理する。

```cytlus
fn classify(x: f64) -> i32 {
    return match (x) {
        v if std.approx_eq::<f64>(v, 0.3, 1e-9) => 1,
        _ => 2,
    };
}

fn main() -> i32 {
    let x: f64 = 0.1 + 0.2;
    return classify(x);
}
```

この例は終了コード1で終わる。

## Boundary Context

- **In scope**:
  - パターンを書けるすべての位置（式・文の `match` の arm、`|` の候補、入れ子のタプル・構造体・配列・variant の要素、`let`・`let-else`・仮引数のパターン）での浮動小数点リテラルパターンの拒否と、その診断。
  - 同梱 `std` への `approx_eq` の追加と、その型引数を `f32`・`f64` に限る組込み境界 `Float` の追加。
  - 拒否により使われなくなる浮動小数点リテラルパターン専用の照合・網羅性・所有検査・C 生成経路の削除。
  - 言語仕様・利用ガイド・`docs/STD.md`・steering・ロードマップの更新と、掲載例の検証。
- **Out of scope**:
  - 整数・`bool`・文字列のリテラルパターン、整数の範囲パターン、`_`・名前束縛・ガードの意味の変更。
  - 小数どうしの `==`・`!=`・順序比較の拒否や警告。
  - 相対誤差・ULP による比較、許容誤差の既定値、`abs` など他の浮動小数点関数の追加。相対誤差が必要な利用者は、許容誤差を呼び出し側で計算して渡す。
  - 承認済みまたは既存の過去仕様文書（`float-literal-patterns`、`match-patterns`、`let-patterns`）の原文書き換え（置き換え関係は `.kiro/steering/roadmap.md` の Superseded Ownership で記録する）。
- **Adjacent expectations**:
  - `f32`・`f64` を対象にした `match` は、`_`・名前束縛・ガードだけを使う形で引き続き受理し、網羅性・評価順序・所有検査は既存の規則に従う。
  - `approx_eq` の型検査・単相化・境界検査・到達可能性・生成 C 契約は、[std-core-functions](../std-core-functions/requirements.md)、[builtin-bounds](../builtin-bounds/requirements.md)、[arithmetic-bounds](../arithmetic-bounds/requirements.md) と、浮動小数点の比較・減算の規則（[c-target-fidelity](../c-target-fidelity/requirements.md)）に従う。
  - 同梱 `std` は [std-prelude](../std-prelude/requirements.md) により `import std;` なしで利用できる。

## Requirements

### Requirement 1: 浮動小数点リテラルパターンの拒否

**Objective:** 利用者として、計算誤差で一致しない小数を `match` の対応表に書いてしまう誤りを、コンパイル時に知りたい。

#### Acceptance Criteria

1. If パターンを書ける位置（式・文の `match` の arm、`|` の候補、入れ子の要素、`let`・`let-else`・仮引数）に浮動小数点リテラル（負号付き・接尾辞付きを含む）を書く場合、the compiler shall 各リテラルパターンの位置に診断を1件ずつ報告し、C を出力しない。診断は浮動小数点リテラルパターンを使えないことと、値を束縛してガードで `std.approx_eq` または `==` と比較する書き換えを示す。
2. When 浮動小数点リテラルパターンを拒否した場合、the compiler shall 同じパターンや同じ `match`・`let` について、照合位置の型の不一致・到達不能な arm・網羅性・反駁可能性の派生診断を重ねない。同じ関数内の独立した誤りと後続宣言の診断は従来どおり報告する。リテラルを含むパターン全体が既存の別の診断で拒否される場合（参照仮引数のパターン、重複したフィールド指定の2番目以降など）も、そのリテラルに 1.1 の診断を出す。
3. When 照合位置の型が `f32`・`f64` 以外（整数など）で浮動小数点リテラルパターンを書く場合、the compiler shall 1.1 と同じ診断1件を報告する。
4. When `f32`・`f64` を対象にした `match` が `_`・名前束縛・ガードだけを使う場合、the compiler shall 従来どおり受理し、網羅性・評価順序・所有検査・生成 C を変えない。
5. When 構文解析でパターン位置に浮動小数点リテラルを読む場合、the compiler shall 構文エラーとせずに 1.1 の診断を意味解析で報告する。

### Requirement 2: 近似比較関数 `std.approx_eq`

**Objective:** 利用者として、用途に合わせた許容誤差を明示して小数を比較したい。

#### Acceptance Criteria

1. The compiler shall 同梱 `std` の公開関数 `approx_eq<T>(a: T, b: T, tolerance: T) -> bool` を提供し、`std.approx_eq::<f32>(...)` と `std.approx_eq::<f64>(...)` を受理する。
2. When `approx_eq` を呼ぶ場合、the generated program shall `a == b` のとき、または `a - b <= tolerance` かつ `b - a <= tolerance` のときに `true` を返し、それ以外は `false` を返す。減算と比較は型 `T` の既存の浮動小数点規則に従う。
3. When 引数に NaN が含まれる場合、the generated program shall `a` または `b` が NaN なら `false` を返す。`tolerance` が NaN なら `a == b` のときだけ `true` を返す。
4. When 引数に無限大が含まれる場合、the generated program shall 同符号の無限大どうしは `true`、無限大と有限値は `tolerance` が正の無限大のときだけ `true`、異符号の無限大どうしは `tolerance` が正の無限大のときだけ `true` を返す。
5. When `tolerance` が負の値の場合、the generated program shall `a == b` のときだけ `true` を返す。正負のゼロは等しい値として扱う。
6. If `approx_eq` の型引数が `f32`・`f64` 以外の場合、the compiler shall 既存の境界違反診断の形式で、型と境界 `Float` を示す診断を呼び出し位置に1件報告する。
7. When プログラムが `approx_eq` を呼ばない場合、the compiler shall 生成 C に `approx_eq` を出力しない。
8. The compiler shall `approx_eq` を `const fn` として扱わず、名前付き定数・配列長などのコンパイル時評価から呼んだ場合は既存の定数式の診断（型引数の拒否と、浮動小数点の値の拒否）で拒否する。

### Requirement 3: 組込み境界 `Float`

**Objective:** 標準ライブラリと利用者の汎用関数で、型引数を浮動小数点型に限りたい。

#### Acceptance Criteria

1. The compiler shall `Float` を汎用関数の型仮引数の組込み境界として受理し、ちょうど `f32` と `f64` がこれを満たすものとする。
2. When 修飾なしの `Float` を解決する場合、the compiler shall 既存の組込み算術境界と同じ規則で、関数のモジュールに同名の利用者 trait があればそれを選び、無ければ組込み境界を選ぶ。
3. If 利用者 trait の無いモジュールで `impl Float for X` を書く場合、the compiler shall 既存の組込み境界と同じ明示実装の拒否診断を報告する。
4. The compiler shall `Float` を他の境界の保証とみなさず、汎用関数本体で `==`・`<=`・`-` を使うにはそれぞれ `Eq`（または `Ord`）・`Ord`・`Sub` の宣言を求める。

### Requirement 4: 互換性と文書

**Objective:** 保守者として、浮動小数点リテラルパターンを使わない既存プログラムの結果を変えずに移行したい。

#### Acceptance Criteria

1. When 浮動小数点リテラルパターンも `approx_eq`・`Float` も使わないプログラムを処理する場合、the compiler shall 開始版と同じ受理・拒否、生成 C、診断を維持する。
2. When 同名の利用者 trait `Float` を持つプログラム、または `Float` という名前の型・関数・定数を持つプログラムを処理する場合、the compiler shall それらの名前の既存の解決（trait 参照、型・関数・定数の参照）について開始版と同じ結果を維持する。修飾なしの境界 `Float` を同名 trait の無いモジュールで使う入力は、開始版の未定義 trait 診断に代えて 3.1 の組込み境界として受理する。
3. When `approx_eq` を使うプログラムの C を生成する場合、the generated C shall 対応ターゲットの hosted と `--freestanding` で 2.2〜2.5 の結果を満たす。
4. The Cytlus project shall 言語仕様・`docs/TAGGED_UNIONS.md`・`docs/STD.md` から浮動小数点リテラルパターンの受理の記述を除き、拒否例とガードでの書き換え例、`approx_eq` の利用例を掲載し、掲載例の実行結果と診断を検証する。
5. The Cytlus project shall `.kiro/steering/roadmap.md` の Superseded Ownership に、`float-literal-patterns` の受理規則と `match-patterns`・`let-patterns` の浮動小数点リテラルの記述が本仕様で置き換わることを記録する。
