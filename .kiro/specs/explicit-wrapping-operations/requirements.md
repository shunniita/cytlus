# Requirements Document

## Project Description (Input)

### 誰の問題か

ハッシュ、乱数生成、チェックサム、固定幅カウンタなど、2 の補数の剰余算術で桁があふれることを
意図して整数演算を書く Cyan の開発者。および、そのソースから出力された C を別の C 処理系・
別の最適化設定でビルドする人。

### 現状

bare な整数演算（`+`、`-`、`*`、単項 `-`、`/` と `%` の `MIN / -1`）は、桁あふれ時に常に停止する
（`checked-integer-arithmetic`、2026-09-10 承認の `SG-OVERFLOW`）。意図した折り返しを書く手段は
まだ無い。`tech.md` は折り返しを「明示的な `wrapping_*` 演算」に限ると定めているが、現状の
`wrapping_*` は宣言名として予約されているだけで（`tests/reserved_overflow_names.rs`、
`docs/LANGUAGE_SPEC.md`「宣言名の予約」）、演算としては存在しない。`wrapping_add(a, b)` と書いても
未定義の関数の呼び出しとして扱われ、桁あふれを意図するコードは書けない。

### 何を変えるか

bare な演算の停止規則を変えずに、結果がビルド profile にも C 処理系にも依存しない
`wrapping_*` 演算を導入する。折り返しは Cyan 上で定義済みとし、生成 C は符号付き整数の
オーバーフローという未定義動作にも、処理系定義の範囲外変換にも依存しない。

## Introduction

`wrapping_*` は、bare な演算の「桁あふれたら停止する」を「その型の幅で折り返す」に置き換える
明示演算である。意図しない桁あふれを検出する bare 演算（Safety by Default）と、意図した折り返しを
検査なしで書ける明示演算（Zero-cost Abstractions）を、呼び出し側が選べるようにする。

本仕様は、利用者が観測できる契約を定める。演算の名前と対象、受理する型、折り返しの値、
停止する場合、評価の順序と回数、診断である。具体的な C の生成形と内部の構成は design が持つ。

## Boundary Context

- **In scope**:
  - `wrapping_add`、`wrapping_sub`、`wrapping_mul`、`wrapping_neg`、`wrapping_div`、
    `wrapping_rem` の導入。対象は `SG-OVERFLOW` が列挙した `+`、`-`、`*`、単項 `-`、`/` と `%` の `MIN / -1` に対応する演算に限る
  - 受理するオペランドの型、結果の型、折り返しで得られる値
  - 折り返しの対象外であり続ける停止（`wrapping_div` と `wrapping_rem` のゼロ除算）
  - 実引数の評価順序と評価回数
  - 誤用（型の不一致、引数個数、整数でない型、値としての参照）の診断
  - 生成 C が C の未定義動作と処理系定義動作へ依存しないこと
  - 利用者向け文書（`docs/LANGUAGE_SPEC.md`、steering `tech.md`）への現行仕様の反映

- **Out of scope**:
  - bare な `+`、`-`、`*`、単項 `-`、`/`、`%`、`<<`、`>>` の停止規則・診断・評価順序の変更
  - `checked_*`。結果が `Option` になるため、`Option` の導入（Phase 5 のパターンマッチングと
    列挙型）より前には導入できない
  - `saturating_*`。`SG-OVERFLOW` の承認は `wrapping_*` だけを導入対象にしており、
    上下限への飽和は別の判断として将来の仕様へ送る
  - `wrapping_shl` / `wrapping_shr`。bare な `<<` は `SHIFT-LEFT-MODEL` により上位ビットの消失で停止せず、
    桁あふれの折り返しはすでに得られる。残るのは範囲外の shift 量の扱い（剰余化するか停止するか）だけで、
    `SG-OVERFLOW` の列挙にも含まれない別の判断のため、利用者の承認を得て将来の仕様で決める。
    `integer-shift-semantics` が本仕様へ委譲した記述は、この送り先の変更をもって読み替える
  - `wrapping_*` の浮動小数への適用。浮動小数に折り返しは無い
  - 明示変換 `as` の範囲外値の扱い（`core-type-checking-and-inference` が持つ）
  - ジェネリクスや演算子オーバーロードによる一般化（Phase 6）、`i128` / `u128`
  - 複合代入。Cyan に複合代入は存在しない
  - 生成 C の識別子の命名規則（`c-target-name-safety` が持つ）
  - ビルド profile を選ぶコンパイラフラグ（Phase 3）

- **Adjacent expectations**:
  - 宣言名として `wrapping_`、`checked_`、`saturating_` で始まる名前を使えない規則は、既存の
    予約名規則が持つ。本仕様はその規則を変えず、その上に演算を載せる。利用者が同名の関数を
    定義して演算を置き換えることはできないままである
  - 暗黙の数値変換が無いこと、サフィックス無し整数リテラルが文脈から型を取ること、
    サフィックス付きリテラルの型と収まり検査は、`core-type-checking-and-inference` と
    `tech.md` が定めたものをそのまま使う
  - 実引数を記述順に各 1 回評価する規則は `expression-evaluation-order` の `EO-POLICY` が持つ。
    本仕様はその規則を `wrapping_*` の実引数へ適用する
  - ゼロ除算の停止は `checked-integer-arithmetic` が 1 点へ集約した停止の入口を共有する。
    本仕様は新しい停止機構を作らず、停止が置き換えられないことも同仕様に依存する
  - shift 量の有効範囲と、bare な shift が範囲外の量で停止することは `integer-shift-semantics` が
    持つ。本仕様は shift の明示演算を導入せず、同仕様の挙動を変えない
  - 構造化された診断の形式は `structured-error-reporting` が定めたものを使う

## Requirements

### Requirement 1: 演算の導入と受理する型

**Objective:** As a Cyan を書く開発者, I want 桁あふれを意図する演算を明示した名前で書けること, so that 意図した折り返しと意図しない桁あふれをソース上で区別できる

#### Acceptance Criteria

1. The Cyan Compiler shall `wrapping_add`、`wrapping_sub`、`wrapping_mul`、`wrapping_div`、`wrapping_rem` を 2 引数の演算として、`wrapping_neg` を 1 引数の演算として、関数呼び出しと同じ構文で受理する
2. The Cyan Compiler shall criterion 1 の演算を、`i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` のそれぞれに対して受理する。ただし `wrapping_neg` は符号付きの 4 型に限り、符号なしは criterion 9 に従う
3. When 2 引数の演算を呼び出すとき, the Cyan Compiler shall 両引数が同じ整数型であることを要求し、結果をその型とする
4. When `wrapping_neg` を呼び出すとき, the Cyan Compiler shall 引数の整数型を結果の型とする
5. Where 引数がサフィックス無しの整数リテラルであるとき, the Cyan Compiler shall 文脈が要求する型、または 2 引数の演算でもう一方の引数が持つ型をそのリテラルの型とし、どちらからも決まらないときは `i32` とする
6. If 引数の型が整数型でないとき（`bool`、`f32`、`f64`、構造体、配列、`Unit`）, then the Cyan Compiler shall 診断を報告し、コードを生成しない
7. If 2 引数の演算の両引数の整数型が異なるとき, then the Cyan Compiler shall 暗黙変換を行わず、診断を報告する
8. If 引数の個数が演算の引数個数と異なるとき, then the Cyan Compiler shall 診断を報告する
9. If `wrapping_neg` の引数が符号なし整数型であるとき, then the Cyan Compiler shall bare な単項 `-` が符号なし整数を拒否する規則と同じく診断を報告する
10. If `wrapping_*` の名前が呼び出しでなく値として参照されるとき, then the Cyan Compiler shall 診断を報告する
11. If 接頭辞 `wrapping_` を持つが criterion 1 に挙がっていない名前が呼び出されるとき, then the Cyan Compiler shall 未定義の関数として診断を報告する
12. The Cyan Compiler shall `checked_*` と `saturating_*` で始まる名前の呼び出しを、本仕様の導入前と同じく未定義の関数として扱う

criterion 9 は、bare な単項 `-` が符号なし整数を型の段階で拒否する規則（`core-type-checking-and-inference`
criterion 1.14）に揃える。置き換え元の bare な演算が存在しない型へ、`wrapping_neg` が新しい演算を
導入しないためである。符号なしの補数が必要なときは `wrapping_sub(0, x)` を使う。

criterion 11 は、予約済みの接頭辞が未実装の演算名を黙って受理する余地を残さないためのものである。

### Requirement 2: 加算・減算・乗算・符号反転の折り返し

**Objective:** As a Cyan を書く開発者, I want 桁あふれを 2 の補数の剰余算術として得られること, so that ハッシュや乱数生成を処理系に依存せず書ける

#### Acceptance Criteria

1. When `wrapping_add`、`wrapping_sub`、または `wrapping_mul` の数学的な結果が引数の整数型で表現できるとき, the Cyan Compiler shall その値をそのまま結果とする
2. When `wrapping_add`、`wrapping_sub`、または `wrapping_mul` の数学的な結果が引数の整数型で表現できないとき, the Cyan Compiler shall 結果を、引数の整数型の幅を `W` として、数学的な結果と `2^W` を法として合同であり、かつ引数の整数型で表現できる唯一の値とする
3. When `wrapping_neg` の符号付きの引数の値が `x` であるとき, the Cyan Compiler shall `wrapping_sub(0, x)` と同じ値を結果とする
4. The Cyan Compiler shall 符号付き整数の折り返しを 2 の補数として扱い、`wrapping_add(2147483647, 1)` が `i32` で `-2147483648` になるようにする
5. The Cyan Compiler shall 符号なし整数の折り返しを、その型の最大値に 1 を足した値を法とする剰余として扱い、`wrapping_sub(0u8, 1u8)` が `255` になるようにする
6. The Cyan Compiler shall criteria 1-5 の演算で、桁あふれを理由に実行経路を停止させない
7. The Cyan Compiler shall 結果を、ビルド profile、C 処理系、最適化設定、C の規格の版によって変えない

### Requirement 3: 除算と剰余の折り返し

**Objective:** As a Cyan を書く開発者, I want 最小値を -1 で割る場合だけを折り返せること, so that ゼロ除算の検査を失わずに境界値の計算を書ける

#### Acceptance Criteria

1. When `wrapping_div` の左引数がその整数型の最小値であり右引数が -1 であるとき, the Cyan Compiler shall 結果を左引数と同じ値（その整数型の最小値）とし、停止させない
2. When `wrapping_rem` の左引数がその整数型の最小値であり右引数が -1 であるとき, the Cyan Compiler shall 結果を 0 とし、停止させない
3. When 右引数が 0 でなく、かつ criterion 1 と criterion 2 の条件のどちらにも該当しないとき, the Cyan Compiler shall `wrapping_div` の結果を 0 方向へ丸めた商、`wrapping_rem` の結果をその商に対応する剰余（符号は左引数に従う）とする。右引数が -1 で左引数が最小値以外の場合も含む
4. If `wrapping_div` または `wrapping_rem` の右引数の値が実行時に 0 であるとき, then the Cyan Compiler shall bare な `/` と `%` と同じ停止の入口から、すべてのビルド profile で実行経路を停止させる
5. If `wrapping_div` または `wrapping_rem` の右引数が整数定数式であり、その値が 0 であるとき, then the Cyan Compiler shall bare な `/` と `%` と同じコンパイル時の診断だけを報告し、同じ誤りへ診断を追加しない
6. The Cyan Compiler shall 符号なし整数型への `wrapping_div` と `wrapping_rem` を、criterion 3 と criterion 4 に従って扱う

`wrapping_div` と `wrapping_rem` が折り返すのは、表現できない商だけである。ゼロ除算は折り返す結果が
存在しないため、wrap の対象に含めない。含めると、bare な演算が持つゼロ除算の安全性を明示演算が
黙って外すことになる。

### Requirement 4: 評価の順序と回数

**Objective:** As a Cyan を書く開発者, I want `wrapping_*` の実引数が通常の関数呼び出しと同じ順序と回数で評価されること, so that 副作用のある式を実引数に書いても結果が予測できる

#### Acceptance Criteria

1. When 演算を評価するとき, the Cyan Compiler shall 実引数を記述順に左から右へ各 1 回評価し、すべてが正常に完了してから演算を行う
2. If 実引数の評価が既存の実行時検査で停止するか正常に戻らないとき, then the Cyan Compiler shall 残りの実引数と外側の演算を評価しない
3. When `wrapping_div` または `wrapping_rem` の右引数が 0 で停止するとき, the Cyan Compiler shall 両引数を評価した後、演算を行う前に停止する
4. The Cyan Compiler shall criteria 1-3 を、`wrapping_*` の呼び出しが入れ子になっている場合や、bare な演算・関数呼び出しの引数に現れる場合にも各段で守る
5. The Cyan Compiler shall 評価の順序と回数を、C 処理系と最適化設定によって変えない

### Requirement 5: 生成 C の定義済み性

**Objective:** As a Cyan が出力した C をビルドする人, I want 折り返しの結果が C 処理系の選択に左右されないこと, so that 同じソースが環境を変えても同じ値を返す

#### Acceptance Criteria

1. The Cyan Compiler shall `wrapping_*` から生成する C が、符号付き整数のオーバーフローによる未定義動作に依存しないようにする
2. The Cyan Compiler shall `wrapping_*` から生成する C が、符号付き整数型へ範囲外の値を変換する際の処理系定義の結果に依存しないようにする
3. The Cyan Compiler shall `wrapping_*` から生成する C が、整数拡張後の C の型の幅ではなく、Cyan の引数型の幅で意味を持つようにする（`wrapping_add(255u8, 1u8)` は `0`、`wrapping_mul(200u8, 2u8)` は `144` になる）
4. The Cyan Compiler shall `wrapping_*` から生成する C を C99 以降の標準 C に適合させ、C99・C11・C17・C23 のそれぞれの規格に適合した処理系で、同じ結果を返すようにする
5. When `wrapping_*` を含まない Cyan のソースをコンパイルするとき, the Cyan Compiler shall 生成 C を本仕様の導入前から変えない

criterion 3 は、`u8` や `i16` が C では `int` へ整数拡張されることで、Cyan の型の幅とは異なる幅で計算されて
しまう落とし穴を塞ぐ。

criterion 4 は、steering `tech.md` の C99 以降という target 契約を維持する。既存 CI の通常 E2E・整数算術の行列は
C11 と C23 だが、対応規格の保証とは区別し、本仕様の feature 検証には C99 と C17 も含める。
具体的な検証入口と行列は design と tasks で定める。

### Requirement 6: 既存の挙動と予約名の維持

**Objective:** As a Cyan コンパイラを利用する開発者, I want 本仕様の追加が既存の受理・拒否・実行結果を変えないこと, so that 既存のソースを同じ結果でコンパイルできる

#### Acceptance Criteria

1. The Cyan Compiler shall bare な `+`、`-`、`*`、単項 `-`、`/`、`%`、`<<`、`>>` の停止規則、診断、評価順序を変えない
2. The Cyan Compiler shall `wrapping_`、`checked_`、`saturating_` で始まる名前を、関数・構造体・仮引数・ローカル変数・フィールドの宣言名として拒否する既存の規則を変えない
3. When リポジトリに含まれる既存の E2E テスト入力のうち `wrapping_*` を使わないものをコンパイルするとき, the Cyan Compiler shall それらすべてを診断なしに受理し、同じ終了コードで実行できる C コードを生成する
4. The Cyan Compiler shall 暗黙の数値変換が無いこと、リテラルの型付け規則、定数式の判定範囲を変えない
5. The Cyan Compiler shall `wrapping_*` の導入を理由に、ビルド profile を選ぶフラグや新しい構文要素を導入しない

### Requirement 7: 利用者向け文書への反映

**Objective:** As a Cyan を書く開発者, I want `wrapping_*` の現行仕様が文書で確認できること, so that 意図した折り返しの書き方と bare な演算との違いが分かる

#### Acceptance Criteria

1. When 本仕様の実装が完了するとき, the 言語仕様書 shall `docs/LANGUAGE_SPEC.md` に、各演算の名前、引数の型規則、折り返しの値、停止する場合を記述する
2. When 本仕様の実装が完了するとき, the 言語仕様書 shall `docs/LANGUAGE_SPEC.md` の「`wrapping_*`・`checked_*`・`saturating_*` の演算自体は未実装」という記述を、`wrapping_*` は実装済みで `checked_*` と `saturating_*` は未実装である旨へ更新する
3. When 本仕様の実装が完了するとき, the steering 文書 shall steering `tech.md` の Reserved Overflow Operations を、`wrapping_*` の導入済み状態を反映した内容へ更新する
