# Brief: tagged-unions

2026-11-11 JST。開始版はmove-typesのローカルFEATURE_GOを記録した`bc19e044c0b5420e667f67bce08f2341111d820c`。作業branchは`feat/tagged-unions`。[工程進行の委任](workflow-delegation.md)に基づく次の機能候補であり、構文と各条項の正式承認ではない。

## Problem

Cytlusで成功/失敗、値の有無、複数種類の状態を表したい利用者は、整数の特別な値やboolとpayloadを組み合わせて扱う必要がある。どの状態でどのpayloadが有効かを型で表し、分岐の抜けや違う状態の値を取り出す誤りをコンパイラに検査させたい。

## Current State

struct、固定長配列、module、参照、defer、move型は実装済み。型の表現とCの完全型定義は`src/types.rs`にあり、式の評価順は意味解析後の計画を介してCへ写している。現在の`ResolvedType`と`TypeDefinition`にはタグ付きunionの種別がない。

[product](../../steering/product.md)はOption/ResultをPhase 4、タグ付きunionとpattern matchingをPhase 5、genericsをPhase 6に置く。[所有権の審議メモ](../../steering/ownership-review.md)はOption/Resultの前提にタグ付きunionを挙げる。前提の小さい単位を先に実装するため、Phase 5のこの部分を前倒しする案を採る。Phase全体を完了したとは扱わない。

## Desired Outcome

利用者が具体的なpayload型を持つ複数のvariantを一つの型として宣言・構築し、網羅的なmatchで分岐と値の取り出しを行える。対象の値と各payloadの初期化は定めた順序で一度だけ評価し、実行されるarmだけが副作用を持つ。無効なvariantのpayloadを読み出すCを生成しない。

通常のcopy型とmove型を含むpayloadの違い、参照越しの取り出し、deferと制御フローの境界を要件で明文化する。利用者定義の具体的な成功/失敗型を扱えることを最初の成果とし、組込の汎用Option/Resultは後続へつなぐ。

## Approach

採用候補は、型引数を持たないタグ付きunionと、それを使うためのmatchを一つのspecで扱う方法。型の宣言だけ、または分岐構文だけで止めず、利用者が構築して分岐し、payloadを使うところまでを単位にする。

| 候補 | 利点 | 代償・判断 |
|---|---|---|
| 単相のタグ付きunionとmatchを先行 | 型引数を導入せず、利用者定義の状態型を検証できる。後続Option/Resultで使う構築・分岐の基盤になる | move/参照/deferと網羅性の規則を先に決める必要がある。今回の候補として選ぶ |
| 組込Option/Resultを先行 | 成功/失敗と値の有無に直接使える | 複数のpayload型を扱うための型引数か、組込だけの特例が先に必要。初版では選ばない |
| generics・Option/Result・matchを一括導入 | 一度に汎用APIまで書ける | 単相化、型推論、型のレイアウト、所有フローの変更が同時になり、検証と仕様判断が大きくなる。段階を分ける |

この選定はagentの仮決定。新しい依存packageは想定せず、既存Rust/Cの基盤を使う。実装方式と具体構文は要件・設計レビュー後に確定する。

## Scope

- **In**: 名前を持つタグ付きunion、payloadなし/ありのvariant、構築、網羅的なmatch、arm内の束縛とscope、型整合、module/到達可能性、所有検査とC生成、診断、実行例と回帰検証。
- **Out**: generics、trait、組込Option/Result、`?`、errdefer、一般のpattern言語、slice pattern、guard、C ABIへのタグ付きunionの公開、自動解放、allocator、unsafe pointer。

初版のmatchを文に限るか値を返す式にもするか、payloadの形と個数、wildcardと入れ子pattern、予約語と修飾名の扱いは要件工程で決める。初版の機能を使うために必要な範囲を選び、既存のif式などを暗黙に拡張しない。

## Boundary Candidates

| 境界候補 | 責任 |
|---|---|
| VariantDeclarations | 宣言、variantの名前、payload型、型の同一性、値として循環する型とC境界の拒否 |
| MatchSemantics | variantと束縛の照合、網羅性・重複、arm scope、戻りと型整合 |
| VariantOwnership | whole-value消費、payload束縛、copy/move分類、参照・分岐合流・loop/deferとの接続 |
| VariantLowering | tagとpayloadの表現、一度だけの評価、選ばれたarmだけの実行、既存評価計画との接続 |
| VariantValidation | 契約・診断、実生成C、既存機能の互換性、利用例と検証記録 |

## Out of Boundary

既存structのfield取得、配列、一般の参照保存/返却、C ABI、数値演算、deferの終了規則をまとめて変更しない。move型の部分取得に例外を加える場合は「union全体を消費してpayloadを移す」境界を要件で明示し、既存structの部分move禁止へ流用しない。

## Upstream / Downstream

- **Upstream**: core-type-checking-and-inference、binding-mutability-and-assignment、expression-evaluation-order、module-imports、module-reachability、second-class-references、defer-statements、move-types。
- **Downstream**: 型引数と単相化を定めるgenerics、Option/Result、checked演算、エラー伝播、errdefer。これらの実装完了や具体構文を本specでは約束しない。

## Existing Spec Touchpoints

- **Extends**: 型分類・宣言情報・名前解決・意味解析に新しい型を加える。move型の分類と所有フローにvariantとmatchの契約を加える。
- **Adjacent**: 既存の参照の場所/権限/競合、defer保護、戻り値充足、module可視性、型の出力順、Cの内部名、停止の入口。どこを再検証するかを設計の境界表に記録する。

## Constraints

Rustの標準libraryと既存のcompiler構造を使い、生成CはC99以降、hosted/freestandingに対応させる。固定済みの過去specや承認hashを書き換えない。既存programへの影響、特に予約語・型名/variant名の解決と非union生成Cを明示的に検査する。

新規型のtagは実際にどのvariantを保持するかの表現であり、moveの生存状態を実行時に追跡するflagとは分ける。tag/payloadの対応が言語側で保証できない経路や外部C境界は、保証条件を明記するか初版で拒否する。

## 次の工程で決めること

1. 宣言・構築・matchの最小構文、型名/variant名の解決、予約語への影響。
2. 単一評価、網羅性、重複、wildcard、armのscope、戻り値充足とmatchの型。
3. copy/move payload、whole-value消費、参照越しの観察/取得、借用と消費の競合、defer保護。
4. 不正な型、structとの相互包含を含む循環、配列、C境界、診断回復、module保持の受理/拒否と位置・件数。
5. 標準Cの表現と評価計画、既存の生成物・診断・実行結果の回帰範囲。

[独立した実装前調査](discovery-review.md)では、この切り方に必須の前提を確認した。payloadの借用束縛は現在の「参照は関数仮引数のみ」という制限を広げうるため、既存参照の単純な流用とは扱わない。値を返すmatchも、現在拒否される値位置のifとは別に結果型と格納の契約を要する。初版で必要な範囲を要件工程で選ぶ。
