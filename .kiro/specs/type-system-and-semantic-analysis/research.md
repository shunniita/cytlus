# Implementation Gap Analysis

## 分析メタデータ

- Feature: `type-system-and-semantic-analysis`
- 分析日: 2026-08-21
- Branch: `type-system-spec`
- HEAD: `985ce01`
- Requirements status: generated / **承認済み**
- External dependencies: `Cargo.toml` の依存は空であり、本仕様も外部crateを必要としないため外部調査は省略

> [!WARNING]
> この分析はrequirements承認前に作成した技術情報であり、design決定ではない。`Unit`の名前空間、配列長、診断の集約、束縛の可視化時点は承認済みrequirementsが定めており、そちらが正本である。

## Analysis Summary

- 現在のコンパイル経路は `Lexer → Parser → numeric_context → CodeGenerator` で、steeringが想定するSemantic Analyzerは存在しない。
- 型注釈は4箇所で `String` / `Option<String>` として保持され、型の構造と型字句の`Span`が失われる。未知型や入れ子配列を正確な位置で診断するには、Span付きの型表現が必要になる。
- `Diagnostic`、`CompileFailure`、安定したソース順ソート、失敗時のCodegen抑止、CLIの5行表示は再利用できる。意味診断を既存経路へ追加する土台はある。
- 名前表、スコープスタック、関数シグネチャ表、構造体スキーマ、構造体依存グラフはすべて新規能力になる。
- 既存19ケースのsnapshot、gcc E2E、clang E2EはすべてPASSしており、正常系の文字単位互換と実行結果を守る強いoracleとして利用できる。

## 1. Current State Investigation

### 1.1 現在のコンパイル経路

`src/lib.rs` の `compile` は次の順で処理する。

1. `Lexer` と `Parser` で `Program` を生成する。
2. 字句・構文診断が1件でもあれば、`Span.start`で安定ソートして`CompileFailure`を返す。
3. `validate_numeric_contexts` が整数リテラルの暫定的な出力文脈を検証する。
4. `ValidatedNumericProgram` だけを `CodeGenerator` に渡す。

再利用できる重要な契約は、「診断がある入力をCodegenへ渡さない」ことと、「検証済みview以外からCodegenを構築できない」ことである。一方、意味解析結果とnumeric validation結果を同時に表す統合済みの入力境界はない。

### 1.2 ASTと型注釈

現在の型注釈は以下の文字列である。

| AST位置 | 現在の表現 | 主な不足 |
|---|---|---|
| `StructField.field_type` | `String` | 型構造、型Span、配列次元を保持できない |
| `FunctionDef.return_type` | `String` | 省略時`void`と明示型の由来を区別できない |
| `Parameter.param_type` | `String` | 配列型を構文として保持できない |
| `Statement::Let.value_type` | `Option<String>` | 配列を文字列として再解析する必要がある |

名前を持つAST nodeは`Token`を保持しているため、変数・関数・フィールド参照の位置診断には既存の`Span`を利用できる。しかし型名は文字列へ変換された時点で型トークンの位置を失う。

型表現の候補として、少なくとも次の情報が必要になる。

- primitiveの種類
- `Unit`
- 構造体名とそのSpan
- 固定長配列の要素型、要素数、型全体および各次元のSpan
- 戻り値型が省略されたか明示されたかという由来情報

型をenum値としてASTへ直接保持する案と、ASTには`TypeId`を保持して別arenaで管理する案がある。現規模では前者が単純だが、後続の型推論やジェネリクスまで見越す場合は後者もdesignで比較する価値がある。

### 1.3 型構文の入口

- 戻り値、parameter、struct fieldは`expect_type_token`で1tokenだけ読む。
- `let`だけが`[type; size]`を特別扱いする。
- `token_starts_type`はprimitive、`Ident`、`void`を開始tokenとして認める。
- 配列長の整数範囲guardは既に存在するが、`let`の1次元配列だけから到達する。

4位置から共有する再帰的な型構文入口が存在しない。入れ子配列と、parameter／戻り値配列を「構文として理解した後に未対応診断へ変える」ためには、全位置で同じ型treeを構築する必要がある。

### 1.4 Code Generator

再利用可能な部分:

- primitive typedefの既存出力
- 関数prototypeと定義が`format_signature`を共有していること
- `ValidatedNumericProgram`しか受け取らないCodegen gate
- 式・文の既存出力と19件のsnapshot oracle

不足している部分:

- parameter、戻り値、struct fieldは型文字列をそのままCへ連結する。
- `let`配列だけが`"[i32; 3]"`を`;`で分割し、C宣言子へ変換する。
- 入れ子配列では分割数が2を超え、fallbackが不正なCを生成する。
- 構造体はソース順に出力されるため、値として後方定義の構造体を含む場合にCの完全型要件を満たせない。

型と識別子からC宣言子を組み立てる処理を一本化する必要がある。`[[i32; 3]; 2]`を`i32 name[2][3]`へ写像するとき、型の再帰構造を保ったまま名前の後ろへ次元を配置する必要がある。

### 1.5 診断基盤

以下はそのまま再利用できる。

- byte offsetの半開区間を正本とする`Span`
- `Diagnostic { message, span }`
- ソース名を診断集合へ束縛する`CompileFailure`
- 5行形式の`render`
- CLIのstdout空、stderr表示、非0終了コード
- 同位置の検出順を保つ安定ソート

新しいerror codeやseverityは要件に無く、追加すると既存表示契約を広げるため現時点では不要である。主なgapは診断値ではなく、型Spanの欠落、派生診断抑制、semanticとnumericの診断集約方法にある。

### 1.6 名前、スコープ、シグネチャ

`Program`が全関数と全構造体を別々のvectorに保持するため、body解析前にglobal宣言を収集する形とは相性がよい。また、`BlockStatement`と`if`／`else`／`while`の木構造はスコープ境界として再利用できる。

一方、現コードには次が存在しない。

- global function table
- global struct table
- function signature table
- lexical scope stack
- 宣言位置より前の参照判定
- duplicate declaration検査
- call arity検査
- struct field schema
- member receiverの構造体型を追跡する情報

forward function callを許すには、全シグネチャを収集してからbodyを解析する複数passが必要になる。parameterはfunction root scopeへ先に登録し、`let`はソース順に登録する必要がある。

### 1.7 構造体依存グラフ

構造体リテラルは明示的な構造体名とfield名tokenを持つため、unknown／missing／duplicate fieldの検査には一般の型推論を必要としない。

構造体fieldの型解決では、次の追加能力が必要になる。

- struct名からfield schemaへの表
- 配列を剥がした「値として含む構造体」への依存edge
- direct／indirect／array-mediated cycleの検出
- 非循環の前方参照を標準Cで出力できる順序情報

ASTの`program.structs`を破壊的に並べ替えると診断順や将来のsource mappingへ影響する。ソース順は保ち、意味解析結果として安定した出力順metadataを持つ案も比較対象になる。

### 1.8 `numeric_context`との暫定境界

`numeric_context`は一般型推論を行わず、wide integerの限られた文脈だけを検証する既存の暫定境界である。`value_type.as_deref() == Some("u64")`に直接依存しているため、型表現の移行時にはtyped comparisonへ置き換える必要がある。

このmoduleは後続の`core-type-checking-and-inference`で撤去予定である。本specの意味解析へ機能を吸収すると撤去条件と責任境界が曖昧になるため、現oracleを維持したまま接続方法だけを変更する案が安全である。

## 2. Requirement-to-Asset Map

| Requirement | 既存資産 | Gap / Constraint | 状態 |
|---|---|---|---|
| R1 型注釈統一 | parserのprimitive型判定、`let`配列長guard、AST token、array snapshot | Span付き型表現、再帰型parser、4位置共通入口、`Unit`／`void`規則、入れ子C宣言子 | **Missing** |
| R2 スコープと名前解決 | `Identifier`のToken、`BlockStatement`、if／while AST、forward-call fixture | symbol table、scope stack、逐次宣言、shadowing、未定義名とuse-before-declare | **Missing** |
| R3 構造体解決 | struct AST、struct literal、member access、struct E2E | struct schema、前方参照、cycle検出、重複／不足／未知field、安定したC出力順 | **Missing** |
| R4 宣言一意性とarity | function AST、call AST、prototype出力、recursion／forward-call fixture | signature table、duplicate function／parameter、引数個数検査 | **Missing** |
| R5 未対応guard | ParseAbort、位置付き構文診断、CLI失敗契約 | 完全な配列型treeを作った後のparameter／return guard、無注釈配列診断、文面oracle | **Missing** |
| R6 回帰と診断 | `CompileFailure`、安定ソート、CLI 5行、54 unit + 52 integration、19 snapshot、gcc／clang E2E | semantic診断の件数・派生抑制test、semantic/numeric集約、`e35777d` oracleの固定方法 | **Constraint** |

## 3. Integration Surfaces and Technical Needs

### 3.1 想定される複数pass

designで検討すべき処理単位は次のとおりである。これは順序の確定ではなく、必要能力の分解である。

1. 型構文をSpan付き型treeへ変換する。
2. global struct名とfunction signatureを収集し、重複を検査する。
3. struct field型を解決し、値依存graphとcycleを検査する。
4. 各function bodyをscope stackで走査する。
5. call arity、struct literal、限定されたmember accessを検査する。
6. semanticとnumericの診断を既存のsource-order契約へ統合する。
7. すべて成功した場合だけCodegen可能なviewを構築する。

### 3.2 Codegen入力境界

現在のCodegenは`ValidatedNumericProgram`を受け取る。意味解析を追加すると、少なくとも次の案がある。

- semantic検証後の`Program`をnumeric validatorへ渡し、既存viewをそのままCodegenへ渡す。
- semantic metadataとnumeric emissionをまとめた新しい`ValidatedProgram`を作る。
- typed ASTそのものをsemantic結果として返し、numeric情報をside tableで添える。

前方構造体の出力順、member receiverの型情報、将来の式型情報をCodegenが必要とする場合、既存viewだけでは不足する。反対に、本specで過剰なtyped side tableを作ると後続specの型推論責任へ侵入する。この境界はdesignの主要判断になる。

### 3.3 診断の集約

parser診断時にsemanticを実行しない現行gateはR6.7と整合する。parserが成功した後、semanticとnumericを直列に短絡すると、後段にある独立診断を失う可能性がある。両validatorを実行して診断をmergeする案と、責任順に短絡する案を、requirementsの診断件数契約と合わせて決める必要がある。

派生診断抑制は`Diagnostic`型ではなくsemantic walker側で行う必要がある。unresolvedな式へ「unknown type」を伝播させ、上位式のfield／arity／type診断を抑止しつつ、同じ構造体リテラルに残るmissing fieldのような独立エラーは報告する仕組みが必要になる。

### 3.4 Member accessの限定範囲

一般型推論は後続specの責任だが、R3.9は構造体型が確定する場合のmember検査を要求する。少なくとも次は本specだけで追跡できる。

- 明示的な構造体型注釈を持つbinding
- 構造体型parameter
- 直接のstruct literal
- `let p = Point { ... }`という既存の局所的推定

function callの戻り値や複合式からreceiver型を導く範囲は、後続の型推論との境界をdesignで固定する必要がある。

## 4. Implementation Approach Options

### Option A: 既存moduleの延長を中心にする

**概要**

- 型enumを`ast.rs`へ追加する。
- 再帰型parserを`parser.rs`へ追加する。
- 名前検査をparser後処理または既存moduleへ追加する。
- C宣言子helperを`codegen.rs`内へ追加する。

**利点**

- 新規fileと公開interfaceが少ない。
- 初期差分を小さく見せやすい。
- 既存visitorやテストhelperへ直接接続できる。

**欠点**

- 1,400行超の`parser.rs`と400行超の`codegen.rs`がさらに肥大化する。
- steeringのSemantic Analyzer責任が独立しない。
- parser、名前解決、C出力の境界が混ざり、後続の型推論へ移行しにくい。
- 検証済み入力の生成責任が曖昧になりやすい。

**評価**: 実装量は抑えられるが、境界違反と将来の再分割リスクが高い。

### Option B: 新規componentを中心に分離する

**概要例**

- `types.rs`: 型表現と型注釈の共通値
- `semantic.rs`: symbol、scope、signature、struct graph、診断
- `c_declarator.rs`: 型と名前からC宣言子を構築
- `validated_program.rs`: semanticとnumericの検証済み入力境界

**利点**

- 責任と依存方向が明確になる。
- scope、graph、declaratorを単体テストしやすい。
- 後続の型推論specがsemantic境界を拡張しやすい。

**欠点**

- 小規模な現リポジトリに対してmodule数とinterfaceが急増する。
- AST、numeric_context、Codegenを同時に移行するbig-bangになりやすい。
- 既存の文字単位snapshotを維持しながら全面置換する難度が高い。

**評価**: 長期境界は明確だが、初回移行の回帰リスクが高い。

### Option C: Hybridで責任境界だけを先に立てる

**概要例**

- 型表現は`ast.rs`近傍または小さな`types.rs`へ追加する。
- parserには4位置共通の再帰型入口だけを追加する。
- semantic analyzerと検証済みgateは新規moduleとして分離する。
- C宣言子は最初は`codegen.rs`のprivate helperに集約し、責任が成熟した後に必要なら分離する。
- `Diagnostic`、`numeric_context`、CLI、既存テスト資産は維持する。

**利点**

- Semantic Analyzerの境界を確保しつつ、既存資産を最大限再利用できる。
- type parser、semantic pass、declaratorを段階的にRED/GREENできる。
- `numeric_context`の暫定契約を後続specまで保持しやすい。
- snapshot差分の原因を段階ごとに限定しやすい。

**欠点**

- 移行中は旧文字列表現と新型表現のadapterが一時的に必要になる可能性がある。
- private helperを分離する終了条件を定めないと中間構造が残る。
- semantic metadataとnumeric metadataの統合方法は別途設計が必要になる。

**評価**: 現在のコード規模、後続spec、回帰oracleの強さを合わせると、designで第一候補として比較する価値が高い。ただし現時点では実装方針として確定しない。

## 5. Complexity and Risk

### Effort

**L（1〜2週間）**

理由:

- AST型表現の横断変更
- 4位置のparser統合
- 複数passのsemantic analyzer新設
- scope／signature／struct graphの新設
- Codegen declaratorの共通化
- semantic、numeric、Codegen gateの接続
- 53 acceptance criteriaに対応する正常系・異常系testの追加

未確定要件が実装中に拡張された場合、またはtyped AST／TypeId migrationを一度に完成させる場合は**XL（2週間超）**へ上振れする。

### Risk

**High**

理由:

- 型文字列を参照するAST、parser、numeric_context、Codegenが同時に変わる。
- 正常系の生成Cは文字単位互換を要求される。
- semanticとnumericの診断集約は、件数・順序・二次診断抑制へ影響する。
- 構造体の前方参照とcycle検出には、source orderとC出力順の2種類の順序がある。
- 本featureのrequirementsが未承認であり、いくつかの言語規則がまだ動く可能性がある。

## 6. Existing Test Assets and Missing RED Coverage

### 6.1 Fresh baseline at `985ce01`

| Command | Result |
|---|---|
| `cargo test --all-targets` | PASS: 106 / FAIL: 0 |
| `pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1` | PASS: 19 / FAIL: 0 / SKIP: 0 |
| `pwsh -NoProfile -File tests/e2e/run_e2e.ps1 -Compiler gcc` | PASS: 19 / FAIL: 0 / SKIP: 0 |
| `pwsh -NoProfile -File tests/e2e/run_e2e.ps1 -Compiler clang` | PASS: 19 / FAIL: 0 / SKIP: 0 |

`e35777d`から`985ce01`までの`src/`、`tests/`、`examples/`には差分が無いため、現在の19 snapshotはR6の基準commitと同じコード生成器によるoracleである。

### 6.2 再利用できるtest infrastructure

- parser unit test: AST構造と型構文
- `tests/compile.rs`: `compile`の成功／失敗とCodegen抑止
- `tests/diagnostics.rs`: 診断件数、Span、source order、cascade抑止
- `tests/cli.rs`: stdout、stderr、終了コード、5行表示
- snapshot runner: 正常系C出力の文字単位比較
- E2E runner: gcc／clangでC11 compileと実行結果を検証
- numeric tests: 配列長を含む整数字句の保持範囲と既存oracle

### 6.3 主な不足RED case

**R1**

- 全primitiveを4つの型位置で認識
- 明示`Unit`、省略return、禁止3位置、`struct Unit`、`void`全位置
- struct field配列、入れ子配列、C declaratorの次元順
- parameter／return配列をsyntax errorではなくunsupported診断へ変換

**R2**

- undefined variable／function
- use-before-declare
- same-scope redeclare
- parameterとfunction-root localの衝突
- inner shadowing、最も内側のbindingへの解決、scope退出後の不可視化
- 独立した複数の未定義名をsource orderで報告

**R3**

- unknown struct literal／type annotation
- acyclic forward struct reference
- direct／indirect／array-mediated value cycle
- duplicate struct／field declaration
- struct literalのunknown／missing／duplicate field
- unknown member access
- unknown fieldとmissing fieldを独立した2診断として報告

**R4**

- too few／too many arguments
- matching arityの正常系
- duplicate function／parameter
- global収集失敗時の派生arity診断抑制

**R5・R6**

- 無注釈配列の専用診断
- unsupported診断に対象機能語と未対応の旨を含める
- semantic診断のCLI 5行表示、stdout空、非0終了
- syntax error時にsemantic診断を完全抑止
- 同一unknown nameからの派生診断抑止
- 19 fixtureの`e35777d` byte oracle固定

## 7. Research Needed Before Design Approval

以下はgap分析で決定せず、requirements修正またはdesign researchへ持ち越す。

1. **`Unit`の名前空間**  
   Requirementsは`struct Unit`を拒否するが、function名、parameter名、local binding名の`Unit`をどう扱うか未確定である。現在のC出力には`typedef void Unit;`があり、Cのordinary identifier namespaceとの衝突も考慮が必要になる。

2. **`Unit`のC表記と回帰契約**  
   現在は戻り値省略が内部文字列`void`、明示`-> Unit`は`Unit`として出力される。R6の文字単位互換を維持するか、常にCの`void`へ正規化するかを要件とdesignで整合させる必要がある。

3. **配列長の意味規則**  
   既存guardは整数を保持できるかだけを検査する。長さ0、C実装が扱えない巨大長、`[Unit; N]`を本specで拒否するか、後続型検査へ移すかが未確定である。

4. **`let` initializer中の同名binding可視性**  
   `let x = x;`で右辺を外側の`x`へ解決するか、新しい`x`の自己参照として扱うかが未規定である。素のCへ写像した場合のshadowing挙動とも整合させる必要がある。

5. **識別子namespace**  
   function、struct、valueの名前空間をCyan上で分けるか、同名を拒否するか、C出力時にmangleするかが未確定である。Cのtypedef名とfunction名は同じordinary namespaceに入る。

6. **semanticとnumericの診断集約**  
   parser-cleanな入力で両validatorが独立した診断を持つ場合、両方を報告するか先行段階で短絡するかを決める必要がある。

7. **member receiver型の追跡範囲**  
   明示注釈と直接struct literalを越えて、function returnや入れ子memberまで本specで追跡する範囲を後続型推論との境界として固定する必要がある。

8. **構造体出力順の安定規則**  
   非循環の前方参照を解決するために順序を変更する場合、同順位の構造体をsource orderで安定させるか、別のtie-breakを使うかを決める必要がある。

9. **R6 baselineの実行可能な範囲**  
   任意の旧ソース全体を自動検証することはできない。19 snapshotをcanonical corpusとし、追加の代表ケースで一般契約を補う方法をdesignで明文化する必要がある。

## 8. Recommendations for Design Phase

- Requirementsを先に再レビューし、`approvals.requirements.approved`を人間の判断で更新してからdesignを確定する。
- Option Cを第一比較対象とし、Option Bの明確な境界とOption Aの差分量を対照にして選ぶ。
- 型Spanと型の由来を失わないデータ契約を、parser／semantic／Codegenの共通前提として最初に決める。
- semantic passの入力・出力と、Codegen可能であることを保証するsealed gateを設計する。
- struct graph、scope stack、signature table、diagnostic cascadeを独立して単体検証できる境界にする。
- `numeric_context`は本specで吸収せず、typed annotationへの最小適応と既存oracle維持に限定する。
- 実装taskは型構文、semantic global pass、scope/body pass、struct graph、Codegen declarator、diagnostic integration、回帰検証の順に独立したRED evidenceを持てる単位へ分割する。

## Conclusion

既存コードは診断表示と回帰検証の基盤が強く、全置換は不要である。しかし型注釈、名前解決、構造体依存、Codegen宣言子は責任境界そのものが欠けており、単純なparser追加では要件を満たせない。主な設計課題は、新しい型・semantic情報を既存の`numeric_context`とCodegen gateへどう接続し、文字単位の正常系互換と診断件数契約を同時に守るかである。

---

# Design Discovery and Synthesis

## Summary

- **Feature**: `type-system-and-semantic-analysis`
- **Discovery Scope**: Extension（既存コンパイラpipelineへの意味解析フェーズ追加）
- **Key Findings**:
  - `ValidatedNumericProgram` は `Span` をキーにしたside table（`emission_for(span)`）で検証済み
    metadataをASTへ後付けしている。ASTを型付きへ全面移行せずにsemantic metadataを渡す
    既存パターンとして再利用できる。
  - 型文字列の再パースは `codegen.rs` の `let` 1箇所だけで、残り3位置は型文字列をCへ直結して
    いる。宣言子生成を1関数へ集約すれば、4位置すべてが同じ経路になる。
  - 承認済みrequirementsの53基準は、実質4つの能力（共有型構文、名前解決、構造体グラフ、
    C宣言子）へ畳める。個別の例外処理は要らない。

## Research Log

### 既存の検証済みviewの形

- **Context**: semantic結果をCodegenへ渡す方法を、ASTの全面型付け無しで決める必要がある。
- **Sources Consulted**: `src/numeric_context.rs:25-43`、`src/codegen.rs:55`、`src/lib.rs:57-66`
- **Findings**:
  - `ValidatedNumericProgram` はfield非公開、`program()` と `emission_for(span)` だけを公開する。
  - `emission_for` は未解決Spanでpanicする。検証済みviewの不変条件を実行時に主張している。
  - `CodeGenerator::new` は検証済みviewしか受け取らない。診断がある入力はCodegenへ到達しない。
- **Implications**: 同じ形の `ValidatedProgram` を作り、semanticとnumericの両方を封じたgateにする。
  Span-keyed side tableをsemantic側でも採る。宣言のIdentifier Spanをkeyにすれば、戻り値型が
  省略された関数にも一意なkeyが割り当てられる。

### 型文字列がCへ届く4つの経路

- **Context**: R1.1が4位置の統一を要求するが、現状の経路が位置ごとに違う。
- **Sources Consulted**: `src/codegen.rs:128,136-149,222-255`、`src/parser.rs:194-199,866-868`
- **Findings**:
  - struct field、parameter、戻り値は型文字列をそのままCへ連結する。
  - `let` だけが `"[i32; 3]"` を `;` で分割してC宣言子へ変換し、分割数が2でないとき不正なCへ落ちる。
  - parserの `expect_type_token` は型の開始token種だけを見る。入れ子配列も配列parameterも表現できない。
- **Implications**: 再帰的な型構文入口を1つ作り、`ResolvedType` と名前からC宣言子を組み立てる
  関数を1つ置く。R1.2、R1.3、R1.4、R1.13はすべてこの1関数の責務になる。

### 既存corpusが変更経路を踏むか

- **Context**: R6.1は19 fixtureの文字単位一致を要求する。設計変更が出力を動かすと回帰する。
- **Sources Consulted**: `tests/snapshot/expected/*.c`、`tests/e2e/cases/*.cyan`、実測
- **Findings**:
  - 全34関数が明示戻り値を持ち、戻り値省略・`-> Unit`・`-> void` はいずれも0件。
  - `typedef void Unit;` は19 snapshot全件のpreludeにあり、`Unit` が型として現れる箇所は0件。
  - 値として他structを含むstructはfixtureに無いため、topological orderはsource orderと一致する。
- **Implications**: `Unit` のC表記正規化とstruct出力順の変更は、いずれもcorpusの出力を動かさない。
  R6.1は設計上の追加防御なしに満たせる。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|--------|-------------|-----------|---------------------|-------|
| A: 既存module延長 | 型enumを `ast.rs` へ、名前検査を `parser.rs` 後処理へ | 新規fileが少ない | `parser.rs` 1433行がさらに肥大。Semantic Analyzerの責任が独立しない | 却下 |
| B: 全面component分離 | types/semantic/c_declarator/validated を同時新設 | 長期境界が明確 | AST・numeric_context・Codegenの同時移行でbig-bangになる | 却下 |
| C: Hybrid | 型表現と意味解析を分離し、C宣言子はCodegen内のhelperへ集約 | 境界を確保しつつ段階的にRED/GREENできる | 移行中にadapterが要る可能性 | **採用** |

## Design Decisions

### Decision: 型表現は再帰enum、arenaとTypeIdは導入しない

- **Context**: gap analysisは「後続の型推論やジェネリクスまで見越すなら `TypeId` + arena も比較する
  価値がある」と残していた。steering roadmapは単相化を前提として確定させている。
- **Alternatives Considered**:
  1. `ResolvedType` を再帰enumとして持つ
  2. ASTは `TypeId` を持ち、型実体は別arenaで管理する
- **Selected Approach**: 再帰enum。`Array` は `Box<ResolvedType>`、構造体は `StructId` で参照する。
- **Rationale**: roadmapの選定基準は「型を構造として保持し、将来 type parameter を substitute できる形か」
  である。再帰enumは構造をそのまま持つため、型引数の置換は木の書き換えとして表現できる。arenaは
  現時点で消費者が1つしか無く、間接層だけが増える。
- **Trade-offs**: 深い入れ子でBoxの割り当てが増えるが、型注釈の深さは実用上小さい。将来
  共有と同一性比較が必要になった時点でarenaへ寄せる余地は残る。
- **Follow-up**: 単相化を実装するspecで、置換が木の書き換えで足りるかを再確認する。

### Decision: numeric validatorはsyntacticなまま据え置き、semanticへ依存させない

- **Context**: R6.8は両検査の独立した診断を両方報告することを要求する。一方 `numeric_context` は
  `value_type.as_deref() == Some("u64")` という型文字列比較に依存している。
- **Alternatives Considered**:
  1. numericをsemanticの後段にして `ResolvedType` を参照させる
  2. numericをsyntacticなまま `TypeSyntax` 比較へ置き換える
- **Selected Approach**: 2。`TypeSyntax::Named { name: "u64" }` の照合へ変えるだけに留める。
- **Rationale**: 1にすると両者が直列になり、semanticが診断を出した時点でnumericの独立診断が
  失われる。R6.8に反する。また `numeric-literal-and-terminal-fidelity` のTemporary Path Contractは
  撤去先を後続specと定めており、本specで意味解析へ吸収すると撤去条件が曖昧になる。
- **Trade-offs**: 型文字列比較が型構文比較に変わるだけで、暫定性は残る。これは意図した通り。
- **Follow-up**: `core-type-checking-and-inference` が撤去するとき、同じoracleでR2 testsを通す。

### Decision: semantic metadataのkeyは型注釈ではなく宣言のIdentifier Span

- **Context**: 解決済み型をCodegenへ渡す必要があるが、戻り値型が省略された関数には型注釈のSpanが無い。
- **Alternatives Considered**:
  1. 型注釈のSpanをkeyにする
  2. 宣言のIdentifier Spanをkeyにする
- **Selected Approach**: 2。`let`・parameter・struct field・関数は、いずれも名前のIdentifierを持つ。
- **Rationale**: 1は省略された戻り値型でkeyを作れない。2は4位置すべてで一意なkeyが必ず存在し、
  既存の `emission_for(span)` と同じ形になる。
- **Trade-offs**: 型注釈そのものの位置は診断用に `TypeSyntax` 側が別途保持する必要がある。
- **Follow-up**: なし。

## Synthesis Outcomes

### Generalization

- R1.1とR5.1・R5.2は同じ問題である。4位置が共有する再帰型構文入口を1つ作れば、配列parameterと
  配列戻り値は「構文としては受理し、意味解析が未対応診断で拒否する」に自然に落ちる。
- R2・R3・R4はいずれもscope構造上のsymbol解決である。global収集passとbody走査passの2段に畳める。
- R1.2・R1.3・R1.4・R1.13・R3.12は「解決済み型と名前からCの宣言をどう作るか」に畳める。
  宣言子生成1関数と出力順metadata 1本で足りる。
- R6.6のカスケード抑止は、解決失敗を `ResolvedType::Unknown` として伝播させる1つの仕組みで足りる。

### Build vs Adopt

- 外部crateは追加しない（steering `tech.md`）。すべて自前実装になる。
- 内部資産は最大限adoptする: `Diagnostic` / `Span` / `CompileFailure` / 5行render、
  検証済みviewのsealed gate、`span.start` の安定ソート、19 snapshotとgcc・clang E2E。
- アルゴリズムは教科書的なものをadoptする: 依存グラフの循環検出はDFS、出力順は
  Kahn法にsource orderのtie-breakを入れた安定topological sort。

### Simplification

- `c_declarator` を独立moduleにしない。消費者が `codegen.rs` 1つしか無いため、private helperに
  集約する。責任が成熟した段階で分離の余地は残る。
- 型推論を持ち込まない。型注釈の無い `let` は現行Codegenのフォールバック（構造体リテラルなら
  その構造体名、それ以外は `i32`）をsemantic側へそのまま移す。一般の推論は後続specの責務。
- `SemanticModel` に式単位の型表を作らない。Codegenが要るのは宣言位置の解決済み型と
  struct出力順だけである。member receiverの追跡は宣言から分かる範囲に限る。

## Risks & Mitigations

- 型注釈の表現をASTごと差し替えるため、parser・numeric_context・Codegenが同時に動く
  — 19 snapshotとgcc・clang E2Eを各段階のoracleにし、正常系の文字単位一致を先に固定する。
- 診断の件数・順序契約が両validatorのmergeで崩れる
  — numericを先に連結してから `span.start` で安定ソートし、既存の同位置順を保つ。
- カスケード抑止が独立診断まで消す
  — R6.5（未知fieldと欠落の同時報告）を抑止機構のRED caseとして先に書く。
- 配列長0とUnit要素の拒否が、既存の受理入力を巻き込む
  — corpusに該当入力が無いことを確認済み。E2Eで受理側の回帰を検出する。
