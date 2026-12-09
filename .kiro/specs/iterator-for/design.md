# Design Document: iterator-for

## Overview

`for PATTERN in EXPR { … }` の反復元が対象の構造体または列挙型なら、型検査で型の `impl` にある `next` を選ぶ。ループ開始時に反復元の場所または値を確定し、反復のたびにその場所を可変借用して `next` を呼ぶ。`Some` の中身は本体のパターンに束縛し、`None()` なら終了する。暗黙の呼び出しは、具体化前の再入検査と生成Cの両方で同じ関数を指す。整数範囲と固定長配列は従来の処理経路を使う。

## Architecture

```mermaid
flowchart LR
    P[仮解析と反復元の分類] --> S[構文・読み込み診断の確定]
    S -->|診断なし| D[宣言本体で型・束縛・可変借用・moveを検査]
    D -->|従来の反復| L[従来のfor-each処理]
    D -->|有効なnext| W[直接辺の登録と再入検査]
    W --> I[具体本体を型・借用・move検査]
    I --> V[本体ごとの検証済み反復計画]
    D -->|具体化経路を使わない場合| V
    V --> K[到達可能性]
    V --> C[C生成]
    K --> C
    L --> C
```

本文の現行実装への参照は、開始版 `78ef77a4081f1693f59c4cdc0637b86b3ce2caf7` に基づく。以下で「追加する」とした型や経路は実装計画を表す。

## Boundary Commitments

- `iterator-for` は非範囲の反復元の適格性、`next` の署名と暗黙の直接呼び出し、場所の選択と反復ごとの借用、`Some` の束縛と `None()` の終了を扱う。
- 型の `impl` の登録、関数の公開性、参照仮引数、パターン、ループからの制御移動は、それぞれ現行の規則を使う。型の `impl` の適格性は現行の非汎用型の規則に従い、レシーバを持たない関連関数も名前の有無の検査に含める。[型の `impl` の登録](../../../src/semantic/traits.rs#L324)・[associated-functions](../associated-functions/requirements.md)
- 範囲と配列は混在プログラムでも従来の束縛、評価、診断を使う。要件6.2に該当するプログラムは開始版とCLI出力を照合する。反復元の型を検査する段階を追加しても、旧構文エラーが意味解析やC生成へ進まないことを保証する。

## Out of Boundary

- `Iterator` トレイト、型仮引数やクロージャを反復元とする走査、汎用型の型 `impl`、`into_iter`、`map`・`filter` などのアダプター、実行時ディスパッチ、ソース上のループラベル。
- 配列への参照を `next` で走査する構文、スライスの直接走査、整数範囲と固定長配列へのパターンの拡張。スライスを実引数として渡す既存の `..` の扱いはスライス側の契約に従う。[スライス実引数の型検査](../../../src/semantic/typing.rs#L2830)

## Allowed Dependencies

- 構文解析は既存の `parse_condition`、パターンパーサー、モジュール結合と診断回復を使う。型検査は `ResolvedGlobals`、`ScopeStack`、`TypeFunctions`、`BundledStd` を使う。
- 借用と束縛は既存の `ReferencePlacePath`、`PlaceAnchor`、パターンの型検査と網羅性検査、`moves::flow` の合流・後始末、`returns` の戻り経路検査を使う。
- 具体化は `Worklist`、C生成は `ValidatedProgram`、評価計画、`KeepSet`、`NameRegistry` を使う。依存crateやランタイムは追加しない。

## Revalidation Triggers

- `for` の先読み、パターンの構文、構文回復、または配列・範囲の分類を変更したときは、3.2、4.7、6.1、6.2を再検証する。
- 型の宣言ID、`impl` の登録・公開性、同梱標準モジュール、または汎用本体の具体化前の探索を変更したときは、要件1、4.1〜4.4、5.1、6.2を再検証する。
- place、添字の評価計画、パターンの束縛、所有状態の合流、`defer` と `errdefer`、`?` の処理を変更したときは、要件2、要件3、4.5、4.6を再検証する。直接呼び出し辺、到達可能性、C名、文書の抽出を変更したときは、要件5と要件6の対応する検査を再実行する。

## Components

### AST と構文解析

`Statement::ForEach` にヘッダ全体の `Span` と、従来の `Identifier` または仮解析した `Pattern` を保持する `ForEachBinding` を持たせる。`for name in` は従来の識別子として解析し、型検査が `next` の経路を選んだ場合に `name` を束縛パターン、`_` をワイルドカードとして扱う。反復元は現行の `ForEachSource::{Range, Array}` を維持する。現行の `Array` は構文上は範囲でない式を保持しており、配列かどうかは意味解析が決める。[AST](../../../src/ast.rs#L408)・[for の構文解析](../../../src/parser.rs#L1409)・[反復元の型検査](../../../src/semantic/range_foreach.rs#L60)

- 拡張した束縛の先読みは `parse_match_pattern` でパターン全体を読み、その直後が `in` の場合に候補とする。C形式の `for (...)` 内部の区切りと、パターンを閉じた後の `in` を区別する。旧コードと同じトークン位置・回復・診断順を保てるよう、先読みでは字句・構文診断やパス回復の状態を確定しない。範囲と分かった時点で従来の構文解析に戻す。`for (a, b) in 0..1 {}` は旧C形式の分岐に戻り、`,` を指す。
- 複合パターンの非範囲ヘッダは仮解析する。パーサーは仮解析を選んだ時点で、入力ファイルの識別子とファイル内の `for` の開始バイト位置を記録する。構文回復で文や関数が落ちても候補の記録は残る。モジュール結合時には、このキーと結合後のヘッダ位置との対応を付ける。再解析をまたいで保持するのは入力上のキーと分類であり、結合後の `Span` や型・関数IDはその回で使い切る。
- 単独ファイルとモジュール読み込みで、候補のある入力を処理する共通の再解析手順を使う。候補がなければ従来のタイミングで構文診断を判定する。モジュール側は既存のimport・同梱標準モジュール解決と結合、両側とも既存の `Self` パス回復・分類を適用した仮のASTを渡す。分類用の意味解析入口では、定数と署名の準備、宣言本体のスコープと反復元の式の型付けを通常経路と共有する。反復元を調べた時点で、対象型、解決済みの対象外型、式を型付けしたが型を解決できなかった場合を、ヘッダ位置とともに収集する。診断付きでもこの分類表を返す。後続の候補が先行する反復の束縛を使う場合は、必要な範囲でその束縛を型付けする。具体化、評価計画、C生成には進まず、この入口で作った意味診断は破棄する。
- 対象型と確定した候補は拡張のまま固定する。型付けして対象外または未解決と判定した候補を、そのキーだけ拡張無効にして元の入力から旧構文で読む。分類表に行がない候補は、構文回復で消えた場合を含め未調査とする。先に固定した候補は、後の回で関数ごと消えても状態を維持する。確定済み候補の再生と旧構文への復元で新たな変更がなくなったら、未調査のままの候補だけを旧構文に戻して再解析する。再解析のたびに少なくとも一つの候補の処理を固定し、一度固定した選択は再検討しない。たとえば同じ関数に `for (a, b) in cursor`、`for (u, v) in array` がこの順にある場合、後者を旧構文に戻したため関数が消えても、前者の `,` を診断しない。
- 非範囲の `step` は、既存の診断「`step` is only allowed after an integer range」をそのトークンの位置に出す。識別子ヘッダでは既存の構文解析で即時に拒否する。複合パターンの仮解析では `EXPR` と `step` の位置を残し、`step` 以降は本体へ同期するために読み進める。`step` 式は型付けせず、そのヘッダの意味検査は反復元の分類までとする。対象型と確定した場合は再解析で `step` の位置から既存の構文エラー回復に入る。対象外・未解決の候補は旧構文で解析し、成立する最初の旧構文診断に従う。
- 最終回の構文・読み込み診断だけを、既存の `Self` パス回復後に入口ごとの順序とソース位置で確定する。診断があれば通常の意味解析より先に返す。診断がなければ最終ASTを通常のコンパイルへ渡し、このASTで型と呼び出し先を確定する。前の回から引き継いだ分類は構文選択にだけ使う。[単独ファイルの診断処理](../../../src/lib.rs#L105)・[モジュールの解析・回復](../../../src/modules.rs#L508)

### 型の関数の選択とパターンの型検査

反復元は外側のスコープで一度型付けする。参照仮引数の束縛は `ScopeStack` が保持する参照先の型を使い、参照の種別は束縛の由来から得る。通常の値としての型検査を共有し、スライス仮引数には従来どおり `a slice parameter cannot be used as a value` を出す。`slice_place_type` はスライス仮引数を別扱いするため、そのまま分類に使わない。[従来の反復元検査](../../../src/semantic/range_foreach.rs#L60)・[メソッドのレシーバ型](../../../src/semantic/typing.rs#L2816)

1. 宣言時に確定した `ResolvedType::{Struct, Enum}` の由来から元の型宣言を確認し、型仮引数のない宣言だけを候補にする。`OpaqueParameter` と具体化済みの `Box<i32>` は従来経路で検査する。同じループを汎用関数の具体化時に再検査しても、具体化によって `next` の候補へ切り替えない。[具体型の由来](../../../src/semantic/generic_types/instances.rs#L11)・[型宣言](../../../src/semantic/generic_types.rs#L175)
2. `TraitTable.type_functions.by_type` を `R` の型IDと `next` で検索する。公開性は選択済みの関数IDと宣言元のモジュールで確認する。メソッド探索はトレイトの検索やレシーバなし関数の除外も行うため、型の関数表と可視性判定だけを共有する。署名は型 `R` 一つと `ParameterPassing::Reference(Mutable)` の組で確認する。`&mut Self` と型名で書いた形は解決済み署名では同じになる。[型の関数表](../../../src/semantic/traits.rs#L54)・[既存のメソッド探索](../../../src/semantic/typing.rs#L3230)
3. 返却型には `ResolvedGlobals::standard_enum` と同様に、列挙型の由来から同梱の `BundledStd` の `Option` 宣言を特定する。具体化済みスキーマから `Some`・`None` の `VariantId` と `Some` のペイロード型を取る。ループ側の import 表で同名型を再探索しない。公開の `next` の戻り型は宣言側で解決済みなので、ループ側は `import std;` を省ける。利用者が型名を明示した箇所には通常の import 規則を適用する。[同梱列挙型の照合](../../../src/semantic.rs#L2248)・[同名モジュールの探索順](../../../src/modules.rs#L338)
4. 場所の場合は、型付け済みの式を渡して `reference_place` の可変性と再借用の検査を共有する。`&mut R` は参照先を再借用し、`&R` と不変な場所は既存の可変参照診断を使う。場所を持たない値は既存の値規則で評価し、ループ用の可変ローカルに格納する。[場所の型検査](../../../src/semantic/typing.rs#L3030)・[可変性](../../../src/semantic/typing.rs#L5778)
5. 型が確定し可変性まで検査できたら、本体専用スコープに入って `ITEM` を所有する `let` パターンとして検査する。`patterns` の束縛の検査と `check_irrefutable_coverage` を共有し、成功した `ResolvedMatchArm` を保持する。ペイロードの解決やパターン型検査が失敗した場合は反駁可能性の診断を省く。`next` 選択に失敗した本体を回復目的で調べる場合は束縛を未確定として扱い、同じ失敗に由来する診断を重ねない。[let パターン](../../../src/semantic/patterns.rs#L937)

### 場所の評価と反復の所有権

型検査は可変借用を確認した `EXPR` の `ReferencePlacePath` を反復ヘッダの型付け結果に保存する。評価計画の作成時に、パス上の添字アンカーと、添字式のうち伝播計画が必要な位置を結び付ける。伝播プランナーには、ヘッダの計画から得た可変投影の文脈を渡す。現在の式の親から求める代入・明示借用・メソッド受信側の判定に加え、この文脈に含まれる投影の基底を退避する場合は `EvaluationTempKind::PlacePointer` を要求する。添字式内の別の読み取りには従来の可変性判定を使う。一時値の反復元はこの文脈を持たず、通常の式・伝播計画で一度初期化する。[伝播時の添字計画](../../../src/semantic/evaluation/propagation.rs#L497)・[一時変数のC型](../../../src/codegen.rs#L234)

C生成は基底のアドレスから始め、フィールドを選び、添字の段ごとに次の順で処理する。添字式を既存の式・伝播経路で一度評価する。結果の境界を検査する。検査済みの添字で選んだ要素のアドレスを確定して次段へ渡す。Cの別々の文として順序を保証し、固定添字も同じ計画に含める。静的に不要と判定済みの検査の扱いは既存規則に従う。最後のアドレスを `R *` として保存し、可変参照仮引数ならその参照先のアドレスを使う。基底や要素への代入後も、各回の `next` がこの場所の現在値を借用する。

`grid[bad()][fallible()?]` では `bad()` の評価とその境界検査を終え、成功した場合だけ選んだ行のアドレスから `fallible()?` に進む。`?` は添字を評価している段で既存の返却処理へ分岐する。範囲外では既存のtrapに分岐する。いずれも最終アドレスの確定と `next` に到達しない。placeの描画はヘッダ計画が一度だけ行い、添字式の伝播計画は既存の消費経路で一度だけ使う。同じ投影に通常の読み取り用の退避を重ねない。[placeの描画](../../../src/codegen/sequencing.rs#L453)・[伝播時の添字描画](../../../src/codegen/propagation.rs#L260)

| 位置 | 所有状態と制御 |
|---|---|
| 開始 | 場所の投影と添字式の入力を一度検査する。一時値は `UseMode::Value` の規則で評価する。反復元の `?` が早期返却する経路では後始末を検査し、関数から抜ける。 |
| 初回の `next` と戻り辺 | 初回の状態と、通常終了・対象ループへの `continue` から来る状態を検査する。戻り辺は脱出するスコープの `defer` 適用後に合流させ、初回と合わせて固定点まで検査する。保存済みのパスの可用性とガードとの競合を調べ、添字式の move や評価を繰り返さない。再初期化された場所は借用できる。 |
| `Some` | 呼び出しの借用を終え、所有するペイロードから新しい不変束縛を作る。`bind_pattern_moves` と同様に各束縛の所有状態を開始し、ワイルドカードに束縛を作らない。本体および内側のループは通常の借用規則に従う。 |
| `None()`・`break` | 呼び出し後の `None()` の状態と、対象ループを抜ける `break` の後始末後の状態をループ直後で合流する。`break` の状態は次回の借用に渡さない。戻り値の検査では、初回の `None()` だけで本体を一度も実行せずに後続へ進めると扱う。 |
| `return`・`?`・停止 | 本体の `return` と `?` は既存の成功・失敗別の返却時後始末を適用し、ループ直後へ合流しない。trap は保留中の処理を開始しない。入れ子の `break`・`continue` は最内側のフレームを使う。 |

`moves/flow.rs` の `check_loop`、`unwind` とループスタックを拡張し、反復判定と新しい束縛を既存の固定点計算に渡す。`None()` の可能性は束縛の有無に関係しない。`for _ in c` を無限ループとして扱わない。たとえば `defer consume(c); continue;` は戻り辺の借用に失敗する。`consume(c); break;` は戻り辺を作らず、ループ直後の `c` の使用を合流状態で拒否する。[ループの所有権検査](../../../src/semantic/moves/flow.rs#L1518)・[制御移動と後始末](../../../src/semantic/moves/flow.rs#L1339)・[戻り経路の検査](../../../src/semantic/returns.rs#L34)

### 汎用関数の具体化と再入検査

- 宣言本体の型・束縛の検査に続けて、既存の全式借用検査とmove検査を行い、その後に辺を登録する。`EXPR` の型エラー、4.1〜4.5の失敗、パターンの型・束縛エラーと4.6、反復元の全式借用エラー、初回または戻り辺での反復元の借用・move診断が、そのヘッダの暗黙辺を止める。構文診断はこの段階より前に返る。ヘッダ単位の成功を記録し、別の文に対する診断はそれだけで他の有効なヘッダの辺を止めない。再入判定の後で各具体本体を検査する。[宣言本体の検査](../../../src/semantic/generic_types/functions.rs#L185)・[具体化と再入検査](../../../src/semantic/generic_types/functions/worklist.rs#L550)
- 宣言時の反復元分類と選択済みの `FunctionId` は、宣言を所有者とする `BodyId` とヘッダ位置に対応付ける。対象外や失敗の分類も保持する。具体本体と、その中の無名関数は、所有者の宣言版と同じヘッダ位置から分類と選択を読み、具体の型で署名・場所・パターンを検査する。具体化により探索をやり直さない。
- 現行の `Worklist::add_edges` は `dependency_expressions` の式から辺を作る。反復元と本体の式の走査を残し、別に収集した有効な暗黙呼び出しを同じソース順の辺の列へ入れる。`next` の辺は選択済みの非汎用関数への直接辺で、型引数の候補を持たない。`CallSite` にヘッダ位置を保持する種別を追加する。`scan::<i32>` → 暗黙の `next` → `scan::<i64>` の異なる型引数での再入を既存の検査で拒否し、診断経路には for-each ヘッダを示す。同じ型引数の再入には既存の規則を適用する。[呼び出し辺の組み立て](../../../src/semantic/generic_types/functions/worklist.rs#L153)・[再入診断](../../../src/semantic/generic_types/functions/worklist.rs#L280)・[メソッドによる再入検査例](../../../src/semantic/method_tests.rs#L214)

### 走査・評価計画・C生成

- 構文木の走査では `EXPR`、パターン内の型・列挙子のパス、本体をそれぞれ既存の式・パターン・ブロックの処理に渡す。`EXPR` に含まれる通常の呼び出し・具体化・伝播を引き続き収集する。定数文脈では既存の文と式の許容範囲を適用する。
- 型付けに成功したヘッダの反復情報は、名前付き本体では `BodyOutputs` から本体の意味解析結果へ、無名関数では `closure_typing.rs` の子の `LiteralTyping.results` へ格納する。ヘッダ位置から選択済み関数、具体の反復元と `Option` の型、列挙子ID、`ResolvedMatchArm`、可変placeまたは一時値の区別を引けるようにする。`evaluation/closures.rs` の `literal_model` が、現行の `foreach_sources` と同じ経路で新しい反復情報と呼び出し先を子モデルに転送する。`plan_blocks` は子の `BodyId` を使い、`ValidatedProgram` からは描画中の `BodyId` とヘッダ位置で参照する。[無名関数の型付け結果](../../../src/semantic/closure_typing.rs#L210)・[子のモデルと評価計画](../../../src/semantic/evaluation/closures.rs#L49)
- `IteratorForEachPlan` はこの型付け結果から場所または隠しローカルの初期化、直接呼び出し、タグ判定とパターン束縛を計画する。開始時の場所の可変ポインタ、場所の投影に必要な退避または隠しローカルの値、反復ごとの `Option` 値に専用の `TempKey` を割り当てる。`evaluation.rs` の文の計画で `EvaluationTable` と一時変数要求表に登録し、網羅性検査では本体の各ヘッダから計画と要求を照合して、欠落・重複・余分な登録と型の違いを検出する。既存の範囲・配列の `ForEachPlan` は従来の位置・要求順・名前を使う。[現行の文の計画](../../../src/semantic/evaluation.rs#L731)・[要求表の検査](../../../src/semantic/evaluation.rs#L2463)
- 新しい `EvaluationPlanKind::IteratorForEach` を `EvaluationTable::plan_sites` と `ValidatedProgram::evaluation_plan_uses` の列挙に含める。C生成がヘッダを描画するとき、`PlanLedger` に `BodyId`・ヘッダ位置・種別を一度登録する。保持対象の本体について消費漏れと二重消費を検出する。後始末の貼り付けは一度描画したCを使い、計画の消費を増やさない。[本体別の計画列挙](../../../src/validated.rs#L314)・[描画の消費台帳](../../../src/codegen/sequencing.rs#L25)
- 検証済み本体の直接呼び出し表にヘッダ位置の `CallTarget::Direct` を登録し、`KeepSet` から `next` とその依存先へ到達できるようにする。子本体の辺は子の表に置く。具体化前の `Worklist` では宣言本体とその子本体に記録した有効な暗黙辺を、呼び出し元となる宣言ごとに集める。`Option` とペイロードのC型、`impl` 関数の名前、パターンのC束縛は既存の型収集・名前割り当てへ渡す。[直接呼び出しの記録](../../../src/semantic/typing.rs#L1680)・[到達可能性](../../../src/reachability.rs#L86)
- C生成は開始時に場所または値を確定し、`while (1)` の先頭で `function_c_name` による `next` の直接呼び出しを1回行い、戻り値を保持する。`None()` ならCの `break` で終え、`Some` ならペイロードを既存のパターン束縛の生成に渡し、本体へ進む。ソースの `break` と `continue` は後始末を行ってから対応する既存の内部ラベルに飛ぶ。ラベルは対象の文が生成されたときだけ、ループ外の終了位置または `finish_loop_body` の継続位置に出す。`defer` の内部では内側のループでもソースの `break` と `continue` が禁止されるため、反復を含むCを複数の脱出箇所へ貼り付けてもラベルは重複しない。[後始末の貼り付け](../../../src/codegen.rs#L1037)・[ループの内部ラベル](../../../src/codegen.rs#L1459)・[パターン束縛のC生成](../../../src/codegen/tagged_unions.rs#L952)

## Requirements Traceability

| 要件 | 実現する箇所と検証 |
|---|---|
| 1.1 | 宣言時の反復元分類、元の型宣言と型仮引数、参照先の型。`&mut R`、`&R`、`Box<i32>`、型仮引数を検査。 |
| 1.2, 1.3 | 型の関数表、公開性、解決済みの `ParameterPassing`。他モジュールとレシーバなし・余分な引数を検査。 |
| 1.4, 1.5 | `BundledStd` の宣言ID、`Some` の具体の型、既存の import 解決。ローカルの `std.cyt` と import のない利用側を検査。 |
| 2.1, 2.3, 2.4 | 開始時の投影・アドレスまたは一時値の計画。多段添字、添字変数と基底の書き換え、同じ場所を使う内側ループ、一時値を実行。 |
| 2.2, 2.5 | 可変 place と参照仮引数の再借用。呼び出し間の使用と中断後の再開を実行。 |
| 2.6, 2.7 | 後始末後の戻り辺の借用検査と再初期化。可変投影と伝播計画を接続し、ヘッダの `?` とtrapの順序・後始末を実行行列で検査。 |
| 3.1, 3.4 | 判定位置の直接呼び出し、`None()` の終了、初回に空となる経路と戻り値の検査。 |
| 3.2, 3.3 | `Some` のペイロード、反駁不能な `let` パターン、move 束縛、本体専用スコープ。 |
| 3.5, 3.6, 3.7, 3.8 | `break` と `None()` の終了合流、通常終了・`continue` の戻り辺、最内側のループ、返却・停止別の後始末。 |
| 4.1, 4.2, 4.3, 4.4, 4.5 | 選択後に順序を固定した `EXPR` 診断。複合エラー、同名 `Option`、不変・共有参照を検査。 |
| 4.6, 4.7 | 型検査済みパターンの反例診断。複合パターンの非範囲 `step` は両入口で診断の採否と位置を照合。 |
| 5.1 | `Worklist` の暗黙直接辺とヘッダ付き再入診断、検証済み本体の `CallTarget::Direct` と到達可能性。複数の具体化に含まれる無名関数を本体ごとに検査。 |
| 5.2, 5.3 | 選択済み `impl` のC名を使う直接呼び出し、生成Cの構造検査と実行行列。 |
| 6.1, 6.2 | 従来の識別子・評価計画・診断、開始版とのバイト比較、構文回復で消える確定済み候補を含む混在例の版別期待結果。 |
| 6.3, 6.4, 6.5 | 言語仕様とメソッドの説明、掲載例の必須ID、`tests/traits/docs.py` による終了値・診断全文の検査。 |

## File Structure Plan

| ファイル | 変更 | 責務 |
|---|---|---|
| `src/ast.rs`、`src/parser.rs` | 変更 | ヘッダ位置とパターン候補、旧構文の分岐・診断。 |
| `src/lib.rs`、`src/modules.rs`、`src/trait_paths.rs` | 変更 | 仮解析結果の受け渡し、入力上の候補キーと結合後の位置の対応、両入口の再解析と診断確定、結合後のパターンのパス解決。 |
| `src/semantic/range_foreach.rs`、`src/semantic.rs`、`src/semantic/typing.rs` | 変更 | 元の型宣言、選択・署名・可視性、同梱 `Option`、反復計画の情報を本体に記録。 |
| `src/semantic/patterns.rs`、`src/semantic/references.rs`、`src/semantic/moves/flow.rs`、`src/semantic/returns.rs` | 変更・流用 | パターンと参照の検査、固定点と脱出後の所有状態、初回の空ループの戻り経路。 |
| `src/semantic/generic_types/functions.rs`、`src/semantic/generic_types/functions/worklist.rs`、`src/semantic/generic_types/uses.rs` | 変更・流用 | 宣言本体での分類と有効性の確定、暗黙の直接辺、反復元とパターンの型使用。 |
| `src/semantic/closure_typing.rs`、`src/semantic/evaluation/closures.rs` | 変更 | 子本体へ渡す宣言時の分類と選択、子の型付け結果から子モデルへの反復情報と直接呼び出し先の転送、子の `BodyId` での評価計画。 |
| `src/semantic/bodies.rs`、`src/semantic/const_eval/index.rs`、`src/semantic/const_eval/uses.rs` | 変更・流用 | 束縛の走査、式の依存、定数文脈の既存の制限とパターン内の型使用。 |
| `src/types.rs`、`src/semantic/evaluation.rs`、`src/semantic/evaluation/propagation.rs`、`src/validated.rs` | 変更 | 本体別の反復計画、アドレス・一時値、ヘッダの `?`、一時変数の要求と消費の照合。 |
| `src/codegen.rs`、`src/codegen/range_foreach.rs`、`src/codegen/sequencing.rs`、`src/codegen/propagation.rs`、`src/cnames.rs` | 変更・流用 | 反復開始と直接呼び出し、場所の段階的な投影、後始末、タグと束縛のC生成と名前割り当て。 |
| `src/semantic/traits.rs`、`src/parser/patterns.rs`、`src/reachability.rs`、`src/codegen/tagged_unions.rs` | 流用・検証 | 型の関数表、パターンの構文、直接辺からの到達、タグと束縛の生成。 |
| `tests/iterator_for.rs` | 新設 | 構文・診断・所有権・再入・到達可能性・生成Cの結合検査。共通Cビルドフラグは `tests/traits.rs` の `run_c` を参照。 |
| `tests/iterator_for/compat.py`、`tests/iterator_for/compat/` | 新設 | 開始版との比較、凍結入力・期待結果・実行手順。 |
| `tests/iterator_for/matrix.ps1`、`tests/iterator_for/matrix/` | 新設 | 32構成のC実行と、ソースの意味から決めた固定の終了値。 |
| `tests/method_syntax/compat.py`、`tests/match_patterns/compat.py`、`tests/associated_functions/compat.py`、`tests/method_syntax/matrix.ps1` | 手本・流用 | 比較スクリプト・比較ヘルパー・意図した差分の照合・実行行列。 |
| `tests/test_support/CargoArtifact.psm1`、`tests/test_support/CapturedCommand.psm1`、`tests/traits/matrix/handler.c`、`tests/run_compact.ps1` | 流用 | ビルド成果物の特定、コマンド記録、trap の固定終了値、標準検証。 |
| `docs/LANGUAGE_SPEC.md`、`docs/TRAITS.md`、`tests/traits/docs.py` | 変更 | 説明と掲載例、範囲演算子とスライス実引数の記述、抽出、必須例の存在と期待結果の照合。 |
| `.kiro/specs/iterator-for/validation.md` | 新設 | 実装後の統合検証で、各要件の観測結果と実行版を記録。 |

着手時に開始版の互換比較を用意する。続いて構文と版間互換、型と診断、所有権と具体化前の辺、検証済み計画とC生成の順に検査する。実行行列が通った版から文書の診断を採取し、同じ版で文書検査と標準検証を実行する。

## Error Handling

`Diagnostic` と `Span` を使う。既存の構文経路では、型検査より先に非範囲 `step` をそのトークンで拒否し、構文エラーを意味診断に置き換えない。反復元が解決して対象型に該当した場合は、メンバーの有無、公開性、引数が `&mut Self` 相当の1個かどうか、戻り型、可変借用の順に調べ、最初の失敗を `EXPR` に1件出す。戻り型の診断には必要な同梱の `std.Option<T>` と実際の型を示す。同じ表示名の場合は宣言元を `<cytlus:std>` と実際のモジュールの位置で区別する。`ITEM` が確定し、型検査が通ったパターンの反駁可能性は、反例付きで `PATTERN` に報告する。失敗したヘッダを直接呼び出し辺やC生成に渡さない。

## Testing Strategy

- **構文と診断。** C形式の `for`、範囲の `..`・`..=`・`step`、範囲・配列の `_` の束縛と、`next` の `_` を検査する。範囲の `for (a, b) in 0..1 {}` は `,` を指す。配列や未解決式だけを反復する複合ヘッダは、開始版の件数・全文・位置・順序を照合する。単独ファイルとimportを含む複数ファイルの両方で、同じ関数の `for (a, b) in cursor` の直後に `for (u, v) in array` を置き、開始版では前者、実装版では後者の `,` が最初の診断になることを照合する。実装版で有効な前者を外した対照例と、残りの構文診断の位置・順序も照合する。両入口で複合パターンの `step` を対象型と配列に書く。対象型に `next` がない例でも `step` で既存の診断が出て意味診断が混ざらず、配列では旧構文の `,` の診断が出ることを確認する。公開性・引数・戻り型・借用の複合エラー、`i32` を返す例、同名の別 `Option` を返す例、型検査に失敗したパターン、型が合っている反駁可能なパターンでは、診断件数、文言、ハイライトするソースを検査する。
- **型と所有権。** 非汎用の struct と enum、`&mut Self` と `&mut R` の署名、可変・共有参照仮引数、`Box<i32>`、型仮引数、トレイトだけの `next`、同名フィールド、フリー関数、レシーバなしの `next` を検査する。公開メンバーを別モジュールから `import std;` なしで使う例も含める。初回の `next` で借用できない例、`defer` を実行する `continue`、再初期化を伴う戻り辺、`break` 後に利用可能な例と move 済みの拒否例を検査する。本体だけが `return` する非 `unit` 関数は初回 `None()` の経路で拒否する。
- **再入と生成C。** 同じ型引数の再入と異なる型引数での再入を検査し、拒否される呼び出し経路にヘッダが出ることを確認する。`next` をループからだけ呼ぶ例で、対応するC定義と直接呼び出しを照合する。未到達な `next` と同名の別モジュールの関数を置き、既存の到達規則で選択されたC定義の件数と参照先を検査する。同じ汎用関数を二つの型引数で具体化し、同じソース位置の無名関数を両方で呼ぶ。それぞれの子 `BodyId` に同じ選択先の直接辺、反復計画、一時変数の要求と名前が対応し、親本体に混ざらないこと、保持された両方の計画をC生成がそれぞれ1回消費し、両方のC本体が直接呼び出して期待どおり実行されることを検査する。
- **互換。** [method-syntax の比較スクリプト](../../../tests/method_syntax/compat.py)に合わせて、`python3 tests/iterator_for/compat.py START CURRENT LOGS RUN --negative-controls` を用意する。開始ソースを `78ef77a4081f1693f59c4cdc0637b86b3ce2caf7` の detached checkout から取得し、`cargo build --manifest-path <開始ソース>/Cargo.toml --bin cytlusc --target-dir target/iterator-for-base-build --message-format=json-render-diagnostics` でビルドする。現行版は実装版のソースから別の `target/iterator-for-current-build` にビルドし、CargoのJSONからそれぞれの実行ファイルを特定する。共有 `.git` に書けない環境では、ローカルクローン側で開始版をチェックアウトする。[開始版の分離の手本](../../../tests/associated_functions/compat/README.md)
- **互換の判定。** 開始コミットの `match_patterns`、`method_syntax`、`associated_functions` の互換入力一覧と補助モジュールのハッシュを固定し、範囲、配列、`_`、C形式、構文回復、スライス、汎用型などの個別ケースを加える。比較の基準値は開始版から採取する。実装前は開始コミットから別々に作った実行ファイルで同一結果を確認する。両版に同じ入力パス・引数・作業ディレクトリを渡し、hosted と freestanding の各結果の終了コード・標準出力・標準エラーをバイト比較する。成功時は生成C、拒否時は診断全文と位置・順序の差を失敗とする。機能を有効にした版では、新旧混在例など開始版が拒否する新機能のケースだけに意図した変更を記録する。開始版の拒否と、現行版の受理または拒否診断を、入力ごとの別の期待値と照合する。受理した新機能のC構造と実行結果は結合テストと行列で検査する。入力・実行ファイル・比較スクリプトのハッシュ、コマンド、両版の観測結果を `target/test-logs/iterator-for/` に保存する。別ディレクトリの観測写しでCと診断を1バイトずつ変え、検出と原本の再照合を確認する。
- **実行行列。** [method-syntaxの行列](../../../tests/method_syntax/matrix.ps1)と同じくGCC・Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestandingの32構成で通常の実行例を検査する。[E2Eの `run_c`](../../../tests/traits.rs#L19)と同じ警告フラグを使い、freestandingは `-ffreestanding -fno-builtin` でオブジェクト化してtrapハンドラとリンクする。導入例の42、呼び出し回数、途中中断後の再開、固定した多段添字・基底の代入、入れ子、配列の保存値、moveペイロード、返却時の後始末を、ソースの意味から定めた期待値で検査する。
- **伝播と後始末の実行例。** `grid[bad()][fallible()?]` に相当する成功・早期返却・範囲外のケースを用意する。成功時は各添字を1回ずつ評価し、保存した可変ポインタ経由の変更が元の要素に見えることを確かめる。早期返却例は同梱の `std.Result` を直接返す関数の直下に `defer` と `errdefer` を登録する。後段の添字の `?` がエラーを返すとき、前段の評価に続いて返却時の後始末が既存の順序で各1回走り、`next` の呼び出しとループ本体の実行が0回であることを観測する。同じ関数の正常経路では `errdefer` が走らないことを確認する。最初の添字で範囲外になる停止例は、freestandingの16構成でハンドラの終了値43を検査する。終了値とは別に、後続添字・`next`・後始末の副作用がすべて0回だったことを区別できる観測を持たせる。別のケースでは `defer` 内の反復を複数の返却箇所へ貼り付けさせ、重複・未使用ラベルなしでビルドし、選んだ返却経路の後始末を1回観測する。各コマンドと終了値、標準出力・エラー、生成Cを保存する。
- **文書。** `docs/LANGUAGE_SPEC.md` のfor-each節に契約を記し、`docs/TRAITS.md` のメソッド節にリンクする。範囲式は単独の値にできないと記す。スライス実引数には `&a[lo..hi]` や `&mut a[lo..hi]` と書け、区切りは `..` とする。実行する掲載コードと期待結果はメソッド節に置く。`traits-example` の印で導入例 `iterator-for-introduction` と拒否例 `iterator-for-missing-next`、`iterator-for-immutable-source`、`iterator-for-refutable-pattern` を抽出する。この4件の欠落、重複、受理・拒否の種別違いは失敗とする。[文書検査](../../../tests/traits/docs.py)の詳細診断を使う接頭辞に `iterator-for-` を加え、実装版CLIから得た診断の件数、全文、ファイル・行・列、ソース行とキャレットの範囲を掲載値と照合する。既存のhosted/freestanding、GCC/Clangの受理例検査で終了値の不一致を失敗にする。
- **統合検証。** `pwsh -NoProfile -File tests/run_compact.ps1` の全段と、同じ実装版の互換比較・実行行列を検査する。文書検査は標準検証の対象外なので、行列で使ったCLIを渡す `python3 tests/traits/docs.py --compiler <CLI>` の成功を独立した完了条件にする。各結果を `validation.md` に記録する。[標準検証の実行段](../../../tests/run_compact.ps1#L394)
