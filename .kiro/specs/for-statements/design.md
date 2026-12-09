# Design Document

## Overview

既存のコンパイラの文としてC形式のforを追加する。新しい実行時機構や依存crateは導入しない。
各節の式は既存の型付け・評価計画・生成器を通す。

### Goals / Non-Goals

ループ局所変数、3節の省略、元ソースの診断位置、既存の評価順序を提供する。
for-each・区間・break/continue・新しい数値規則・値としてのif/forは対象外。

## Boundary Commitments

- 所有する責務: forの構文、AST、ループスコープ、既存visitorへの伝播、制御フローの生成。
- 所有しない責務: 型推論・算術・代入・名前安全化の規則そのもの、所有権、モジュール、profile。
- 依存方向: token/AST → parser → semantic → ValidatedProgram → codegen。名前収集は既存ASTと評価計画を利用する。
- 再検証: AST変更は全visitorとreturn解析、各節追加は評価順序・名前安全化・整数/配列の既存検証を要求する。
- 将来continueを加える場合は更新へ進む意味を別specで定義し、現在のwhile loweringを再審査する。

## Architecture

### Existing Architecture Analysis

`Statement::While`が型検査・評価計画・完全式収集・宣言名収集・return解析・生成器に
明示的に列挙されている。これらへ同じ境界でforを追加する。
lexerは既存の`lookup_ident`によりキーワードを分類するため字句走査の追加は不要。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Parser --> AST
    AST --> Semantic
    Semantic --> EvaluationPlan
    EvaluationPlan --> ValidatedProgram
    ValidatedProgram --> NameRegistry
    ValidatedProgram --> CodeGenerator
    NameRegistry --> CodeGenerator
```

Rust標準ライブラリと既存の標準C出力を使用する。依存・CLI・設定の追加はない。

## File Structure Plan

| ファイル | 責務 |
|---|---|
| `src/token.rs` | Forキーワードの分類 |
| `src/ast.rs` | For文の各節と本体の保持 |
| `src/parser.rs` | 3節の区切り・省略・本体を解析 |
| `src/semantic.rs` | headerとbodyのスコープ、各節の型検査 |
| `src/semantic/returns.rs` | 保守的なreturn解析 |
| `src/semantic/evaluation.rs` | 全節の評価計画 |
| `src/cnames.rs` | 初期化を含む全節の完全式・宣言名の収集 |
| `src/codegen.rs` | 外側scopeと保護付きwhileによる制御フロー |
| `tests/for_statements.rs` | 受理・診断・位置・生成構造の統合検証 |
| `tests/snapshot/expected/for_*.c` | 読める生成Cの固定 |
| `tests/e2e/cases/for_*.cyan` | snapshot共用入力、生成Cの値・停止・副作用の実行検証 |
| `tests/evaluation_order/order.cyan`, `order_harness.c`, `order_oracles.csv`, `run_order.ps1` | 既存の評価順序harnessに6ケースと保護構造検査を追加 |
| `docs/LANGUAGE_SPEC.md`, `.kiro/steering/product.md`, `.kiro/steering/roadmap.md` | 構文と現在地の同期 |
| `.kiro/specs/for-statements/` | 契約・委任・レビュー・検証証拠 |

## Components & Interfaces

### Parser / AST

`Statement::For { token, initializer: Option<Box<Statement>>, condition: Option<Expression>,
update: Option<Box<Expression>>, body: BlockStatement }`を追加する。
更新式のBoxは既存Statementのサイズを増大させないために用いる。
初期化はlet宣言または式。式は既存の式パーサーで解析し、ヘッダ中のifは値位置の
未対応診断で拒否する。return/while/forなどの文を初期化・更新に置くことはできない。
`for`の後の`(`、区切りの`;`2個、`)`、`{`を要求する。parse_block_statementの
「閉じ波括弧の次へ進む」規約を維持し、次の文を読み飛ばさない。
式のSpan・宣言名のSpanは元ソースのものを保持する。省略条件はNoneとし人工Spanは作らない。

### Semantic / EvaluationPlan / NameRegistry

forでscopeを1つ開始し、その中で初期化を既存の文検査、条件を`check_condition`、
更新を`Expectation::Statement`で検査する。本体は`analyze_block`によるさらに内側のscope。
初期化が式の場合も`Expectation::Statement`を通し、文としてのif特例へ入れない。
本体と更新は互いの宣言を共有しない。初期化のletは従来どおりinitializerより先に登録する。

評価計画、完全式収集、宣言名収集は初期化・条件・更新・本体をそれぞれ1回訪問する。
訪問時の短絡で後の節を落とさない。評価の実行時順序は生成器が保持する。
return解析はforを常にfalseとし、本体のreturnだけでは関数の全経路を満たさない。

### CodeGenerator

生成形は次とする。

```c
{
    /* initializer */
    while (1) {
        if (!(/* condition */)) { break; }
        {
            /* body */
        }
        /* update */
    }
}
```

条件省略時はguardを出さない。bool literalは既存whileと同じ形を使用できる。
非literal条件はC11の終了仮定を避ける既存の恒真while＋先頭guardを再利用する。
whileとforでこの生成規則を共有する。更新は本体の内側scopeを閉じた後に生成するため、
本体のshadowingで更新先が変わらない。return/trapはCの制御フローにより更新を通らない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1, 1.2, 1.3, 1.4, 1.5 | 構文・省略・拒否 | Parser, Semantic | For AST | parse/diagnose |
| 2.1, 2.2, 2.3, 2.4, 2.5 | 順序・短絡・停止 | CodeGenerator, EvaluationPlan | 既存の式計画 | init → test → body → update |
| 3.1, 3.2, 3.3, 3.4, 3.5 | スコープ・型・return | Semantic | ScopeStack, returns | header/bodyの入れ子 |
| 4.1, 4.2, 4.3 | 既存機能・名前・移植性 | 全component | NameRegistry, harness | 全pipeline |

## Error Handling

既存ParseAbort・構造化DiagnosticとSpanを用いる。構文誤り後は既存のトップレベル同期を
利用する。意味解析に失敗した入力からCを出力しない。診断数・位置の既存契約を維持する。

## Testing Strategy

- 1.1–1.5: 各節の省略8通り、let/式の初期化、必要区切り欠落、未閉鎖body、後続関数回復、for予約。
- 2.1–2.5: 初回false、0/複数反復、returnで更新停止、更新中trap、副作用の10進trace、短絡、保護付きloop。
- 3.1–3.5: 外側/本体shadow、loop後/更新からの未定義参照、自己参照、非mut更新、非bool、return不足。
- 4.1–4.3: 入れ子、配列・struct・wrapping、衝突するC名と評価用storage、snapshot、gcc/clang × C99/C11/C17/C23 × O0/O2。
- 既存標準14段、fmt、clippy、ccccを実行する。ログ・終了コード・対象commit/hashを保存し独立レビューへ渡す。

## Risks

`for`は従来もCキーワード名検査で宣言を拒否していた。今回から構文解析でキーワードとして扱う。
loopの省略条件だけでは必ずreturnすると判断しない。全経路return解析は既存whileと同じ。
