# Design Document: tagged-unions

## Overview

単相の`enum`と網羅的な`match`を既存コンパイラへ追加する。利用者は具体的な成功・失敗や値の有無をvariantで表し、選択したpayloadを次の処理へ渡せる。既存の型解決、所有検査、評価計画、C名管理を拡張し、別の中間言語や実行時の所有管理は導入しない。

対象は`requirements.md`のUTF-8 LF SHA-256 `6680bbcaca6fe9857b127297625079e993275c90c615cc4481820b5f88eac643`。開始版は`181ed2300ccbe9a55ca8376746f7c06ac101f282`。本設計も`workflow-delegation.md`に基づく仮決定であり、正式な利用者承認は保留する。

### Goals

- 型として有効なvariantだけを構築し、全variantを検査したmatchから値または制御フローを得る。
- copy/move・参照・defer・左から右の評価を、選択するvariantに依存しない静的契約へ統合する。
- C99以降へ変換し、非enum programの生成C・診断・実行結果を維持する。

### Non-Goals

generics、組込Option/Result、一般のpattern、guard、payloadの借用束縛、参照保存、block値式、C ABI公開、自動解放は追加しない。言語全体のASTや名前解決を刷新する作業も含めない。

## Boundary Commitments

### This Spec Owns

- enum宣言・修飾constructor・contextual matchの構文と、解決済みenum/variantの同一性。
- 値包含・move分類・網羅性・arm束縛・match結果の検査、および既存passへの新しいAST節点の接続。
- 選択対象とpayloadのcapture、arm間の排他性、Cのtag/payload表現とその検証。

### Out of Boundary

参照の寿命拡張や部分moveの一般化、Cへ公開できる型の追加、module探索規則、整数・float・配列長の意味論、所有値の破棄は既存または後続specの責務である。過去の承認済み仕様は書き換えず、本featureの限定的な例外を利用文書へ追記する。

### Allowed Dependencies

- `types`は位置を持つ型構文と解決済み型・計画を提供する。`ast`は構文を保持し、意味表やC出力へ依存しない。
- `semantic`は既存のscope・references・moves・returns・evaluationを使って、診断と完成計画を作る。
- `ValidatedProgram`だけが診断0件の型・variant・束縛・計画を下流へ渡す。`cnames`と`codegen`はscopeを再構築しない。
- `struct_graph`は型スキーマだけ、`reachability`は検証済み使用情報だけを参照する。Rust標準library以外の依存は追加しない。

### Revalidation Triggers

`ResolvedType`、ASTの走査、完全式の参照検査、所有状態の合流、temp lifetime、型定義順、名前割当の変更は、評価順・配列・参照・move・defer・module・C名安全性を再検証する。C境界の拒否変更はextern/export/repr(C)を再検証する。非enum出力の差は自動承認せず、起因箇所を説明してから対応する。

## Architecture

### Existing Architecture Analysis

現在の名前付き値型は`StructId`で解決され、`struct_graph::build`が包含循環、`definition_order`が配列wrapperを含む出力順を決める。配列のC表現はstruct wrapperなので、配列値をCの構造体代入で扱える。関数本体の型検査と所有検査を通過した後に評価計画を完成させる。

`match`は現在通常の識別子であり、parserの`in_condition`と副作用のないlexer先読みを使って構文を区別する。Cの通常local名は綴りによる割当なので、式armの束縛を関数先頭へ置く場合は、束縛の宣言位置に対応する専用名が必要になる。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Tokens --> AST
    AST --> TypeResolution
    TypeResolution --> MatchTyping
    MatchTyping --> References
    MatchTyping --> MoveFlow
    References --> EvaluationPlans
    MoveFlow --> EvaluationPlans
    EvaluationPlans --> ValidatedProgram
    ValidatedProgram --> Reachability
    ValidatedProgram --> CNames
    Reachability --> Codegen
    CNames --> Codegen
```

新しい専用moduleはparserのenum/match構文、意味解析のenum/match契約、Cのenum/match描画だけに限定する。共通の型・scope・所有・計画は既存の所有者へ追加する。各moduleを別々のfeatureとして完成させず、検査・描画を結ぶ一つの縦断機能として段階実装する。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | Rust edition 2024、既存toolchain | 解析とC出力 | Cargo依存の追加なし |
| Target | 標準C99/C11/C17/C23 | struct・union・条件演算子・代入 | GNU statement expressionや匿名member拡張を使わない |
| Validation | 既存Rust testとPowerShell runner、gcc/clang | 診断・出力・実行比較 | compiler実体とversionを記録 |

## File Structure Plan

### Directory Structure

| 新規file | Component | 責務 |
|---|---|---|
| `src/parser/tagged_unions.rs` | Syntax | 宣言・constructor・pattern・matchの解析と先読み |
| `src/semantic/tagged_unions.rs` | EnumTyping | schema解決の補助、constructorとmatchの検査、解決済みsite表 |
| `src/codegen/tagged_unions.rs` | EnumEmission | enum型定義、constructor、式/文matchの描画 |
| `tests/tagged_unions_contract.rs` | Validation | 公開compile入口から受理・単独診断・回復・moduleを検査 |
| `tests/tagged_unions/` | Validation | `.cyt` fixture、C driver、oracle、既存形式の`run_matrix.ps1`とREADME |
| `.kiro/specs/tagged-unions/acceptance-tests.md` | Validation | 全58基準とfixture・検証commandの対応 |

### Modified Files

| 既存file | Component | 変更する責務 |
|---|---|---|
| `src/token.rs`, `src/lexer.rs` | Syntax | `enum`、隣接した`::`と`=>`のtoken化 |
| `src/ast.rs`, `src/parser.rs` | Syntax | AST、dispatch、span、属性、同期・回復の接続 |
| `src/types.rs` | TypeModel, Evaluation | EnumId・schema・NamedTypeId・enum型・完成計画とtemp role |
| `src/modules.rs` | ModuleIntegration | enumへのModuleId付与とprogram統合 |
| `src/struct_graph.rs` | TypeModel | struct/enum/配列の包含検査と安定定義順 |
| `src/semantic.rs`, `src/semantic/typing.rs` | EnumTyping | global型名、型解決、期待型、型記録、全AST走査、C境界 |
| `src/semantic/scopes.rs`, `src/semantic/references.rs` | References | patternの宣言同一性、観察場所、段階ごとの参照検査 |
| `src/semantic/moves.rs`, `src/semantic/moves/flow.rs` | Ownership | enum分類、消費、arm合流、defer保護とloop |
| `src/semantic/returns.rs` | ReturnAnalysis | 文matchの全armのreturn充足 |
| `src/semantic/evaluation.rs` | Evaluation | constructor・match・結果projectionの完成計画 |
| `src/validated.rs` | ValidatedBoundary | enum/variant・束縛・計画の読み取りAPI |
| `src/reachability.rs` | ModuleIntegration | enumの全payload型とarm内使用の保持 |
| `src/cnames.rs` | CNames | enum型・内部member・pattern宣言別storage名 |
| `src/codegen.rs`, `src/codegen/sequencing.rs` | EnumEmission | dispatch、C式の優先順位、aggregate/read capture、PlanLedger |
| `src/codegen/tests.rs`, 変更module内のunit test | Validation | C表現、temp lifetime、型順と内部不変条件 |
| `tests/snapshot/`, `tests/modules/`, `tests/diagnostics.rs`, `tests/type_diagnostics.rs`, `tests/test_output_contract.ps1` | Validation | 既存のfixtureとrunner規約への接続・回帰 |
| `docs/LANGUAGE_SPEC.md`, `README.md`, `examples/`, `.kiro/steering/tech.md`, `.kiro/steering/roadmap.md` | UserDocumentation | 実装済み構文、制約、検証入口、進捗の同期 |

`lib.rs`は新しい最上位moduleを追加しない限り変更不要。新しい子moduleは親fileから登録する。詳細実装時に他のAST網羅matchが見つかった場合も新節点の走査だけを追加し、別機能の意味変更は含めない。実装は共通fileを変更するため直列にする。

## System Flows

```mermaid
flowchart TD
    Subject --> Mode
    Mode --> OwnedValue
    Mode --> ObservedPlace
    OwnedValue --> FrozenTag
    ObservedPlace --> FrozenTag
    FrozenTag --> SelectedArm
    SelectedArm --> CaptureBindings
    CaptureBindings --> ArmBody
    ArmBody --> ExpressionResult
    ArmBody --> BlockExit
    BlockExit --> ArmDefers
```

型検査は全armへ行う。実行では選択したarmへ入る前に、そのarmで束縛するpayloadをすべて取得する。所有解析の分岐は対象評価後の状態から始め、後続へ到達する経路だけを合流する。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1, 1.2, 1.3, 1.4, 1.5, 1.6 | 宣言・具体的な型・包含・禁止操作 | Syntax, TypeModel, EnumTyping | EnumSchema, NamedTypeId, resolve_type | 全宣言収集→解決→循環検査 |
| 2.1, 2.2, 2.3, 2.4, 2.5 | 修飾構築・引数・評価順 | Syntax, EnumTyping, Evaluation, EnumEmission | ConstructorSite, OrderedAggregate | 左から右のcapture→構築 |
| 3.1, 3.2, 3.3, 3.4, 3.5, 3.6 | 対象・pattern・網羅性 | Syntax, EnumTyping | MatchSite, ResolvedArm | 全arm検査→一つ選択 |
| 4.1, 4.2, 4.3, 4.4, 4.5 | 束縛・scope・独立値 | EnumTyping, References, Ownership, CNames | PatternBinding, binding declaration | capture→arm scope→除去 |
| 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.7 | 式/文・結果型・return | EnumTyping, Evaluation, ReturnAnalysis, EnumEmission | MatchBody, MatchPlan, read capture | 条件式または文分岐 |
| 6.1, 6.2, 6.3, 6.4, 6.5, 6.6, 6.7 | move分類・消費・合流 | TypeModel, Ownership, References | MoveKinds, FlowExit, match phases | 対象消費→独立arm→合流 |
| 7.1, 7.2, 7.3, 7.4, 7.5 | 観察・場所・copy取得 | EnumTyping, References, Evaluation | MatchMode, read-only place | 場所capture→tag→copy束縛 |
| 8.1, 8.2, 8.3, 8.4, 8.5 | defer登録・保護・逆順実行 | Ownership, EnumTyping, EnumEmission | deferred uses, arm scope | 登録時保護→終了時実行 |
| 9.1, 9.2, 9.3, 9.4 | module・保持・C境界・標準C | ModuleIntegration, TypeModel, CNames, EnumEmission | KeepSet, TypeDefinition, ABI checks | 全体検査→保持→出力 |
| 9.5, 9.6, 9.7 | contextual構文・字句・互換性 | Syntax, Validation | match lookahead, ParseAbort | 既存構文判定→新構文解析 |
| 10.1, 10.2, 10.3, 10.4, 10.5 | 診断・文書・実行・技術GO | Validation, UserDocumentation | acceptance mapping, matrix record | baseline→回帰→独立レビュー |

## Components and Interfaces

| Component | Domain | Intent | Key dependencies | Contracts |
|---|---|---|---|---|
| Syntax | Frontend | 文法をASTへ写す | Inbound token P0; Outbound AST P0 | Service |
| TypeModel | Types | 同一性と値包含を確定する | Inbound schemas P0 | Service |
| EnumTyping | Semantic | constructor・matchの検査 | Inbound AST P0; Outbound scopes/types P0 | Service, State |
| References / Ownership / ReturnAnalysis | Semantic | 既存の静的保証を新節点へ適用 | Inbound MatchSite P0 | State |
| Evaluation / ValidatedBoundary | Semantic boundary | 完成計画だけを公開する | Inbound typed sites P0 | Service |
| CNames / EnumEmission | Backend | storageと標準Cを生成する | Inbound ValidatedProgram P0 | Service |
| ModuleIntegration | Whole program | 可視性・保持・出力対象 | Inbound validated uses P0 | Service |
| Validation / UserDocumentation | Acceptance | 保証範囲を再現する | Inbound requirements P0 | Batch |

### Syntax

`Program.enums: Vec<EnumDef>`を追加し、EnumDefはtoken、name、ModuleId、public、move属性、variant列を保持する。variantは名前とpayload型列・位置を持つ。`#[repr(C)] enum`や不正なmove属性を既存の属性診断経路で拒否する。

constructorは通常Callと別のAST節点にする。型部分は既存`TypeSyntax::Named`相当のmodule/nameを保持し、variantと括弧・引数の位置を持つ。型名の解決にlocal変数表は使わない。`Enum::V`を関数値として残す経路は作らない。

式matchと文matchは、それぞれExpressionとStatementの節点にする。patternは`Wildcard`または`Variant { type_name, variant, bindings }`、payload位置は`Bind(Identifier)`または`Ignore(Span)`だけ。arm共通のpattern/位置と、式/BlockStatementの本体を持つ。先頭armで本体の種類を決め、混在を検出した位置で拒否する。

#### Contextual matchの判定

1. lexerは`match`をIdentのまま返す。prefix位置の単純な`match`の後が`(`のときだけ候補とする。`value.match`、`module.match(...)`、型名`match { ... }`は既存経路のままにする。
2. 既存のlexer cloneによる読み取り専用先読みで、対応する`)`を越えた直後が`{`かを調べる。文字列/commentはtoken単位で処理し、括弧の入れ子を数える。先読みはdiagnostics・parser位置を変更しない。
3. 通常の式/文位置ではその形をmatchとし、空armも専用の一件の診断にする。if/whileの非括弧条件位置では、`{`の先頭がvariant patternまたは`_`から`=>`へ続く場合だけmatchとする。それ以外は既存の関数呼び出しと条件blockとする。for条件は`;`で境界が定まるため通常の式位置で判定する。
4. 実解析が唯一tokenを消費し、字句診断を記録する。非空armの不正patternはpatternの位置で拒否する。`enum`を宣言同期点へ追加し、後続の独立した宣言を回復する。式parserは最後のtoken上で止まり、文block parserは閉じ括弧後へ進む既存規約を維持する。

`::`と`=>`は連続文字だけを一つのtokenにする。`:`の型注釈と、`enum`を不正な識別子として使った既存診断を回帰fixtureで固定する。判定に失敗した入力を意味解析で都合よく再解釈しない。

### TypeModel

`EnumId(usize)`はenum宣言の同一性、`VariantId(usize)`は一つのenum内の宣言順を表す。異なるenumのvariantを扱うsiteには必ず両IDを持たせる。`ResolvedType::Enum(EnumId)`と`TypeDefinition::Enum(EnumId)`を追加する。`EnumSchema`はname/span、variant名/span、解決済みpayload型/spanを持つ。公開性と所属moduleは既存global表へ保持する。

structとenumの共通の名前付き型参照に`NamedTypeId::{Struct, Enum}`を使う。既存StructIdは変更せず、StructResolverの型名検索をnamed-type検索へ拡張して呼び手を移行する。top-level衝突は関数・struct・enum・importを含む既存の規則で一度だけ検査する。Rejected/Missing/Foundの区別を維持する。

包含グラフは`struct_graph.rs`内でNamedTypeIdをnodeとし、fieldと全variantのpayloadから配列要素をたどって辺を作る。Unit/参照/Unknownの不正型を使って派生診断を増やさない。循環はpayloadの型位置を示して拒否し、部分的な定義順を公開しない。空variantの有無は循環検査に影響しない。

有効なグラフから、依存先→包含側の順に完全型を出力する。同順位は統合programの元の宣言順とし、enumがないprogramでは現行struct順・配列wrapperの配置と一致させる。各定義の前に必要な配列wrapperを再帰的に置き、local/戻り値だけが必要とするwrapperも既存順で追加する。

MoveKindsはstructとenumを共に分類し、宣言属性または全payloadのいずれかのmove性を伝播する。型包含の検査と整合するvisited状態を用い、不正な循環でも無限再帰しない。move型を含む配列は宣言位置と推論結果の双方で拒否する。

### EnumTyping

既存のsite表と同じく、constructor/matchをそのSpanで解決済み情報へ対応付ける。

```rust
struct ConstructorSite { enum_id: EnumId, variant_id: VariantId }
enum MatchMode { Owned, Observe }
struct PatternBinding { declaration: Span, payload_index: usize, ty: ResolvedType }
struct ResolvedArm { variant: Option<VariantId>, bindings: Vec<PatternBinding> }
struct MatchSite { enum_id: EnumId, mode: MatchMode, arms: Vec<ResolvedArm>, result_type: ResolvedType }
```

これらは設計上の最小契約であり、公開library APIの追加ではない。`None` variantは検査済み末尾wildcardだけを意味する。文matchのresult_typeはUnit。不正なsiteはValidatedProgramへ渡さない。

- constructor: 型とvariantを解決し、arityを先に確認する。各引数は対応するpayload型を期待型として型検査し、型不一致はその引数を診断する。通常callの名前解決やABIには流さない。
- subject: `&place`はshared観察、参照仮引数の直接使用も観察。それ以外はenum値の所有match。`&mut`式、一時値の借用、非enumを拒否する。括弧は既存ASTどおり意味を変えない。
- pattern: 同じenum、variantの存在、arity、名前の重複、禁止patternを検査する。宣言順のvariant集合で不足名を報告する。wildcardは未被覆variantが残る末尾だけに許す。
- scope: subjectを外側scopeで検査してからarm scopeをpushする。pattern名は既存の不変local登録・予約名・shadowing/defer保護検査を通す。宣言位置の型とidentifier使用の参照先を記録する。観察はmove payloadのBindを拒否し、Ignoreではpayloadを読まない。
- body: 式位置の期待型を全armへ渡す。期待型がなければ各armを独立に既存の規則で型決定し、完全一致を要求する。別armから推論型を借りない。Unitは式文と外側Unit match armだけに許し、通常call引数・初期値・値付きreturn・payloadへ広げない。
- all arms: 選択が静的に明らかでも検査を省かない。既にUnknownになったsubject/variantから網羅性・結果型の派生診断を連鎖させない。

### References / Ownership / ReturnAnalysis

観察は既存のplace解析・読み取り権限・添字/bounds計画を再利用する。armの開始前までに観察を終え、aliasをarmへ渡さない。参照検査を単に完全式全体へ平坦化すると、subjectの観察とarm内の元値更新を誤って競合とするため、次の二つの検査範囲を分ける。

| 範囲 | 契約 |
|---|---|
| 一つのmatch内部 | subject取得と選択arm本体は順次のphase。異なるarmは排他。arm内の参照callと完了済みsubject観察、別armの参照call同士を交差比較しない |
| matchを含む外側call | 別実引数との重なりはsubjectと全armの使用を合算して検査する。外側callの参照実引数の保護期間を短縮せず、引数順・既知variantを理由に許可しない |

解決済みMatchSiteとASTのsubject/arm範囲からphaseを判定する。例外は参照callと使用場所の両方が同一matchの別phaseに属する場合に限る。ancestor callの実引数はその例外に入れない。`f(&mut e, match (&e) { ... })`の競合は残し、`match (&e) { E::V(x) => replace(&mut e), ... }`は他の規則を満たせば受理する。

所有matchは対象評価を一度行い、move型ならroot全体を消費する。field/index/参照からの部分moveは禁止のままにする。payload Bindは消費済みenumから新しい所有localを作る特別な境界であり、一般のprojection moveとして扱わない。Ignoreや空variantでも元のrootは消費済みとなる。

各armを同一の対象評価後のFlowStateから開始し、pattern localを追加してbodyを検査する。arm開始前のbinding長を保存し、通常終了・return・divergeの全出口でarm束縛を取り除く。既存FlowExitのjoinを使い、到達経路の外側localだけを共通状態へ戻す。loop/短絡の既存反復検査にも全armを接続する。

defer登録時の使用収集はsubjectと全armの外側束縛を保護し、patternとarm内localを外側captureへ含めない。実行時は逆順に対象・armを再評価し、消費とjoinを後続deferへ反映する。通常arm blockは既存defer frameを使い、return値の評価をframe実行より前に保つ。defer内のreturn/defer禁止検査もarmへ降りる。

returnsの文matchは、全armのblockが既存のreturn充足を満たす場合だけ充足する。所有のdiverge経路の除外とは別判定で、loopを新たにreturn充足へ数えない。

### Evaluation / ValidatedBoundary

`EvaluationPlanKind`へconstructorとmatchを追加し、既存OrderedAggregate・operand capture・read captureへ接続する。MatchPlanは解決済みmode、subjectの値またはread-only place capture、tag、各armのbinding取得を持つ。型・variant・scopeの再解決はしない。

- constructorのpayloadは順に評価し、後の式が前の場所を変えても値を保持する。既存のordered aggregate storageを使い、全payloadの取得後に有効tagを持つenumを完成させる。入れ子にも同じ計画を付ける。
- 所有対象はenum値のtempへ一度取得する。観察対象は場所pointerを一度取得し、そのtagを取得する。観察のためにmove型enum全体をコピーしない。
- pattern Bindは選択arm内でpayload順に値storageへ取得し、全部の取得をbodyより先に行う。Ignoreは読まない。
- 式matchはcomma列と同型の条件演算子`?:`で表す。Unit armはvoid式へ統一する。選択されないarmをprefixとして外へ持ち上げない。文matchはif/elseのblock列にする。網羅性を検査済みなので最後のarmはelseとし、架空のdefault値や実行時tag検査は加えない。
- 式matchのaggregate結果は、field/indexのreadや後続副作用をまたぐ保持が必要なら既存のread captureへ格納してから使う。Cの条件式・comma式の非lvalueへアドレスを取らず、C99の一時aggregateから配列要素pointerを次のsequence pointへ持ち越さない。
- 式matchのsubjectとarm式は外側の完全式に含め、armごとに独立した完全式としてslotを再採番しない。文matchのsubjectと各armの通常文はそれぞれ既存の完全式境界を使う。
- 新しい描画経路もPlanLedgerに種類とsiteを記録する。deferの複数描画は既存の扱いを確認し、計画の未描画・重複記録で整合性検査を弱めない。

ValidatedProgramには`enum_schema(EnumId)`、`constructor_at(Span)`、`match_at(Span)`、pattern使用の宣言対応、完成計画のread APIを追加する。constructorは引き続き非公開で、診断があるprogramから部分的な有効値を作れない。

### CNames / EnumEmission

enumはtagと名前付きunion memberを持つC structにする。tagには既存preludeの`u64`を使い、variant宣言順の値を`UINT64_C`で表す。利用者への数値tag公開やC enumのABIにはしない。payloadのあるvariantは順序付きmemberを持つ内部struct、引数なしvariantはunionが存在するときだけ共通のunsigned char dummy memberを0で初期化する。全variantが引数なしならunion自体を出さない。空struct/空unionは出力しない。

構築は選択variantだけのmemberを初期化する。tagに対応するmember以外を読まず、union全体の比較・byte比較・別variantへのtype punningを行わない。配列payloadは既存のwrapper型をmemberへ置き、C配列への直接代入を避ける。C定義順はTypeDefinitionの順に従う。

enum型名・tag/payload/member・temp名はCNames/NameRegistryが発行する。module・外部固定名・user名との衝突を同じ規則で避ける。式armのpattern storageは宣言Spanをkeyにした`TempRole::MatchBinding`で一意に割り当て、identifier-use→宣言の対応から参照する。通常localに同名の束縛があっても綴りだけで置き換えない。

pattern storageとmatch対象storageは関数呼出しごとのlocalとし、同じ関数内で別match・別armのstorageと共有しない。文armとそのdeferをまたいで生きるため、完全式ごとに再利用する既存slot poolへ入れない。既存temp要求と名前割当の入口を使い、roleでこの生存期間を区別する。未使用のpattern名でも意味解析上は束縛し、生成時は既存のunused抑制規約を適用する。

非enum programでは新たなtemp・型・helperを割り当てず、既存名の採番順も変えない。statement matchの新たなblockはdefer frameの境界に対応させる。

### ModuleIntegration

loaderがenumのModuleIdを付与し、全moduleの型名を本体検査前に登録する。公開enumの全variantは公開で、variant単位の可視性は設けない。constructorとpatternは同じqualified型解決を使う。

使用型の閉包はenumの全payloadとそのstruct/enum/配列をたどる。root型は既存どおり保持し、non-root型は到達する関数・型の使用から保持する。constructor/subject/result/binder型と全armのcall・str・演算helperを既存の走査へ載せる。保持対象の削減は検査後に行い、未使用関数も不正なら拒否する。

C境界ではenumを常に不受理とする。`#[repr(C)]`属性をenumへ付けた場合は属性位置、repr(C) structのenum含有はfield型位置、extern/exportは引数・戻り型位置で診断する。struct/配列を介したenum含有も見落とさず、move性の有無を許可条件にしない。既存のABI不正型で十分拒否される位置へ重ねて二件目の診断を出さない。

## Data Models

永続形式は追加しない。schemaのIDは統合program内だけで有効とし、siteのSpanは既存の全module通しoffsetを使う。constructorのenum/variant、patternのenum/variant、MatchSiteのarm順は元ASTと一致する。解決失敗は既存Unknown/Rejectedを通し、完成した計画にUnknownを含めない。

pattern束縛の宣言Spanは通常localの宣言Spanと同じ同一性を持つ。名前・型・可用性・C名を別の綴り表で再推測しない。move性は型全体で決まり、現在のtagや実行時flagへ格納しない。

## Error Handling

既存Diagnostic/Span/SourceMap/ParseAbortを使う。単独違反fixtureでは一件、後続の独立宣言は解析を続行する。字句→構文→意味解析の既存phase停止を維持し、失敗した名前・variant・型から派生診断を増やさない。

新しい診断の所有者は、形の違反がSyntax、型/網羅性/可視性がEnumTyping、利用不可・部分move・deferがOwnership、借用の重なりがReferences。codegenで診断を作らず、ValidatedProgramの不変条件違反は既存と同様に内部エラーとする。

## Testing Strategy

### Syntax・型・診断

- 1.1–1.6 / 2.1–2.3: 宣言順を入れ替えたenum/struct/配列、直接・間接循環、空variant併存、名前衝突、非公開型、constructor arity、禁止操作を公開compile入口で検査する。
- 3.1–3.6 / 4.1–4.4: 不足名、重複、末尾wildcard、別enum、禁止pattern、重複binder、arm内外のshadowing、既知variantでも他armの誤りを拒否することを検査する。
- 5.1–5.6: 期待型あり/なし、Unitの許可位置、配列/enum/struct/str/move結果、式とblockの混在、全arm returnと非復帰loopの違いを検査する。
- 9.5–9.7 / 10.1: `match`の既存関数・型・field・module使用、空条件block、bool式match、空match拒否、`: :`とcomment分割、後続宣言への回復、単独違反一件を固定する。

### 所有・参照・defer

- 6.1–6.7: 全variantでのmove分類、move配列拒否、全体消費とpayload再所有、全`_`、部分move拒否、return/divergeを除いた合流、loop再初期化、短絡の未実行経路。
- 4.5 / 7.1–7.5: 観察後に元enumを更新してもbinderが変わらない、index副作用とboundsが一度、shared/mutable参照仮引数、move payload Bind拒否、`&mut`式・一時借用拒否。
- 6.5 / 7.2: outer callの参照引数と全armの消費/借用衝突は拒否し、同一match内部の完了済み観察とarm内更新は受理する。別armの排他性と入れ子matchも検査する。
- 8.1–8.5: armごとのdefer、return値の先行評価、登録後の更新、全arm外側capture、patternの同名shadow、逆順の消費/保護、loop終了、停止時の非実行。

### C出力・実行

2.4–2.5 / 5.7 / 7.2 / 9.2–9.4 / 10.4について、constructor順序、対象一回、非選択arm、配列の値コピー、aggregate結果のprojection、観察後更新、再帰呼出し、同じ関数の複数matchでstorageが上書きされないことを固定oracleで確認する。

`tests/tagged_unions/run_matrix.ps1`は既存moves/references runnerと同じ記録形式を使い、gcc/clang × C99/C11/C17/C23 × O0/O2の16構成をhosted/freestandingそれぞれで実行する。freestandingは既存のcustom trap/caller方式で値・副作用・停止を観測し、単なるcompile-onlyで代替しない。全laneの入力hash・compiler実体/version・command・stdout/stderr・exitを保存する。runnerの集約契約は故意の失敗fixtureを使って検査する。

### 回帰・完成判定

実装前に開始版の非enum正常/異常fixtureについて生成C、診断、実行oracleを保存する。既存snapshotとmodule/defer/reference/moveの代表fixtureも含め、比較対象の一覧とhashを固定する。変更後に同じ入力・設定で比較し、差を無断でallowlistへ追加しない。

`tests/run_compact.ps1`、影響する既存matrix、fmt、warnings-denied clippyを直列に行う。変更Rustは同じcccc version・設定で`--no-cache`計測し、解析数・エラー・複雑な関数を記録する。完全ログが同じ対象版に対応する場合は再利用する。

10.2–10.3の文書例は実行fixtureと対応付ける。全58基準、独立レビューと修正後の再審査、`kiro-verify-completion`と`kiro-validate-impl`の証拠が揃って初めて技術的GOを判定する。設計レビューや手書きCの試作成功を実装検証に代用しない。

## Migration Strategy

1. 非enum baselineと受入対応を固定する。
2. enumの宣言・型・包含・C表現・構築を実装し、その時点で使えないmatchは受理しない。
3. matchの型/所有/参照契約と完成計画を接続し、式/文の実行経路を成立させる。
4. module・defer・loop・aggregate projectionの結合、全matrix・互換比較・文書を完成させる。

各実行単位の完了後に独立レビューする。未実装節点を黙って無視したり、検証済みでないASTをcodegenへ渡したりしない。正式承認・push・merge・releaseはこの設計の完了条件に含めない。

## Supporting References

- [要件](requirements.md)と[工程進行の委任](workflow-delegation.md)。正式採用と技術レビューを分ける。
- [調査記録](research.md)。source証拠、選択肢とC表現の小実験を記録する。
- [WG14 N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf): 6.5.15の同型構造体/unionとvoidの条件演算、6.5.16.1の構造体代入、6.5.17のcomma、6.7.8の指定初期化を利用する。
