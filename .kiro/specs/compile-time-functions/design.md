# コンパイル時関数評価の技術設計

## Overview

整数と真偽値の計算を、トップレベルの名前付き定数と固定長配列の長さで共有する。明示的な `const fn` は、必須の定数文脈ではコンパイラが評価し、それ以外では通常の関数として実行する。

この文書は独立レビュー前のドラフトである。対象要件は `.kiro/specs/compile-time-functions/requirements.md` の4節17項目で、LF・UTF-8のSHA-256は `8730aa4341c7b69c7439868837af7332dc7d8e4c4c56a277e41572c40005772a`。調査対象コードは `f44f5957ec1698e727d45e67425d2e9853f0d0ca`。要件の仮承認と設計の承認は別に扱う。

### Goals

- 同じ型付き評価器で、定数初期値、配列長の直接式、定数から呼ぶ関数を扱う。
- 元のAST・ModuleId・Span・関数の本体所有者を保持する。
- 既存の型推論、静的診断、配列サイズ検査、実行時整数検査を再利用する。

### Non-Goals

浮動小数、aggregate、文字列、参照、ジェネリックconst fn、再帰、ループ、間接呼び出しの定数評価は対象外とする。通常式の定数畳み込みや既存関数の受理範囲を広げない。Cのコンパイラ、外部ライブラリ、ホストのABIで定数を計算しない。

## Boundary Commitments

### This Spec Owns

- `const` 宣言と関数修飾、配列長の新しい式の解析・検査・評価。
- 定数の宣言型、依存関係、値、使用箇所、評価上限とその診断。
- 通常式への定数値の供給と、既存コンパイル経路への接続。

### Out of Boundary

既存のC ABI、import探索、ジェネリック型の成長制約、通常式の実行順、move・借用規則の再設計は行わない。配列長の結果を受け取った後の型の同一性、aggregateのサイズ、配列コピー、境界検査は既存処理が所有する。

### Allowed Dependencies

`ast`、`types`、`numeric`、`diagnostic` と既存の意味解析・型検査を使う。新しい外部依存は加えない。`types` から `ast` への依存を作らない。生成器は検証済みの型・値表だけを読み、名前解決や評価を行わない。

### Revalidation Triggers

整数の型推論・失敗条件、値名のシャドウ、importとpub、TypeSyntaxの走査、generic本体の所有者、C整数定数の出力を変えた場合は、本設計の対応試験も再検証する。CTFEの型や構文の範囲拡張は要件へ戻す。

## Architecture

### Existing Architecture Analysis

`compile_with_profile` と `compile_program` は `src/validated.rs::analyze_program` に合流する。通常の意味解析では、宣言収集、型解決、本体解析の順に進む。配列長は型解決の前に必要であり、本体解析の最後で評価する方式は使えない。

`modules::load_for_compilation` は宣言とimportへModuleIdを付けてマージする。各ファイルのLexerにはSourceMapのbaseを渡すため、Spanは結合プログラム内で一意になる。`ValidatedProgram` は元のProgramと関数を借用し、genericの具体化別の意味情報は別表で管理する。この所有関係を維持する。

### Architecture Pattern & Boundary Map

```mermaid
flowchart TD
    Parse[構文解析] --> Program[元のProgram]
    Load[モジュール読込] --> Program
    Program --> Prepare[定数の準備]
    Prepare --> Facts[不変の定数情報]
    Facts --> Plain[通常の意味解析]
    Facts --> Generic[ジェネリック意味解析]
    Program --> Plain
    Program --> Generic
    Plain --> Validated[検証済みProgram]
    Generic --> Validated
    Validated --> Codegen[C生成]
```

`semantic::const_eval::prepare` が共有処理を所有する。内部を宣言索引、型検査、型付きIRの評価、使用箇所の収集に分ける。既存の型検査を呼び出すための小さなfacadeを `semantic.rs` に置く。型推論を別実装しない。

`analyze_program` はgeneric経路の選択前に準備を一度行い、得た `Arc<ConstFacts>` を両経路へ渡す。既存の意味解析単体テスト用関数も同じ準備処理を使う。具体化ごとに初期値を再評価しない。Programの追加情報を `const_syntax: Option<ConstSyntax>` にまとめ、parserは新構文がある場合だけSomeを作る。LoaderはSome同士を結合し、すべてNoneならNoneを維持する。prepareはNoneをO(1)で判定して空の情報を返し、旧プログラムの関数・型・本体を追加走査しない。従来の走査・名前・C出力順を維持する。

### Technology Stack

| 層 | 選択 | 用途 |
|---|---|---|
| コンパイラ | 既存Rust 2024 | 所有権、型検査、評価器 |
| 整数値 | i128とchecked演算 | u64最大値と負号を損失なく表し、型幅を検査 |
| 生成物 | 既存の標準Cとstdint定数 | 実行時const fnと型付き定数値 |
| 検証 | 既存Cargo・PowerShell・GCC・Clang | API、CLI、生成Cの実行・互換性 |

## File Structure Plan

### Directory Structure

| 新設ファイル | 責務 |
|---|---|
| `src/semantic/const_eval.rs` | prepare、ConstFacts、既存解析への接続契約 |
| `src/semantic/const_eval/index.rs` | 宣言索引、scalar署名、依存グラフ、循環検出 |
| `src/semantic/const_eval/check.rs` | 許可構文検査、既存型検査との接続、flat IR作成 |
| `src/semantic/const_eval/eval.rs` | 明示的スタックによる評価と予算 |
| `src/semantic/const_eval/uses.rs` | 配列長の型位置とlexicalなシャドウの収集 |
| `tests/compile_time_functions.rs` | 単一ソースAPIの値・診断・型の契約 |
| `tests/compile_time_function_modules.rs` | モジュールAPI、公開範囲、genericとの統合 |
| `tests/compile_time_functions/run_matrix.ps1` | CLIと生成Cの環境別検証・完全ログ |
| `tests/compile_time_functions/cases/` | 固定oracleを持つ成功・失敗・上限入力 |

### Modified Files

| ファイル | 変更範囲 |
|---|---|
| `src/ast.rs` | ConstDef、Programのoptional ConstSyntaxと定数・配列長式・const関数位置の表 |
| `src/types.rs` | 配列長のliteral/式区別、型付きscalar値 |
| `src/parser.rs` | contextual const、修飾・回復・新しい配列長式 |
| `src/modules.rs` | 新しい宣言と配列長式表のマージ |
| `src/checked_operations.rs` | Program構築時のoptional ConstSyntaxの引継ぎ |
| `src/semantic.rs` | 準備結果の受渡し、型検査facade、名前索引・型解決への接続 |
| `src/semantic/typing.rs` | local優先の定数参照、使用値の記録、代入・借用拒否 |
| `src/semantic/closure_typing.rs` | 定数値をlocal captureと取り違えない参照経路の整合 |
| `src/semantic/generic_types.rs` | TypeDeclarationsに定数情報を保持しbindから配列長を取得 |
| `src/semantic/generic_types/globals.rs` | generic側の名前衝突とResolvedGlobalsへの情報受渡し |
| `src/semantic/generic_types/instances.rs` | Builderの情報受渡しと元Spanの保持 |
| `src/semantic/generic_types/functions.rs` | 宣言本体検査へ同じ準備結果を供給 |
| `src/semantic/generic_types/functions/worklist.rs` | 具体化本体へ同じ情報を供給し、使用値表を本体別に保持 |
| `src/validated.rs` | 共通準備、診断合流、検証済み定数値の読出し |
| `src/codegen.rs` | 記録された定数使用値の出力 |
| `tests/run_compact.ps1` | 新しいCLI検証群を既存の直列実行へ追加 |
| `docs/LANGUAGE_SPEC.md` | 宣言、式の範囲、型・上限・診断・互換性の説明 |
| `.kiro/steering/tech.md` | 実装検証後に、CTFEの正式な意味論と検証先を同期 |

Programを直接構築する既存テストは新fieldをNoneにする。期待値の変更は新しい構文に関係する場合に限定する。`src/token.rs`、`src/creserved.rs`、`src/source_map.rs`、到達可能性解析の規則は変更しない。

## System Flows

```mermaid
flowchart TD
    Index[全宣言と署名を収集] --> Check[全根と全const fnを静的検査]
    Check --> Cycles[全依存辺の循環を検査]
    Cycles --> Eval[全定数初期値と配列長を評価]
    Eval --> Merge[通常意味解析の診断と合流]
    Merge --> Gate{診断がゼロ}
    Gate -->|はい| Emit[C生成]
    Gate -->|いいえ| Report[元ソースで報告]
```

静的検査は未選択枝も対象にする。評価は左から右へ必要な枝だけ進む。型が確定しない根は評価せず、独立した根と通常本体の誤りは検査を続ける。失敗した配列長はUnknownを返し、ゼロ等の仮値で後段へ流さない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1 | 明示型の定数 | Parser、ConstPreparation | prepare、constant | 型検査後の必須評価 |
| 1.2 | 前方参照とlocal優先 | ConstIndex、ValueResolution | lookup、constant_use | 全宣言収集後の解決 |
| 1.3 | import・pub・重複 | ConstIndex、ModuleLoader | lookup_qualified | 定義元moduleで解決 |
| 1.4 | 値として使用し場所を拒否 | ValueResolution | resolve_value | 通常本体の型検査 |
| 2.1 | scalarのconst fn | Parser、ConstChecker | check_root | 全定義の静的検査 |
| 2.2 | 許可式と入力 | ConstChecker | check_root | 通常の型推論とIR化 |
| 2.3 | 静的検査と短絡 | ConstChecker、ConstEvaluator | evaluate | 全枝検査・到達枝実行 |
| 2.4 | 通常呼び出し | RuntimeIntegration | 既存CallTarget | 通常解析・C関数生成 |
| 2.5 | 未使用の違反 | ConstChecker | diagnostics | 定義位置で一度報告 |
| 3.1 | 全型位置の長さ式 | TypeSiteCollector、TypeResolution | array_length | 具体化前に評価 |
| 3.2 | 要素数と総サイズ | ConstEvaluator、TypeResolution | array_length | 長さ判定後の既存サイズ検査 |
| 3.3 | 数値での型同一性 | TypeResolution | ResolvedType::Array | 既存配列処理 |
| 3.4 | 旧literal互換 | Parser、TypeResolution | ArrayLengthSyntax | 旧literalを独立経路で維持 |
| 4.1 | 算術失敗とC非出力 | ConstEvaluator、ValidatedProgram | diagnostics | 未使用初期値も評価 |
| 4.2 | 循環と計算量上限 | ConstIndex、ConstEvaluator | Budget | 非再帰走査・予算診断 |
| 4.3 | profile共通値 | ConstPreparation、ConstantEmission | prepare、emit | profile選択前の評価 |
| 4.4 | 既存互換と通常API | RuntimeIntegration | analyze_program | CLI・両APIの共通処理 |

## Components and Interfaces

| Component | Domain | Intent | Req Coverage | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| Parser | 構文 | 新宣言と長さ式を元位置で保存 | 1.1, 2.1, 3.4 | ast/types P0 | State |
| ModuleLoader | 読込 | 新情報をmoduleごとに統合 | 1.3 | SourceMap P0 | State |
| ConstPreparation | 意味解析 | 不変の型・値・長さ情報を作る | 1.1, 4.1, 4.3 | 以下の4内部部品 P0 | Service, State |
| ConstIndex | 意味解析 | 値名、scalar署名、依存辺を管理 | 1.2, 1.3, 4.2 | 既存名前規則 P0 | State |
| ConstChecker | 意味解析 | 型と許可構文を検査してIR化 | 2.1, 2.2, 2.3, 2.5 | typing P0 | Service |
| ConstEvaluator | 意味解析 | 型付きIRの到達箇所を評価 | 2.3, 4.1, 4.2 | numeric/types P0 | Service |
| TypeSiteCollector | 意味解析 | 型位置とruntime名のshadowを収集 | 1.2, 3.1 | 元AST P0 | State |
| ValueResolution | 型検査 | local優先で定数参照を解決 | 1.2, 1.4 | ConstFacts、scopes P0 | Service |
| TypeResolution | 型解決 | 両解析経路で長さ結果を利用 | 3.1, 3.2, 3.3 | ConstFacts P0 | Service |
| RuntimeIntegration | 検証 | 共通接続と既存本体の維持 | 2.4, 4.4 | validated P0 | Service |
| ConstantEmission | C生成 | scalar値を正しい型で出力 | 1.4, 4.3 | 既存C出力 P0 | Service |

### ParserとModuleLoader

`const` は予約tokenへ変更せず、トップレベルの宣言開始とpub/属性の後で字面を照合する。`fn` が続けば通常のFunctionDefを解析し、その名前の元範囲をkeyとしてConstSyntax.const_functionsへconstのSpanを記録する。それ以外は `ConstDef { token, name, module, public, declared_type, initializer }` とする。既存の関数属性はconst fnにも同じ規則を適用し、定数へ不適用の属性はその位置で診断する。`consume_pub` と宣言回復境界も同時に拡張する。通常の識別子位置にある `const` の既存診断を変えない。

`ArrayLengthSyntax` を `Literal { magnitude, span } | Expression { span }` にする。ConstSyntaxは `constants: Vec<ConstDef>`、`array_length_expressions: BTreeMap<(usize, usize), Expression>`、`const_functions: BTreeMap<(usize, usize), Span>` を所有する。SpanはOrdを持たないため、順序付き表のkeyはすべて `(span.start, span.end)` に統一し、APIはSpanを受けて変換する。typesからastを参照せず、長さ構文のEq/CopyとTypeSyntaxのEqを維持する。定数・新しい長さ式・const fnのいずれかを記録したときだけConstSyntaxを作る。

`;` の次を読み、現在が整数tokenかつ次が `]` の場合だけ、従来の大きさ上限検査とliteral保存を行う。それ以外は既存の式parserで `]` まで解析し、括弧を含む元の範囲を表のkeyにする。`[u8; 300u8]` は前者、`[u8; (300u8)]` と `[u8; 300u8 + 0u8]` は後者である。新しい式には通常の接尾辞規則を適用する。

Loaderは各ConstDefへModuleIdを付け、配列長式表をそのまま結合する。keyのSpanはbase付与済みなので再採番しない。関数・型・式のソースや名前を書き換えない。

### ConstPreparation

```rust
fn prepare(program: &Program) -> ConstPreparation;
struct ConstPreparation {
    facts: Arc<ConstFacts>,
    diagnostics: Vec<SemanticDiagnostic>,
}
impl ConstFacts {
    fn constant(&self, id: ConstId) -> &ConstantFact;
    fn array_length(&self, span: Span) -> LengthResult;
}
```

事前条件は字句・構文・読込診断がないこと。正常時は、全定数と全新規長さ式の型と値が確定する。失敗時にも宣言型と失敗位置を保持し、後続解析が独立した型誤りを検査できるようにする。失敗値は外部へ値として提供しない。最終的なValidatedProgramは全診断ゼロの場合だけ作る。

### ConstIndexと値解決

定数は宣言順のConstId、関数は元のFunctionIdで管理する。署名と宣言型は整数8型かboolを、型構文の名前から値を評価せず確定する。型引数、参照、推論型、戻り型省略をこの段階で拒否する。全署名を先に集めるので前方参照を扱え、配列長に依存する関数署名との循環も生じない。

名前は `(ModuleId, name)` をkeyにする。新しい定数と既存宣言・importの衝突はソース順で判定し、後の宣言位置へ報告する。拒否した宣言の集合を既存の非generic/generic索引にも渡し、重複を再報告しない。既存の宣言だけの組には従来の衝突規則をそのまま適用する。const fnは通常の関数名空間に残す。

通常式のIdentifierは、ScopeStackに同名の束縛があればInitializing/Invalidも含めてそちらを優先する。localがない場合にだけ同一moduleの定数を調べる。QualifiedNameは既存のimport解決後、対象定数のpubを検査する。定数参照はScopeStackへlocalとして登録せず、capture・move・借用のstorage表へ加えない。使用箇所のSpanへ `ConstantUse { id, value }` を記録する。代入先・借用先で同じ解決結果が定数なら、その使用箇所を拒否する。

const fnの参照は定義元のmoduleで解決する。公開const fnが同じmoduleの非公開helperや定数を使うことは許す。呼出元の公開範囲だけを適用してhelperを見失う処理にしない。外部からhelperを直接呼ぶ場合は通常どおり拒否する。

### ConstChecker

許可構文検査は全const fnと全根で実行する。関数は非genericの名前付きscalar引数と明示scalar戻り型を持ち、本体は単一のreturnであることを検査する。式は要件2.2の範囲だけを許す。`as`、bitwise/shift、aggregate、関数値、間接呼出し等は、通常式で合法でもCTFEでは違反箇所を診断する。

その後、既存 `typing::type_expression` と `TypeResult::finalize` を呼ぶfacadeで型を確定する。facadeはscalar署名と定数の宣言型だけを持つ最小のResolvedGlobals、通常のScopeStack、一時の意味解析出力を作る。署名Vecは元Programの全関数・externに対応する実スロット数を確保し、const fnの元FunctionIdの位置へその署名を置き、他のslotはUnknown署名として名前索引へ公開しない。値は不要である。const fnでは引数型、定数初期値では宣言型を期待型として使う。新しい配列長式はAnyValueで検査し、保留整数だけの場合は既存どおりi32へ既定化する。例として `2147483647 + 1` はi32の評価時超過、`2147483647i64 + 1` はi64値となり、その後に配列サイズ制限を検査する。

現在のTypingContextはBodyIdを必須とするため、単に空のBodyTableで呼び出してはならない。検査先を `TypingOwner::Body(BodyId) | Constant(ConstRoot)` とし、式型と直接callの記録をcontextのmethodへ集約する。Body側は従来のBodyTableへ、Constant側は一時の式型・call表へ記録する。ConstRootは定数・const fn・長さSpanを区別する。仮のFunctionIdやBodyIdを作らず、許可構文以外の本体機能はfacadeを呼ぶ前に拒否する。

既存の `eval_integer_const` を広げない。静的にゼロの除数を検出する既存処理を、全枝の型検査でも維持する。`if true { 6 } else { 1 / 0 }` は静的エラー。`const fn safe(ok: bool, n: i32) -> i32 { return if ok { 6 } else { 1 / n }; }` は型検査を通り、`safe(true, 0)` だけなら除算を実行しない。初期値検査と通常本体検査で同じconst fnの静的診断を得た場合は、元Span・同じ規則keyで一度にする。

型検査済みの式をflatなTypedConstBodyへ変換する。各nodeは元Span、確定scalar型、演算、子のNodeIdを持つ。callはFunctionId、定数参照はConstId、引数・let-inは局所slotへ解決済みにする。IR生成の型は既存のリテラル・演算・呼出し表と、型検査で確定したlet-in束縛型を使う。IR作成のために型推論をやり直さない。

既存型検査が負号付き整数リテラルとして扱った式は、符号を含む一つのliteral nodeへ変換する。i64最小値の子の大きさ2^63を正のi64として先に構築・評価しない。通常の式に対する単項負号は演算nodeに残し、その結果の超過を検査する。

### ConstEvaluator

```rust
fn evaluate(root: ConstRoot, program: &TypedConstProgram,
            values: &mut ConstantValues, budget: &mut Budget)
    -> Result<TypedScalar, EvalFailure>;
```

名前、型、許可構文、循環検査を通過した根だけを受け取る。二項演算の左右とcall引数は左から右に評価し、`&&`、`||`、ifは必要な子だけを評価する。let-inの初期値を一度評価してslotへ束縛し、既存の初期化・shadow規則を保持する。通常本体のcallをこのAPIへ渡さない。定数引数の通常callも実行時callのままとする。

整数をi128で表し、各nodeの確定型の範囲を毎演算検査する。加減乗算にはchecked演算を使う。u64同士の乗算がi128を超えた場合も型範囲超過として扱う。符号付き除算はゼロ方向への切捨て、剰余は被除数と同符号とし、ゼロ除数と各符号付き型のMIN / -1、MIN % -1を演算前に拒否する。単項負号は既存規則に従い、符号なし型では型検査で拒否する。boolは論理演算と既存の比較規則に限定する。

定数・const fnをnodeとし、全枝から得た参照・callを辺として、評価前に混合依存グラフを検査する。関数だけの再帰、定数だけの循環、`const N = f(); const fn f() { return N; }` の混合循環を同じ処理で検出する。未使用・未選択の再帰辺も拒否する。循環の各宣言へ同じ経路を示す診断を付ける。

グラフ走査と評価はVecの明示的スタックを使い、依存先をRustの関数再帰でたどらない。初版の内部上限は、根ごとの評価1,000,000ステップ、評価frame 4,096、コンパイル全体のCTFEステップ10,000,000、CTFEの型検査対象node 1,000,000とする。call frame、演算、束縛、定数読出しを各1ステップ以上として数え、分岐の未実行部分は消費しない。定数値だけを一度計算してcacheし、関数呼出し結果の無制限cacheは作らない。

根と依存辺は元ソース範囲の昇順で処理し、上限やcacheの結果をHashMapの列挙順に依存させない。profile間でも同じ順序と予算を使う。

新しい定数文脈では再帰して解析する深さを32、構築する式木の高さを128に制限する。Windowsの標準スタックで、型検査へ渡す前に入れ子の上限を診断できるようにする。入れ子だけでなく左結合の長い式も構築時の高さに含める。旧構文のparserにはこの追加制限を適用しない。上限の定数は一箇所で管理し、境界試験では小さなBudgetを注入できるようにする。構文の深さや式木の高さが上限を超えた場合は、その位置で構文診断を返す。値の評価中に計算量の上限へ達した場合は、現在の式と評価を要求した根の宣言位置を示し、部分値を採用しない。

### TypeSiteCollectorとTypeResolution

全TypeSyntaxの配列次元を収集する。struct field、enum payload、関数・externの引数と戻り、local注釈、関数型・tuple・reference・sliceの内側、cast/constructor/型引数、関数literalの署名、generic宣言本体の型使用を含む。既存のbody walkerだけでは型構文の全箇所を網羅しないため、専用collectorがこの責務を持つ。

型位置に到達した時点のruntime束縛名をshadowの禁止集合として記録する。仮引数、先行local、pattern束縛、let-in、foreach、literalの外側のlocalを含め、ブロックの開閉と既存の宣言時点を維持する。通常のlet注釈では新しい束縛自身もInitializingなので集合へ含める。配列長が禁止集合の名前を参照したら、同名のglobal定数があってもruntime依存として拒否する。長さ式内部のlet-inは独自の局所slotで解決できる。型引数Tを値として使うことも拒否する。

新しい長さの結果はSpanごとに一度求め、非genericの `resolve_type` とgenericの `TypeDeclarations::bind` が同じ `array_length` を使う。generic structの `[T; N]` も具体化前にNを求め、Nをu64の要素数としてSymbolicTypeへ保存する。`[T; f(T)]` のような型依存計算は扱わない。

結果が整数でない場合、0、負、i64::MAX超なら長さ全体のSpanへ診断する。演算そのものが失敗した場合は演算の元Spanへ診断する。literal経路のゼロ・大きさの診断は従来の位置と文面を保持する。長さを数値へ変換した後は既存ResolvedType::Arrayへ渡し、具体的要素型に対する既存object-size検査を適用する。

### RuntimeIntegrationとConstantEmission

元のProgram、関数列、FunctionId、BodyOwnerを変更せず、ConstFactsをRawGlobalIndex、ResolvedGlobals、generic TypeDeclarations/Builderへ共有する。genericのSourceTypeUsesは従来どおり元Spanと具体化FunctionIdで型情報を選ぶ。ConstantUseもSemanticModelの本体別の表へ記録し、同じSpanを別具体化で解析した結果を上書きしない。トップレベルの初期値を架空の関数やBodyIdへ挿入しない。型検査facadeの一時出力は生成対象の本体表と合流させない。

実行時に必要なconst fnのbodyは普通の関数として解析・生成する。実行時callは既存のCallTargetへ残すので、到達可能性とhelper選択も通常どおり働く。CTFE専用callとその一時算術計画はruntimeの到達可能性やhelper要求に加えない。

生成器は各式のConstantUseを参照してscalar値を出力する。定数用のCオブジェクト、初期化関数、VLAを作らない。既存のIntegerEmission判定を共用し、i64最小値は `INT64_MIN`、広いu64は `UINT64_C(18446744073709551615)` とする。他の負数は負号を含む適切な式形とし、宣言型のC castで囲んでCの整数昇格による型の取り違えを避ける。boolにも既存のbool表記とC型を使う。Codegenは型の正当性を再判定しない。

## Data Models

### Domain Model

ConstIdは定数の宣言、FunctionIdは元の関数、Spanはソース上の使用箇所を表す。定数の宣言型は値評価前に確定する。TypedScalarは `Integer { ty: ConstIntegerType, value: i128 } | Bool(bool)` とし、Integerの値域はconstructorで検査する。ResolvedTypeのUnknownやaggregateを値へ格納しない。

### Logical Data Model

| データ | key | 内容と不変条件 |
|---|---|---|
| ConstIndex | ModuleIdと名前 | 受理・拒否、pub、宣言位置、宣言型または関数署名 |
| ConstantFact | ConstId | 宣言型、Uncomputed/Ready/Invalidの状態、Ready時の値 |
| ArrayLengthResult | 元Span | Readyのu64、または診断済みInvalid |
| TypedConstBody | ConstIdまたはFunctionIdまたは長さSpan | flat node列、root、局所slot数、元位置 |
| ConstantUse | 本体モデルと式Span | 定数IDと確定値。local/capture使用には登録しない |
| Budget | compileとroot | 単調減少する残ステップ、現在のframe数 |

ConstFactsはprepareの完了後に不変とする。依存する定数がInvalidなら利用者は元の原因へ関連付け、未定義・算術失敗を重ねない。永続化やキャッシュファイルは追加しない。

## Error Handling

構文・読込エラーでは既存どおり意味解析へ進まない。意味解析の新しい診断はSemanticDiagnosticを使い、既存のソース順への整列と同じ規則keyによる重複抑制に合流する。generic再検査で定義位置のエラーを具体化call位置へ誤変換しない。

| 種別 | 主な位置 | 後続処理 |
|---|---|---|
| 未対応型・構文・call | 実際の違反部分 | その根をInvalidにし、別の根を検査 |
| 名前・公開範囲・shadow | 名前の使用位置 | 参照をInvalidにし、派生診断を抑制 |
| 静的ゼロ除数 | 既存どおり除数Span | 未選択枝でも診断 |
| 評価時のゼロ・値域超過 | 到達した演算Span | その根の評価を中止 |
| 配列長の型・値 | 長さ式の元Span | 長さをUnknownとして扱う |
| 循環 | 関与する宣言名 | 経路を示し、循環成分を評価しない |
| 上限到達 | 評価中の式と根の宣言 | 診断終了し、部分Cを返さない |

profileはCTFEの入力に含めない。hostedのmain等の既存profile固有検査は別に実施するので、両profileの全診断が常に同じという契約にはしない。

## Testing Strategy

### Unit Tests

- Parser: const/pub/属性/回復を試験する。旧 `300u8`、16進・接尾辞・ゼロ・i64上限の受理と診断を固定し、括弧・複合式との区別を検証する。既存識別子 `const` の診断も比較する。1.1, 2.1, 3.4, 4.4。
- Checker: 整数8型、bool、無接尾辞の保留推論、let-inのscope、全許可演算を通常式の既知の契約と比較する。未選択枝の未定義・型違い・ `1 / 0` と、未到達の `1 / n` を分離する。2.1, 2.2, 2.3, 2.5。
- Evaluator: 各型の最小・最大、u64最大の乗算超過、負の商/剰余、各型MIN/-1、左からの最初の失敗、短絡を独立した数値oracleで検証する。1.1, 2.3, 4.1。
- Index/Budget: 前方参照、混合循環、未使用再帰、diamond、深い定数連鎖・関数連鎖、二重callによる有限の大量計算を生成する。上限前後を小さな注入Budgetで検査し、実上限を超える入力は子プロセスで診断終了とtimeout非発生を確認する。4.2。

### Integration Tests

- 単一ソースAPIで定数を比較・値引数・returnへ使い、local/仮引数/let-inのshadow、代入と借用拒否を検証する。closure中の参照がcaptureを増やさないことも確認する。1.2, 1.4。
- InMemoryModuleSourceで、同名の別module、前方参照、pub/private、公開helper経由、重複、diamondを試す。元ファイル名・行・列・Unicode文字のSpanを検証する。1.3, 4.1, 4.4。
- 全型位置・入れ子とgeneric struct/enum/関数の未使用本体を列挙し、scalar定数長の型同一性、複数具体化での所有者、runtime名shadowの拒否を試す。3.1, 3.2, 3.3。
- 未使用constの算術失敗、未使用const fnの禁止文法、複数の独立した誤りを両APIで検査する。無効な長さが後段panicや追加のゼロ長診断にならないことを確認する。2.5, 4.1。

### CLI and Generated C

バッファ寸法・名前付きしきい値・ifの設定選択をCLIでコンパイルし、GCC/Clang、C99/C11/C17/C23、O0/O2、hosted/freestandingで検証する。hostedは実行、freestandingはobject生成と小さな起動harnessで値を照合する。Cのoracleは生成Cから作らず、入力の業務例・数値境界から固定する。

通常callのオペランドに外部関数の観測値を使い、const fnの計算がruntimeで行われ、失敗時は既存trapへ至ることを確認する。必須文脈外の定数引数callにも同じ試験を行う。CTFE初期化のcall・VLA・外部リンク要求が生成されないこと、i64最小/u64最大と宣言型のcastを検証する。2.4, 4.3。

### Regression and Acceptance

開始版と同一の既存入力を比較し、診断・生成Cがbyte一致することを確認する。既存snapshotとmodule-reachability baselineは更新せず比較する。新規構文の成功だけで合格にしない。

実装時は対象Cargoテスト、新しいCLI検証群、`pwsh -NoProfile -File tests/run_compact.ps1` を直列実行し、完全command・終了コード・入力/生成C hash・C compiler versionを `target/test-logs/<run-id>/` へ残す。変更した対応言語ファイルへ同一設定の `cccc --no-cache --table <file...>` を実行し、対象数とparse errorも記録する。

受入れは17項目の対応試験、両API/CLI、両profile、generic併用、既存互換、総サイズ、上限終了、ドキュメント同期までを含む。テスト成功とKiroの設計/Tasks/実装承認、FEATURE_GOは分ける。この文書作成時点では新機能の実装・試験・独立設計レビューは未実施である。

## Supporting References

実ソースの位置、既存CLIの観測、選ばなかった案は正式配置後の同一spec内 `research.md` に記録する。公開する説明と例は `requirements.md` と `brief.md` に整合させる。元の型検査・本体所有権に関わる変更がこの設計で収まらない場合は、実装で迂回せず設計レビューへ戻す。
