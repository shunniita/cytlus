# Brief: extern-c-functions

## Problem

組み込み開発者と既存C資産の保守者は、Cyanの関数から既存C実装を呼びたい。
起票時のcompilerはCyanで定義した関数しか解決できず、外部関数を宣言できなかった。

## Current State

Phase 2の型検査・評価順序・名前安全化に加え、このspecの外部C関数宣言を実装済み。
[全4タスク・26基準・独立統合レビュー](implementation-validation.md)が完了し、ローカルFEATURE_GO。
公開HEAD `fa42a8e`のGitHub CIも成功した。正式承認・merge・releaseは保留。
cyancはCソースを出力し、外部C compilerによるbuild/linkは利用者が行う。

## Desired Outcome

固定幅整数とboolを値で受け渡すC関数を宣言し、通常の関数呼び出しと同じ型検査・評価順序で呼べる。
実際のCソースとlinkする再現可能な例を、既存のgcc/clang検証へ載せる。

## Approach

単独の`extern "C" fn c_add(x: i32, y: i32) -> i32;`を最初のsliceとする仮案。
既存のfunction signature・call typing・evaluation planningを使う。
外部symbolは利用者が提供したC関数の名前なので、自動改名せず、初版はportableな非予約名に限る。
標準ライブラリや他の名前が必要な場合は、C側の薄いshimをこの非予約名で宣言する。

## Scope

- In: scalar import、戻り値省略/Unit、通常呼出し、診断、extern prototype、C stubをlinkする実行検証、利用手順。
- Out: export、repr(C)、pointer・参照・str・struct・array・floatをABIで受け渡すこと、variadic、外部変数、linkerのCLI統合、import、profile。

## Boundary Candidates

- 外部宣言の構文とsignatureの検証。
- 外部symbolを保持した名前割当てとC prototype出力。
- Cyanから外部Cの実体へ到達する統合検証。

## Out of Boundary

外部Cのメモリ安全性や、宣言と実体のABI一致をCyan compilerだけで証明することは扱わない。
提供するC実装は宣言された固定幅整数・bool・voidの契約を満たす必要がある。

## Upstream / Downstream

- Upstream: 型・意味解析、名前安全化、評価順序。Phase 2文字列branchから開始するが文字列ABIは公開しない。
- Downstream: export/C互換layout、pointer/所有権、安全境界、モジュールとlink設定。

## Existing Spec Touchpoints

- Extends: 既存specの規則を変えず、外部関数という新しい宣言を追加する。
- Adjacent: c-target-name-safety、expression-evaluation-order、core-type-checking-and-inference。

## Constraints

2026-11-01の「承認は後回し」の依頼に基づく仮案。利用者が上の範囲を個別に選択した記録ではない。
工程進行の仮許可と正式承認を分け、独立した計画/実装レビューを行う。新crateは追加しない。
