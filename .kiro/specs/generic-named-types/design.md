# Design Document

## Overview

型引数を持つstruct/enumを具体的な型へ単相化し、利用者定義の容器やMaybe/Outcomeを既存の構築・match・所有・参照・deferと組み合わせて使えるようにする。要件の対象hashは`da749b781eb2529531136eeef29412167cefec2782c096da1e1d74862881f8c7`。設計の確定と工程進行は委任に基づく仮決定であり、正式human承認は保留する。

Programと通常関数本体は複製しない。名前付き型の宣言と、その具体化したschemaを別に管理する。具体型を完成させてから既存の意味検査へ渡し、ValidatedProgramから先は型変数を扱わない。

### Goals

- 明示的な複数型引数、有限の入れ子、module修飾、同じtemplateのcopy/move具体化を標準Cで動かす。
- 有限に収束するphantom型の定義と、無限に具体型を増やす定義を区別する。
- 型引数を経由しても既存の位置制約・可視性・ABI・所有の禁止を維持する。
- 型引数を持たない既存programの診断、生成Cと実行結果を維持する。

### Non-Goals

汎用関数、推論、trait/bounds、const generics、特殊化、型alias、組込Option/Result、`?`、generic型のC ABI公開、heap、自動解放、参照保存は実装しない。`as`による変換は既存の整数型間に限り、変換先の型引数表記を追加しない。

## Boundary Commitments

### This Spec Owns

| 境界 | 所有する契約 |
|---|---|
| GenericTypeSyntax | 型仮引数・型引数・構築のAST、型の閉じのtoken分割、source位置 |
| TypeInstantiation | 宣言解決、symbolic型式、具体keyとschema、展開停止、source使用の解決結果 |
| ConcreteTypeIntegration | 具体型を既存の型検査・move/参照/defer・C名・保持・C出力へ接続する |
| Validation | 要件対応、固定oracleの実生成C、拒否例、互換比較、利用文書 |

### Out of Boundary

通常関数本体の具体化やNodeIdの新設は行わない。既存のABI、match patternの種類、所有権、配列値の意味、評価順序は拡張しない。過去の承認hashで固定した仕様本文は書き換えない。

### Allowed Dependencies

ASTはtypesの型字面とdiagnosticのSpanを使う。semanticはASTから具体schemaを構築し、既存のstruct_graph・move・参照・評価計画へ渡す。validatedは成功したSemanticModelを包み、reachability・cnames・codegenは検証済みの具体情報だけを読む。typesからASTへ逆依存しない。外部crateやruntimeは追加しない。

### Revalidation Triggers

型syntax、宣言/具体型ID、source位置、schema順、C名割当て、公開型・ABIの検査、move有効性、到達可能性を変更するため、型検査、module、参照、move、defer、配列、enum/match、評価順序と非generic互換性を再検証する。実装後の変更は影響する検証だけを再実行し、対象入力の一致する完全ログを再利用する。

## Architecture

### Existing Architecture Analysis

現在はProgram内のstruct/enum宣言添字とStructId/EnumIdが一致する。RawGlobalIndexは宣言名、schema構築とsignature解決に使う。field/payloadの型もDeclarationTypesへsource Spanで登録するが、下流のfield/payloadの読み手は具体schemaを参照している。

型を引数別に複製すると同じfield Spanへ異なる型が対応するため、field/payloadをSpan表へ登録する経路を除き、具体schemaへ集約する。通常関数本体は従来どおり一度だけ解析する。調査根拠と比較案は`research.md`にある。

### Architecture Pattern & Boundary Map

```mermaid
flowchart TD
    P[Parser / source AST] --> D[Declaration index / symbolic type expressions]
    D --> G[Parameter growth analysis]
    D --> I[Concrete type builder / all static uses]
    G --> I
    I --> S[Frozen concrete schemas and origins]
    S --> M[Existing typing / ownership / references / evaluation]
    M --> V[ValidatedProgram]
    V --> R[Reachability]
    V --> N[C names]
    R --> C[Standard C generation]
    N --> C
```

型検査用の収集は未使用関数も対象にする。C出力の保持起点は既存のrootとexport契約を使い、未使用の具体化のC定義を除く。この二つの集合を混同しない。

### Technology Stack

Rust edition 2024と標準ライブラリだけを使う。新しい依存はない。出力は既存の標準C99以降で、gcc/clangとPowerShell/Pythonの既存検証環境を利用する。

## File Structure Plan

| ファイル | 作成/変更と責務 |
|---|---|
| `src/types.rs` | Named型の型引数、宣言ID/具体originの値型。ResolvedTypeは具体型のまま保つ |
| `src/ast.rs` | StructDef/EnumDefの型仮引数、StructLiteralの型引数 |
| `src/parser/generic_types.rs` | 新規。型仮引数/型引数list、型文脈の閉じ、明示型引数付き構築の共通処理 |
| `src/parser.rs`、`src/parser/tagged_unions.rs` | 宣言・型注釈・構築・pattern・回復を新しい構文へ接続 |
| `src/modules.rs` | 既存の`Lexer::with_base`と宣言module付与を利用。新しい型仮引数/入れ子型引数のSpanも同じsource baseを保つことを検証 |
| `src/semantic/generic_types.rs` | 新規。宣言からsymbolic型式、growth解析、具体化builder、origin・source使用表を構築 |
| `src/semantic.rs` | collect/resolve順、型解決、公開型・ABI・DeclarationTypesを接続 |
| `src/semantic/typing.rs`、`src/semantic/tagged_unions.rs` | 構築の具体型選択、対象originを使うpattern、型表示 |
| `src/semantic/moves.rs` | resolved配列の検査、具体化ごとの不正状態、origin由来の明示move属性 |
| `src/semantic/evaluation.rs`、`src/validated.rs` | 新しい型使用の収集・検証済み境界の不変条件を接続。本体計画の意味は維持 |
| `src/reachability.rs`、`src/cnames.rs` | 宣言添字依存をoriginへ置換し、保持と具体型別C名を決定 |
| `src/codegen.rs`、`src/codegen/tagged_unions.rs` | 具象schemaとC名を読む。templateからCを描画しない |
| `src/struct_graph.rs` | 既存の具体schemaの包含/定義順を利用。API変更が必要な場合だけ接続を更新 |
| `tests/generic_types_contract.rs`、`tests/generic_types_codegen.rs` | 新規。公開compileの受理/拒否、型同一性・停止条件・module・生成Cの契約 |
| `tests/generic_types/` | 新規。fixture、C driver、CSV oracle、32構成runnerと失敗契約、文書例の実行 |
| `docs/GENERIC_TYPES.md`、`examples/generic_types.cyt` | 新規。実行可能なMaybe/Outcome/Pairの例と制限 |
| `README.md`、`docs/LANGUAGE_SPEC.md`、`.kiro/steering/{product,tech,roadmap}.md` | 現在の利用範囲と検証状況を同期 |
| `.github/workflows/ci.yml` | 専用契約とmatrixを既存の証拠保存/失敗集約へ追加。実ファイル名は既存workflowに従う |

lexerのtoken化・Cargo設定・既存fixtureの期待値は変更しない。parser以外の型syntax走査は既存のmatch箇所を列挙して入れ子引数へ接続する。

## Components and Interfaces

### GenericTypeSyntax

`StructDef`と`EnumDef`に`type_parameters: Vec<Identifier>`を追加する。`TypeSyntax::Named`へ`arguments: Vec<TypeSyntax>`を追加し、型仮引数の使用も引数のないNamedとして保持する。型仮引数への束縛はsemanticが決める。StructLiteralは従来のname/moduleとfieldを維持し、型引数列を追加する。EnumConstructorは既存のTypeSyntaxで型引数を保持する。

`parse_type_syntax`は従来どおりpeekから読み、最後の型tokenをcurへ残す。型引数listは1個以上、comma区切り、末尾commaなし。型仮引数listは識別子だけを許可する。構築の`Name::<...>`と`module.Name::<...>`を読んだ後、`{`ならstruct、`::Variant(...)`ならenumとして解析する。型位置の`<...>`を式構築へ流用しない。patternの型名には型引数を許可せず、既存のvariant pathを保つ。

型の閉じを期待するときだけpeekのShrを二つのGt、GtEqをGtとAssignへ分ける。Parserにpendingの1tokenを保持し、`next_token`はpendingを優先してからlexerを読む。分割後は元の文字ごとのSpanとliteralを持つ。lexerから読んだInvalidの診断を一度だけ記録し、分割tokenで再記録しない。先読み処理がpendingを見落とさないことを検査する。既存のshift/比較のtokenと優先順位は変更しない。

`as`の変換先には型引数を導入せず、参照・配列の再帰先まで既存文法を使う。通常の型位置と同じ再帰parserへ型引数を許可するかを渡し、変換先では全階層で無効にする。`x as Plain < y`を型引数と誤読せず、従来の変換不可・未定義型・位置制約の診断を維持する。閉じだけの先読みでは`x as Plain < y > (z)`も曖昧なので、変換先だけの推測規則や追加構文は設けない。

module読込は既存の`Lexer::with_base`で全tokenへsource baseを加える。型仮引数、入れ子型引数、分割した閉じtokenも元tokenの絶対Spanを保ち、AST結合後に位置を再移動しない。回復時は既存のトップレベル境界まで前進し、壊れた`<>`や閉じ不足から独立した後続宣言を失わない。

### TypeInstantiation

#### Data Models

```rust
enum NamedTypeDeclId { Struct(usize), Enum(usize) }
enum ConcreteTypeId { Struct(StructId), Enum(EnumId) }
struct ConcreteOrigin {
    declaration: NamedTypeDeclId,
    arguments: Vec<ResolvedType>,
}
enum SymbolicType {
    Parameter(usize),
    Primitive(ResolvedType),
    Apply { declaration: NamedTypeDeclId, arguments: Vec<SymbolicType>, span: Span },
    Array { element: Box<SymbolicType>, length: u64, span: Span },
}
enum InstanceState { Expanding, Ready, Failed }
```

これはprivateな内部契約であり、公開APIや汎用frameworkを作らない。SymbolicTypeは型仮引数と固定名の束縛後にだけ構築する。Unit/refなど不正な型式は既存の位置診断を保存し、そのtemplateを不正とする。

具体keyは宣言IDと順序付きの具体型引数列。phantom引数もkeyに含める。HashMapを使う場合もIDの付番・出力は挿入順のVecを使い、mapの反復順に依存しない。非generic singletonのIDを従来の順で予約してから、sourceの決まった順序でgeneric instanceを追加する。宣言とsingletonの対応にはOptionを使い、templateに架空の具体IDを割り当てない。

#### Build and Freeze Contract

`collect_globals`が全宣言名とarity・属性を収集した後、固定名を宣言module、型仮引数をそのtemplateの添字へ解決する。定義名の衝突・arity・可視性・配列長・重複・非依存の禁止は未使用templateでも検査する。型引数名は使用moduleで先に解決してからtemplateへ渡す。

signature、非generic field/payload、local注釈、struct/enum構築、cast先、template中の型仮引数を含まない閉じた部分型式をseedにする。cast先は既存文法で書ける型の解決・誤り検査が対象で、型引数の構文を広げない。statementと全式を走査し、短絡・到達不能・未使用関数でも型を検査する。patternのtemplate名は具体化要求にせず、対象型との照合に使う。

使用側に書かれた型引数を内側から解決し終えてから、そのtemplateのfield/payloadを具体化する。新keyにはIDとExpanding状態を予約する。同一keyの再訪は予約済みIDを返し、新しい型を作らない。成功はReady、不正な型引数・展開・field/payloadはFailedとし、失敗keyを再展開しない。独立したseedは引き続き検査する。

source使用表は一つの使用位置に解決型または失敗を記録する。template field/payloadのSpanはここへ登録せず、置換した型を具体schemaだけに持つ。field/payloadのDeclarationTypes登録と、それらのSpanを除外する配列列挙の補助処理を除く。local・parameter・return・patternの既存表は保つ。

schemaを構築し、既存の値包含循環・move分類・位置制約を適用した後に具体型集合を凍結する。以後の本体型検査・参照・所有・評価計画・C出力は新しいinstanceを作らない。静的使用の収集漏れは内部不変条件違反として検査し、任意の型を既定値で補わない。診断のある入力はValidatedProgramを作らない。

#### Infinite Expansion Contract

型引数を包むconstructorはArrayと名前付き型のApplyで、型の分解・条件付き置換はない。templateごとの仮引数依存graphを作る。nodeは宣言IDと仮引数添字。

template Dのfield/payloadの全Apply Eを入れ子も含めて列挙する。Eの実引数iに現れるDの仮引数jごとに`(D,j) -> (E,i)`を張る。Eの実引数のrootから仮引数までにArrayまたは別Applyが一つ以上あればgrowth辺とする。E自身のheadは包むconstructorに数えない。固定の型引数には依存辺がなく、使用側の型構文からは辺を作らない。

強連結成分内にgrowth辺があれば、その成分のtemplateを展開する要求を有限の診断で拒否する。成分外から固定引数でそこへ進む場合も、実際のinstance要求時に同じ検査を通す。symbolic検査だけで未使用templateの全引数を仮に展開しない。型仮引数を含まない閉じた使用はseedなので検査する。

growthのない循環では、引数の選択・入替え・固定値による有限のkey集合を許す。同じkeyへの参照と実field/payloadの値包含循環は別であり、後者を既存struct_graphで拒否する。任意深さ上限、異なる引数で同じtemplateへ戻ったことだけの禁止、引数文字列の長さ比較は使わない。

### ConcreteTypeIntegration

#### Typing and Diagnostics

通常の型解決は、名前から宣言IDを解決し、空引数のsingletonまたは明示的な具体keyへ進む。struct literalとenum構築はsource使用の具体IDを使ってfield/payloadを検査する。match patternは宣言IDを対象EnumIdのoriginと照合し、その対象schemaのpayloadだけを読む。異なる具体化でも同じtemplateならpattern名を共有できるが、値やpayload型は混同しない。

型表示はoriginから`module.Name<A, B>`を再帰的に作る。C名は表示文字列を使わない。template宣言共通の診断と、instance固有の不正を区別し、一つの不正instanceのSpanを根拠に他instanceを無効化しない。

非generic型の既存診断は既存の文面・位置・順序で出す。先行収集で重複診断を発行しない。source使用の失敗は一度だけ報告し、後段はUnknownとして派生を抑止する。新しいtemplate/instanceの診断は使用の型引数と不正なfield/payloadを区別できる位置を持つ。診断整列は既存のsource順・安定順を維持する。

#### Ownership and Type Restrictions

明示moveはoriginの元宣言から読み、推移するmoveは具体field/payloadだけで固定点まで求める。phantom型引数からmoveを伝播させない。配列検査はresolved型をたどり、Tの置換結果がArrayでもmove配列を拒否する。元のArray構文がなければ使用型引数またはfield/payloadのSpanを使う。

template全体の不正状態と、具体IDごとの不正状態を別に持つ。既存の宣言範囲に診断があるかだけの有効性判定を、全instanceへ流用しない。値渡し、全体消費、観察、参照の重複、deferは既存の具体型の表を使う。Unit/ref型引数、参照保存、move配列は検証済み境界へ渡さない。

公開型検査はoriginの型引数も再帰的に調べ、phantomのprivate型漏出を拒否する。実storage依存とは別の走査にする。repr(C)属性とC固定名の参照は元宣言へ戻して確認する。templateへのrepr(C)、generic具体化を含むrepr(C) field、extern/exportの直接・間接のgeneric値を拒否する。

#### C Names, Retention and Generation

cnamesとreachabilityでProgram添字からStructId/EnumIdを直接作る処理をorigin/singleton対応へ移す。非genericの名前割当て順・候補baseは維持する。genericの内部baseは具体IDと役割を使い、既存NameRegistryで衝突を解決する。別moduleの同名template、同じ関数内の複数具体化、empty structにも固有名を割り当てる。

rootの通常関数・非generic singletonとexportは従来どおり保持する。template自体はC定義の起点にせず、保持関数・型の実使用から必要な具体schemaをたどる。genericを含む場合はimportなしのKeepSet::Allを使わず、このclosureを求める。phantom引数は検査と型同一性に残すが、実field/payloadに不要なC型定義の保持には使わない。

既存のstruct_graphの定義順とschema別のC描画を再利用する。型引数のないprogramでは具体化追加がなく、ID、型定義順、C名、helper、snapshotを維持する。新しい式の評価計画は作らず、具体型になった構築・matchを既存計画へ接続する。slotや一時名は具体型を区別し、再帰呼び出しは関数localで独立する。

### Validation

`tests/test_support/CapturedCommand.psm1`、既存のC record/停止handler、証拠packを再利用する。専用runnerは既存のtagged-unions matrixの記録形式・失敗判定に揃え、生成Cや実行結果から期待値を作らない。exe/objectは`executables/`、caseログは`observations/`へ置き、Linuxのファイル名衝突を持ち込まない。

## Requirements Traceability

| 基準 | 設計/検証の入口 |
|---|---|
| 1.1, 1.2, 1.3, 1.4, 1.5 | GenericTypeSyntax、symbolic宣言検査、decl受理/拒否契約 |
| 2.1, 2.2, 2.3 | 具体key/origin、型同一性・phantom・型引数入替え契約 |
| 2.4, 2.5, 2.6 | 型引数parser、seed解決、入れ子/arity/型位置の契約 |
| 3.1, 3.2, 3.3 | 明示構築parser、具体schema型検査、構築順matrix |
| 3.4, 3.5, 3.6 | pattern宣言ID照合、対象schema、異種instance同時実行 |
| 4.1, 4.2 | 宣言module/使用moduleの別解決、module契約 |
| 4.3, 4.4 | origin引数とsymbolic固定名の公開型検査 |
| 4.5 | singleton起点と具体schema保持、不要定義の生成C検査 |
| 5.1, 5.2 | 具体move固定点、異種copy/moveの受理/再使用拒否 |
| 5.3, 5.4 | 既存参照/観察/deferへ具体型を渡す契約・実行matrix |
| 5.5, 5.6 | resolved配列検査、型引数経由の禁止、配列独立性/境界matrix |
| 6.1, 6.2 | symbolic検査、閉じたseed、具体ID別の位置制約 |
| 6.3, 6.4 | struct_graphとgrowth SCCの別判定、有限/無限/循環の対 |
| 6.5 | source使用結果、Unknown、診断抑止と後続宣言回復 |
| 7.1, 7.2 | 凍結schema、NameRegistry、既存描画、32構成実行 |
| 7.3 | originを使うABI/属性検査、直接/間接の拒否 |
| 7.4 | ID/命名順・診断維持、開始版との生成/診断/実行比較 |
| 7.5 | 構文/型の未対応診断、既存識別子の互換契約 |
| 8.1, 8.2, 8.3, 8.4 | 利用文書、専用runner、完全ログ、受入対応表、最終審査 |

## Testing Strategy

| 検証群 | 最低限の具体例と固定する振る舞い |
|---|---|
| 宣言/構文 | struct/enum、複数引数、shadow、arity、empty/trailing comma拒否、`>>`と`>=`の分割、shift/比較維持、回復位置 |
| 同一性/配置 | 同一instance再使用、型引数の順序、別宣言同形、phantom引数、入れ子/配列/参照引数/signature/local/return |
| module/公開型 | 宣言側と使用側の同名別型、別import経路同一型、private template/phantom private引数拒否、未使用の不正template |
| 有限展開 | `Holder<Holder<i32>>`、`A<T>{v:B<A<i32>>}`とphantom Bの有限収束、`A<T>{v:B<A<T>>}`のsame-key、`P<T,U>{v:Ph<P<U,T>>}`の入替え |
| 無限展開/包含 | Growの直接growth、相互growth、`Ph<P<U,[T;1]>>`の入替えgrowth、array/struct/enumのexact値包含循環。各拒否はprocess timeoutではなく診断と非C出力を要求 |
| 所有/禁止 | 同一templateのcopy/move同時使用、phantom move引数はcopy、Tを配列へ置換したmove配列拒否、Unit/ref/ABI迂回、別instanceへの不正伝播を防ぐ |
| 実行matrix | Pair、Maybe、Outcome、異種instance、全payload評価順、match/観察、module、copy配列の独立性・境界停止、move/defer、通常関数の再帰。全32構成を固定CSVの値・trace・停止へ照合 |
| runner契約 | 壊れたoracle、欠落/重複case/lane、開始失敗、timeout、stdout/stderr/exit不一致、入力変更を失敗とする負対照 |
| 非generic互換 | 開始版compilerを隔離buildし、既存snapshot/E2E corpus、保存診断・関連fixtureを同一絶対pathで両版へ渡し、生成C・診断・exit・実行観測を比較 |
| 文書例 | docs内の完全programから受理/拒否例を抽出してコンパイル・実行。標準Option/Resultと汎用関数の未提供を明記 |

標準検証は`pwsh -NoProfile -File tests/run_compact.ps1`。関連はtagged-unions・references・moves・defer・array_bounds・modules・reachability・評価順序を対象にし、変更入力と既存完全ログの一致を確認して必要範囲を直列実行する。fmt、warnings-denied clippy、同版・同設定のccccで変更Rustの前後値・対象数・parse errorを記録する。

## Error Handling and Verification Gates

構文と型の失敗は既存Diagnostic/Span/ParseAbortを使い、標準Cを出力しない。builderのExpanding/Failedを検証済み境界へ流さない。独立した誤りの収集は維持する。無限展開の診断は型引数の使用または依存箇所を示し、生成CやC compilerの失敗で代替しない。

各taskはRED、実装、対象検証、独立レビューと修正再確認で進める。全機能の完了には42基準の実在入口と結果、標準/関連回帰、実生成C、非generic比較、設計境界と未解決指摘の確認を要する。途中の未接続な構文は専用診断で拒否し、最終受理の完了と区別する。技術的GOと正式human承認・merge・releaseを分ける。
