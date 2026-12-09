# Brief: c-export-functions

## Problem

既存Cプロジェクトの保守者は、C側のmainからCyanで書いた関数を呼びたい。
現行の通常関数でもCとのlink自体は可能だが、C向けの型制限・固定名・公開ABIを明示する契約がない。

## Current State

開始点は`74b00e699bdd1234a3ff4026925d0dacf9156c4e`。外部C関数の呼び出しは実装・検証済み。
mainを含まないCyanから生成したCを、別TUのC mainとgcc/clang×C99/C11/C17/C23×O0/O2でlink/runし、全16構成が成功した。
整数・bool・UnitとC→Cyan→Cの往復を含む。`#[export]`の構文は拒否される。
証拠は`target/c-export-discovery/record.json`。これは既存経路の実測で、新しいexport機能の完了証拠ではない。

## Desired Outcome

通常の関数定義に`#[export]`を付け、Cから呼ぶ固定symbolとscalarのABIを明示する。
Cyanの型検査・評価順序・停止規則を保った関数本体を生成し、Cのmainから別TUとして呼び出せる。

## Approach

最初の範囲は、8固定幅整数・boolの引数/戻り値とUnit戻り値に絞る仮案。
固定symbolの長さ・ASCII・予約名の扱いはextern-c-functionsと整合させる。
通常の関数本体・呼び出し経路を使い、mainの自動追加・削除や新しいCLI modeは前提にしない。
公開ABIの保証を持たない通常関数を、今回すべてstaticへ変えたり隠したりしない。

## Scope

- In: 関数への`#[export]`、固定scalar ABI、名前/型/属性位置の診断、既存callとの統合、別TUのCからの実行と利用手順。
- Out: repr(C)、pointer/参照/str/aggregate/floatのABI、variadic、外部変数、alias/link-name、header自動生成、DLL export属性、可視性システム、到達可能性、module import、freestanding、linker CLI。

## Boundary Candidates

- 属性構文と通常関数への公開指定。
- C向けsignature・固定symbolの検証と名前安全化。
- 既存の関数定義生成とCからの別TU call。
- C callerの信頼境界と実行証拠。

## Out of Boundary

C callerが互換なprototypeと同じtarget ABIを使うこと、Cの未定義動作を起こさないこと、Cyanが必要とするFP環境を満たすことは利用前提。
ポインタ・所有権・メモリ安全性や、未指定関数の公開/非公開を決める一般的なvisibility規則は追加しない。

## Upstream / Downstream

- Upstream: extern-c-functions、c-target-name-safety、core-type-checking-and-inference、expression-evaluation-order。
- Downstream: repr(C)、header出力、module/reachability、pointerと所有権の安全境界。

## Existing Spec Touchpoints

- Extends: Cから呼ぶ公開指定という新しい契約を別specで追加する。
- Adjacent: extern-c-functionsの外部関数の宣言規則、名前安全化、既存の通常関数と評価順序。

## Constraints

2026-11-01の作業継続と「承認は後回し」の委任に基づく担当agentの仮案である。
利用者は次の機能として「CからCyan関数を呼ぶexport」を選択済み。構文・ABI範囲を個別に正式承認した記録ではない。
工程ごとの成果物とレビューを残し、human_reviewed=falseを保つ。新crateは追加しない。
正式承認・merge・releaseを代行しない。
