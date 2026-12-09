# Design Document

## Overview

rootのsourceから`import`をたどって全moduleを読み込み、1つの`Program`へまとめて既存の意味解析と生成へ渡す。各ファイルには1つの通し番号のoffset空間の中で重ならない範囲を割り当てるので、`Span`の形と、`Span`をkeyにした既存の意味モデル・評価計画・名前の表を変えずに済む。module固有の判断は、(1) 読み込みとoffsetの割当て、(2) parserでの`import`・`pub`・修飾付きの名前の構文、(3) moduleごとの名前空間と公開範囲、(4) C名の割当てのmoduleごとの同一性、の4か所に閉じる。

### Goals

- `import`による複数ファイルのprogramと、moduleごとの名前空間・`pub`。
- 単一ファイルの入力の受理・診断・C出力を変えない。
- 診断がファイルのpathと行・列を示す。

### Non-Goals

到達可能性、分割compile、検索path・package、`use`・別名・再公開、`pub extern`。

## Boundary Commitments

### This Spec Owns

- `SourceMap`（ファイルとoffsetの範囲の対応）と`ModuleLoader`（探索・読み込み・循環・重複）。
- 構文: `import`宣言、`pub`、修飾付きの名前（式・型・structリテラル）。
- moduleごとの名前空間・公開範囲・型の可視性・固定名の一意性の検査。
- C名の割当てのmoduleごとの同一性。
- CLI・compile APIの複数ファイル対応、複数ファイルの診断の表示、moduleの検証の入口と文書。

### Out of Boundary

型検査・評価順序・停止規則・生成Cの式と文の形、extern・export・repr(C)・freestandingの各契約（moduleの中でも同じ規則を適用するだけ）、到達可能性。

### Allowed Dependencies

Lexer・Parser・AST、`collect_globals`・`resolve_globals`・`typing`、`CNames`・`NameRegistry`・`creserved`、`ValidatedProgram`、既存の`render`、E2E runnerとCapturedCommandの記録規約。新crateは追加しない。

### Revalidation Triggers

`Span`の表現、診断の順序・表示、名前解決・shadowingの規則、C名の割当て、`MemberAccess`の意味、structリテラルの構文を変える変更は、本specの検証を再実行する。

## Architecture

### Existing Architecture Analysis

- `Span { start, end }`はファイルの識別を持たず、`TempKey.owner`・`evaluation_plans_at`・`CNames::temp_at`・`signature_at`など意味モデルの多くの表が`Span`をkeyにする。`Span::new`の構築は約200か所ある。
- `Program { functions, extern_functions, structs }`はflatで、`collect_globals`は関数とstructを1つの名前空間で集め、同名を重複として拒否する。
- `typing::type_call`は`Identifier`の呼び出し先だけを解決し、`MemberAccess`はfield参照として型付けする。`evaluation.rs`にも`MemberAccess`をfieldの場所として扱う箇所が7か所ある。
- `CNames::c_name(spelling, position)`は綴りをkeyにする。改名は予約名などに限られ、通常の名前は綴りのまま出力される。
- `import`は字句解析ですでにkeyword（`TokenType::Import`）で、parserは使っていない。
- E2EとsnapshotのrunnerはE2Eの`cases/*.cyt`を再帰せずに列挙する。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    CLI --> Loader[ModuleLoader]
    API[compile_program] --> Loader
    Loader -->|file, base offset| Lexer --> Parser
    Parser -->|ModuleAst| Loader
    Loader -->|merged Program + SourceMap| Semantic
    Semantic --> ValidatedProgram --> CNames --> CodeGenerator
    SourceMap --> Render[render]
```

### Technology Stack

| Layer | Choice | Role |
|---|---|---|
| Compiler | 既存Rust 2024と標準library | 読み込み・名前空間・C名 |
| Target | 標準C99–C23、1つのtranslation unit | 生成Cの形は従来どおり |
| Validation | Rust test（in-memoryのloader）、PowerShell runner | 診断・実行 |

## File Structure Plan

| Component | Modified / new files | Responsibility |
|---|---|---|
| SourceMap | 新規`src/source_map.rs`、`src/lexer.rs`（base offset付きの生成） | ファイルごとのoffset範囲、`Span`からファイルと局所位置への変換 |
| ModuleLoader | 新規`src/modules.rs`、`src/lib.rs` | 探索・読み込み順・循環・重複・名前の検査、`ModuleSource` trait（ファイルとin-memory）、`compile_program` |
| ModuleSyntax | `src/ast.rs`, `src/parser.rs` | `import`、`pub`、`Expression::QualifiedName`、`TypeSyntax::Named`の修飾、修飾付きのstructリテラル、回復 |
| ModuleNamespaces | `src/semantic.rs`, `src/semantic/typing.rs`, `src/semantic/evaluation.rs`, `src/semantic/scopes.rs` | `(ModuleId, 名前)`による解決、公開範囲、型の可視性、module名の隠蔽の禁止、固定名の一意性、同signatureのexternの統合 |
| ModuleCNames | `src/cnames.rs`, `src/codegen.rs`, `src/validated.rs` | `FunctionId`・`StructId`によるC名、固定名の先取りと衝突の改名、統合したexternのprototypeを1つにする |
| DiagnosticsAndCli | `src/diagnostic.rs`, `src/main.rs` | 複数ファイルの`render`、CLIでのloaderの使用 |
| ContractTests | 新規`tests/modules.rs` | 構文・読み込み・名前・診断・互換性 |
| ModuleMatrix | 新規`tests/modules/cases/<case>/`（`main.cyt`、module、`flat.cyt`、必要なら`.c`）、新規`tests/modules/run_matrix.ps1` | 16構成の実行と単一ファイルの同等programとの比較 |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`, `README.md`, `README.ja.md`、steering、本specの検証記録 | 利用手順・規則・対象外 |

## Components and Interfaces

| Component | Intent | Requirements |
|---|---|---|
| SourceMap | 通し番号のoffsetでファイルを区別する | 4.1, 4.2, 4.3, 4.4 |
| ModuleLoader | moduleの集合と順序を決める | 1.1, 1.3, 1.4, 1.5, 1.6, 1.7, 4.1, 4.5, 4.6 |
| ModuleSyntax | 修飾付きの名前を構文で確定する | 1.2, 1.8, 2.1, 2.2, 2.3, 2.6, 2.12 |
| ModuleNamespaces | 名前空間・公開範囲・固定名 | 2.4, 2.5, 2.7, 2.8, 2.9, 2.10, 2.11, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6 |
| ModuleCNames | module間の同名をC名で分ける | 3.1, 3.3, 4.8 |
| DiagnosticsAndCli | 複数ファイルの診断とCLI | 4.2, 4.3, 4.4, 4.5, 4.7 |
| ContractTests・ModuleMatrix | 検証 | 6.1, 6.2, 6.3, 6.4 |
| UsageAndEvidence | 文書 | 5.1, 5.2, 5.3 |

### SourceMap

```rust
pub struct SourceFile { pub display_path: String, pub source: String, pub base: usize }
pub struct SourceMap { files: Vec<SourceFile> } // 読み込み順
impl SourceMap {
    pub fn locate(&self, span: Span) -> (&SourceFile, Span); // 局所のspanへ戻す
}
```

各ファイルのbaseは、前のファイルのbase＋長さ＋1とし、ファイル間に空きを置いてspanが隣のファイルへまたがらないようにする。`locate`はファイルの範囲を`base`から`base+長さ`まで（EOF tokenの位置を含む）とする。`Lexer::with_base(source, base)`は全tokenのspanへbaseを加える（rootのbaseは0なので、単一ファイルのspanは従来と同じ）。診断の並べ替えは既存の`span.start`のままで、読み込み順・ファイル内の位置の順になる（4.1–4.4）。

### ModuleLoader

```rust
pub trait ModuleSource { fn read(&self, dir: &str, file_name: &str) -> Result<String, String>; fn exists_exact(&self, dir: &str, file_name: &str) -> bool; }
pub fn compile_program(root_path: &str, sources: &dyn ModuleSource, profile: TargetProfile) -> Result<String, ProgramFailure>;
pub struct ProgramFailure { pub sources: SourceMap, pub diagnostics: Vec<Diagnostic> }
```

- rootを読み、字句・構文解析し、`import`を書いた順に深さ優先でたどる。各ファイルは解決したpathで1回だけ読む（1.7）。循環はたどっている経路にpathがあれば、その`import`の名前に経路を示して診断する（1.6）。
- module名の検査（ASCII英字始まりの英数字・underscore、keyword・予約名でない）と、import名とdirectoryの項目名との完全一致（`exists_exact`。大文字・小文字を含めて比較する。ファイルsystemの比較の挙動に頼らない）を行う（1.4・1.5）。rootは与えられたpathをファイルsystemの比較で読み、完全一致を求めない（4.7）。大小文字の違いを許して読んだrootは、完全一致したimport名と大小文字（ASCII）を無視して照合し、同じファイルとして扱う（1.6・1.7）。
- 表示pathは、rootとして与えられた文字列のdirectory部分にmoduleのファイル名をつなぎ、区切りを`/`にする。rootは与えられたまま（4.2）。
- 読み込み・字句・構文の誤りが1件でもあれば、全ファイルのその段階の診断だけを返し、意味解析をしない（4.3）。
- 同じファイルで同じ名前を2回importした場合は、2つ目の名前に1.3の診断を出し、そのimportは読み込みに使わない。
- 誤りがなければ、各ファイルの宣言に`ModuleId`を付けて1つの`Program`へまとめ（rootが`ModuleId(0)`）、既存の`validate_program`へ渡す。
- 既存の`compile(CompileInput)`は、`import`を含まないsourceに対しては従来の経路のまま。`compile`はまず構文解析し、`Program.imports`が空でなければ、ファイルのないin-memoryの`ModuleSource`で同じ処理を行い、module未発見の診断を返す。この診断はrootのimport名にあるので、従来どおりrootだけを対象に表示できる（4.6・4.7）。CLIはファイルsystemの`ModuleSource`で`compile_program`を呼ぶ（4.5）。

### ModuleSyntax

- `Program`へ`imports: Vec<Import { name: Identifier, module: ModuleId }>`を、`FunctionDef`・`StructDef`へ`module: ModuleId`と`public: Option<Span>`を加える。
- `import`はトップレベルの先頭の宣言としてだけ受理し、他の宣言の後にあれば構文診断、`;`の欠落・余分なtokenは`import`宣言ごとに1件とし、同期点に`import`を加える（1.2）。
- `pub`は属性列の後、`fn`・`struct`の直前でだけ受理する（文脈依存の識別子として照合する）。属性より前、`extern`の前、重複は`pub`の位置に1件の診断（2.2・2.3）。
- parserはそのファイルのimport名を知っているので、`parse_prefix`でimport名の識別子の次が`.`なら、`.`と次の識別子まで読み、`Expression::QualifiedName { module: Identifier, name: Identifier }`を作る。2つ目の識別子の位置から既存の`is_struct_literal_start`（条件の中の空の`{}`の扱いを含む）でstructリテラルの開始を判定し、開始なら`StructLiteral`の`module`に修飾を入れる（2.6）。import名でない場合は従来どおり`MemberAccess`で、`if a.b {}`の意味は変えない。型の位置の`名前.名前`は`TypeSyntax::Named`の`module: Option<String>`に入れる（`types`から`ast`への依存を避けるため、綴りだけを持つ）。
- `pub`をrootで使った宣言は通常どおり受理し、公開の効果は持たない（2.12。rootは誰からもimportされないため）。
- `QualifiedName`は`MemberAccess`と別のnodeで、既存の網羅的な`match`に新しい腕が要る。各箇所の規則は次のとおり。
  - 呼び出し先（`typing.rs`の`type_call`・`resolve_callee`）: importしたmoduleの関数として解決する。組み込みの`wrapping_*`へは解決しない。
  - 値としての使用（`typing.rs`の式の型付け）・代入先（`typing.rs`の場所の判定）: 関数・structを値や代入先に使う診断を出す。
  - 呼び出し先の位置にある`QualifiedName`（`evaluation.rs`の呼び出し先の名前の扱い、`codegen.rs`と`codegen/sequencing.rs`の呼び出しの出力、`cnames.rs`の走査、`ast.rs`の`span()`）: 解決済みの関数への呼び出し先として、`Identifier`の呼び出し先と同じに扱う。
  - 値の位置の腕（`codegen.rs`の式の出力、`evaluation.rs`の値の評価）: 型検査が値としての使用を拒否するので到達しない（`unreachable!`）。
  - 実装taskはこれらの箇所をcompilerの網羅性の検査で列挙し、各腕にtestを付ける。

### ModuleNamespaces

- `RawGlobalIndex`の関数・structの名前の表を`(ModuleId, 名前)`で引く。同じmodule内の同名は従来どおり重複として拒否し、module間の同名は許す（3.1）。
- 修飾なしの名前は、その宣言のmoduleの名前空間で解決する（2.11）。`QualifiedName`は構文の段階でimport名に限られるので、解決ではimportしたmoduleに名前がなければ2.8の未定義、`pub`でなければ2.7の診断を出す。importしていない名前を使った式の`x.f`は従来どおり`MemberAccess`になり、既存の未定義の変数の診断が2.8を満たす。型の位置の`x.T`で`x`がimport名でなければ、新しい「未知のmodule」の診断を出す。importしたmoduleがさらにimportしたmoduleは引けない（再公開なし）。
- 型検査は、呼び出しごとに解決した`FunctionId`、structリテラルごとの`StructId`を意味モデルへ記録し、`ValidatedProgram`から引けるようにする（C名の割当てが使う）。
- `collect_globals`のstruct名の集合と拒否した名前の一覧（関数・仮引数がstruct名と同じ場合の拒否に使う）はmoduleごとにする。moduleをまたぐCでの衝突はModuleCNamesが扱う。
- `pub`関数のsignatureと`pub` structのfieldに、同じmoduleの`pub`でないstructがあれば、その型注釈に2.9の診断を出す。型名の解決は修飾が必要なので、importしていないmoduleのstructは書けないが、`ResolvedType::Struct(id)`の値は従来どおり受け渡せる（2.10）。
- 宣言・仮引数・localの名前が、そのファイルのimport名と同じなら3.2の診断を出す（既存のshadowingの方針の例外）。root以外のmoduleの`main`という名前の関数は、その名前に3.5の診断を出す（rootに`main`がないことは従来どおり許す）。
- 固定名: 全moduleの`extern "C"`を名前でまとめ、`resolve_globals`の後の解決済みの型（structは`StructId`）でsignatureを比べる。すべて同じなら1つの外部関数として扱い（各宣言は自分の`FunctionId`を保ち、prototypeの出力はC名の割当てで1つにする）、異なれば読み込み順で後の宣言に診断する。externとexport、exportどうし、repr(C)どうしの同名と31文字の衝突は後の宣言に診断する（3.3・3.4）。既存の`validate_fixed_name`の比較対象を全moduleへ広げる。
- moduleの中の宣言にも既存の予約名・改名・固定名の規則を適用する（3.6）。

### ModuleCNames

ファイルスコープのC名（関数・struct）を、綴りではなく宣言の同一性（`FunctionId`・`StructId`）で引く。codegenの宣言名・呼び出し先・structリテラル・`c_declarator`・`generate_struct`は、型検査が記録した`FunctionId`・`StructId`からC名を引く形に変える。fieldと局所の名前は従来どおり綴りで引く。

割当ての規則（決定的で、読み込み順に依存する）:

1. 単一ファイル（`import`なし）の入力は、従来の割当てをそのまま使い、C出力を変えない（4.7）。
2. 複数ファイルの入力では、まず全moduleの固定名（`extern "C"`・`#[export]`・`#[repr(C)]`）が自分の綴りを確保する。同signatureで統合したexternは1つのC名を共有し、prototypeを1つだけ出す（3.3）。
3. 次に通常の関数・structを読み込み順に割り当てる。綴りが、(a) 固定名、(b) 読み込み順で先の宣言、(c) 別のmoduleの仮引数・local・fieldで使われている綴り（別moduleのトップレベルの同名は(b)で扱い、読み込み順で後の宣言だけを改名する）のいずれかと同じ、または既存の規則で31文字の有意範囲で衝突するなら、`NameRegistry`で`cytlus_`付きの別名を割り当てる。(c)は、別のmoduleのlocal・仮引数がCのblock scopeでファイルスコープの名前を隠し、`geometry.area()`の呼び出しや`geometry.Point`の複合リテラルが別の実体を指すことを防ぐ。
4. どれにも当たらない名前は綴りのまま出す。rootの宣言も、複数ファイルの入力では3の規則に従う。ただしrootの`main`関数はCの入口なので改名しない（rootはどのmoduleからもimportできないため、別moduleの局所名`main`に隠されても参照先は変わらない）。
5. 固定名は改名できないので、複数ファイルの入力では、別のmoduleの固定名と同じ綴りの仮引数・localに`cytlus_`付きの名前を割り当てる（局所の名前は既存どおり`NamePosition::BlockScope`の綴りで引くので、改名の表へ加える）。これにより`a.foo()`（`#[export] pub fn foo`）や`a.Point { ... }`（`#[repr(C)] pub struct Point`）が、同名のlocalに隠されない。

`NameRegistry::seed`は全source名を占有済みにするので、規則は登録の有無ではなく上の(a)–(c)で判定する。

### DiagnosticsAndCli

`render`を`SourceMap`で位置をファイルへ戻す形に広げる（`render_in(map, diagnostic)`。既存の`render(diagnostic, source, name)`は単一ファイル用に残す）。CLIは`compile_program`の失敗を`render_in`で表示する。

### ModuleMatrix

`tests/modules/cases/<case>/`に`main.cyt`（root）・moduleのファイル・同じ処理を1つのファイルに書いた`flat.cyt`・期待する終了コード（`// expect:`）・必要なら`.c`を置く。`tests/modules/run_matrix.ps1`はgcc/clang×C99/C11/C17/C23×O0/O2で、`main.cyt`と`flat.cyt`の両方をbuild/runし、終了コードと標準出力が一致することを確かめる。caseは、同名の宣言、moduleをまたぐstructの値渡し、ひし形のimport、moduleの中の検査の停止、extern（同signatureを2つのmoduleで宣言）・exportとの併用を含む。既存のE2E・snapshotのrunnerは再帰しないので影響しない。

## Requirements Traceability

| Requirement | Components |
|---|---|
| 1.1, 1.3–1.7 | ModuleLoader |
| 1.2, 1.8 | ModuleSyntax |
| 2.1–2.3, 2.6, 2.12 | ModuleSyntax |
| 2.4, 2.5, 2.7–2.11 | ModuleNamespaces |
| 3.1–3.6 | ModuleNamespaces, ModuleCNames |
| 4.1–4.4 | SourceMap, ModuleLoader, DiagnosticsAndCli |
| 4.5–4.7 | ModuleLoader, DiagnosticsAndCli |
| 4.8 | ModuleCNames（既存の型定義の依存順をそのまま使う） |
| 5.1–5.3 | UsageAndEvidence |
| 6.1, 6.3 | ContractTests |
| 6.2 | ModuleMatrix |
| 6.4 | ModuleMatrix, UsageAndEvidence |

## Data Models

`SourceMap`・`ModuleId`・`Import`、`FunctionDef`/`StructDef`の`module`と`public`、`Expression::QualifiedName`、`TypeSyntax::Named.module`、`StructLiteral.module`。単一ファイルの入力では、すべての宣言が`ModuleId(0)`、修飾は`None`になる。

## Error Handling

読み込み・字句・構文の誤りは1つの段階として扱い、全ファイル分をまとめて返す。意味の誤りは既存のとおり。診断はすべて通し番号のspanを持ち、表示のときだけファイルと局所位置へ戻す。

## Testing Strategy

- **構文（1.2, 1.8, 2.2, 2.3, 2.6）**: `import`・`pub`の位置と回復、修飾付きの式・型・structリテラル、`if a.b {}`の不変、識別子`pub`。
- **読み込み（1.1, 1.3–1.7, 4.1–4.4）**: in-memoryの`ModuleSource`で、欠落・大文字小文字の不一致・不正な名前・循環（自己・間接・root）・ひし形・診断の順序と段階・表示path。
- **名前（2.4–2.12, 3.1–3.6）**: 公開・非公開、再公開なし、型の可視性、module名の隠蔽、固定名の一意性と同signatureのexternの統合（`A.P`と`P`で同じstructを書いた場合を含む）、root以外の`main`、`QualifiedName`の各腕（呼び出し・値・代入先、`m.wrapping_add`が組み込みにならないこと）、式の`x.f`と型の`x.T`の未定義。
- **C名（3.1, 3.3）**: rootの通常の関数とmoduleの`extern "C"`・`#[export]`・`#[repr(C)]`の同名、rootのlocal・仮引数と呼び出すmoduleの関数の同名、rootのlocal `Point`と`geometry.Point`の併用、別のmoduleの`#[export] pub fn foo`と同名のrootのlocal、`#[repr(C)] pub struct Point`と同名のrootのlocal。それぞれ生成Cがcompileでき、実行結果が単一ファイルの同等programと一致すること（ModuleMatrixにも同じcaseを置く）。
- **互換性（4.6, 4.7, 6.3）**: `import`を含まない入力のsnapshot 117件以上の不変、既存の`compile`の呼び出しの不変。
- **実行（6.2）**: ModuleMatrixの16構成。
- **回帰（6.4）**: 標準検証の14段、fmt・clippy、変更Rustファイルのcccc。

## Security Considerations

moduleの探索は与えられたrootのdirectoryに限り、`..`やpath区切りを含む名前はmodule名の規則で拒否するので、名前によってroot外のファイルを指すことはできない。同じdirectoryのsymlinkが外を指す場合はその先を読む（読み込み先の物理的な位置は検査しない）。
