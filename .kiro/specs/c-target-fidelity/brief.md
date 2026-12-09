# Brief: c-target-fidelity

> [`boundary-review.md`](boundary-review.md)の承認により、target依存の配列長上限は後続specへ分離し、`f32`と`f64`の意味はIEEE binary32とbinary64に固定した。requirementsは2026-09-12承認済み。designとtasksは未生成・未承認である。

## Problem

現在の生成Cには、コンパイルできてもCyanの数値意味や移植性を保存しない経路が残る。浮動小数リテラルの型別表現、浮動小数ゼロ除算、式の余分な括弧、死んだ`Unit` typedefが未確定または未実装である。

## Current State

- semantic analysisは浮動小数リテラルの解決型を持つが、Codegenへ型別のemission planを公開していない。
- Codegenは`f32`と`f64`を区別せず、保持する`f64`値のdebug表現をCへ出す。
- 浮動小数除算は検査計画を持たず、生の`/`へ落ちる。
- infix式と`if`・`while`生成が二重括弧を作る場合がある。
- preludeは使用しない`typedef void Unit;`を全ファイルへ出す。

## Desired Outcome

解決済みの浮動小数型に従う決定的なCリテラル、全profileで定義済みの浮動小数ゼロ除算、警告を誘発しない読みやすい式、必要最小限のpreludeを得る。

## Approach

型検査が決めた情報をside tableから`ValidatedProgram`へ渡し、Codegenは型を再推論しない。停止入口は`checked-integer-arithmetic`の1点を共有し、生成名は`CNames`から割り当てる。preludeの変更は`creserved`のmanifestを正本とする。

## Scope

- **In**: 浮動小数の丸め規則、`f32`/`f64`のC literal、浮動小数ゼロ除算、式の括弧、`Unit` typedef削除
- **Out**: target依存の配列長上限、整数checked arithmetic、予約名集合の拡張、浮動小数の加減乗算への左から右評価順序の新設、release profile flag、freestanding用停止機構、`long double`、`i128`/`u128`、一般的な最適化

## Boundary Candidates

- 浮動小数の意味とemission情報
- 浮動小数除算の検査・停止・評価順
- 式描画時の括弧
- prelude manifest

## Out of Boundary

- 整数のruntime検査は`checked-integer-arithmetic`に残す。
- target依存の配列長上限は後続specに残す。新specを起票するまでは現在の`i64::MAX`境界を維持する。
- hosted/freestanding profileの選択はPhase 3に残す。
- Cの`float`と`double`でIEEE binary32とbinary64を提供できないtarget向けの専用runtime、soft-float backend、ABIは後続作業に残す。
- 新しいhelperやtemporaryは名前安全性を独自実装せず、既存registryを使う。

## Upstream / Downstream

- **Upstream**: `type-system-and-semantic-analysis`、`core-type-checking-and-inference`、`checked-integer-arithmetic`、`c-target-name-safety`、`codegen-modularization`
- **Downstream**: portable/freestanding profile、C interoperability、将来のfloat castとmath

## Existing Spec Touchpoints

- **Extends**: `core-type-checking-and-inference`が委譲したfloat意味、`c-target-name-safety`が委譲したprelude整理
- **Adjacent**: `checked-integer-arithmetic`のtrapと評価順、`codegen-modularization`が固定する生成境界

## Constraints

- 標準C99以降を対象とし、gcc/clang固有拡張へ依存しない。
- 外部crateを追加しない。
- 既存の`Diagnostic`、`Span`、`ValidatedProgram`境界を保つ。
- `f32`と`f64`はIEEE binary32とbinary64を保証する。FPUは要求せず、C処理系によるsoftware実装を許す。当面はCの`float`と`double`で契約を満たせるtargetを対象とする。
- 既定の丸めは最近接・偶数丸めとする。2026-09-10承認済み。
- 動的な丸めモード変更は当面対象外とする。負のzeroは保持し、数値比較では正のzeroと等しいものとする。subnormalを入力・出力ともに保持し、一律にゼロへ置き換えない。これらを満たすコンパイル設定と実行環境をtarget適合条件に含める。2026-09-10承認済み。
- 浮動小数除算の左から右の単一評価とzero分母での停止は2026-09-10承認済み。演算overflowを丸め後の有限性で判定する訂正は、2026-09-12に`FLOAT-OVERFLOW-REVISION`として承認済み。
- 演算ごとの中間丸め、contraction・余分な精度の抑制、演算結果のzero符号、単項マイナス、無限大の通常算術と比較は、2026-09-12に`FLOAT-EVALUATION-FIDELITY`として承認済み。
- 上の判断を承認済みrequirementsとして固定する。

## 承認済みの修正方針

- `FLOAT-QUALIFICATION`: target適合性を確認するproject受入工程とrepository内の対応一覧を追加し、Cyan CLIへ未知の環境を理由とする拒否を追加しない。gcc/clang、C99/C11/C17/C23、`-O0`/`-O2`の再現手順をrelease条件にする。2026-09-12承認済み。
- 値域外リテラルの診断は既存の型検査契約を維持する。`3.4028235e38`を`f32`として受理する変更は本specに含めない。
- `f32`の型別表現は単項マイナスを含むすべての式位置で値を保存する。括弧整形は、中間丸めや単一評価に必要な標準Cの一時変数・修飾子を禁止しない。
- `Unit`削除の便益は未使用宣言を減らすことであり、警告削減を保証しない。manifest・内部予約分類・整合テストの更新を含め、既存の名前予約結果を維持する。
- 標準Cの生成という制約を維持する。contraction対策の具体方式は設計で実証する。定数伝播可能な非`volatile`のCyan変数と、実行時に値を受け取る非`volatile`のoperandを別々に検証する。個別丸めの参照値は同じtarget構成でコンパイルした別式から求めず、型ごとの期待bit patternとして独立に固定する。FMA命令の有無を代用証拠にしない。単なる文分割だけで十分とは扱わず、コンパイル設定の緩和が必要と分かった場合は制約変更案として再提示する。
