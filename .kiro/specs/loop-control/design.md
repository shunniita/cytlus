# Design Document: loop-control

## Overview

本仕様は、Cytlus コンパイラ（`cytlusc`）において、反復処理を途中で終了するラベルなし `break;` 文、および現在の反復を中断して次の反復へ進むラベルなし `continue;` 文を導入する技術設計を定める。

現行の Cytlus（`docs/LANGUAGE_SPEC.md`）では反復制御文として `break;` / `continue;` が未対応であり、早期脱出や反復スキップを行うには利用者が状態フラグ変数と多重 `if` を組み合わせる必要があった。本仕様は、`while` ループ、C形式 `for (init; cond; update)` ループ、整数範囲 `for-each`（`lo..hi`, `lo..=hi`）、および固定長配列 `for-each` の各構文において、直感的かつ安全な反復制御を実現する。

特に、スコープ脱出時処理である `defer` 文との相互作用（LIFO順の実行と、C形式 `for` や範囲 `for-each` の更新処理との順序関係）、`move` 型の値の確定代入・移動後使用データフロー解析、および生成CコードにおけるC言語構文（C形式の `switch` や補助ブロック）との干渉回避を設計の主軸とする。

### Goals

- ラベルなし `break;` 文による直近の内包ループからの即時脱出（要件 1.1〜1.4）。
- ラベルなし `continue;` 文による直近の内包ループの次反復移行と、C形式 `for` 更新式・範囲刻み幅・配列添字の確実な実行（要件 2.1〜2.6）。
- `break` / `continue` によるスコープ脱出時に、脱出ブロック内の `defer` 文を登録の逆順（LIFO）で確実に実行し、更新式より前に完了させる（要件 3.1〜3.3）。
- `defer` 本体内における `break` / `continue` の使用禁止と明確な診断（要件 3.4）。
- `break` / `continue` を含む制御フロー分岐における move 型の値のデータフロー追跡（脱出後合流点での移動後使用検知、戻り辺への状態反映、脱出経路上 defer のインプレース巻き戻し検証と二重消費防止）（要件 4.1〜4.3）。
- ループ外での使用や不正構文（ラベル付き、戻り値付き等）の正確な診断と、意味解析フェーズでの解析継続（要件 5.1〜5.4）。
- `break` / `continue` を使用しない既存プログラムの受理判定・診断・生成Cコードのバイト単位完全一致（要件 6.1）。
- 厳格なCコンパイラフラグ（`-pedantic-errors`, `-Werror=unused-label` 等）の下で警告なくコンパイルできるクリーンなC11コードの出力（要件 6.3）。
- 利用者向け言語仕様書およびステアリング文書の整合性更新（要件 6.4）。

### Non-Goals

- `TokenType` の新設および字句解析器（`src/lexer.rs`）の改変（名前位置の診断完全維持のため、文頭での構文認識を行う）。
- ラベル付き `break` / `continue`（例: `break 'outer;`, `continue 'loop1;`）。
- 値を返すループ式および `break <expr>;`（Rust 風の `let x = loop { break 42; };`）。
- 無限ループキーワード `loop { ... }` 構文の追加。
- `goto` 文の言語仕様への導入（コンパイラ内部のC下降表現としては使用するが、Cytlus 構文としては提供しない）。
- エラー時のみ実行する `errdefer`（後続仕様にて策定）。
- 非ループブロック（通常の `{ ... }` や `if` ブロック）に対するラベルなし `break`。
- `match` 式の arm における `break` / `continue`（式 arm は式のみを受理し、文は記述不可）。

## Boundary Commitments

### This Spec Owns

- `src/ast.rs` における `Statement::Break { token: Token }` および `Statement::Continue { token: Token }` のノード定義。
- `src/parser.rs` における `parse_statement` および `parse_defer_statement` での文頭 `Ident("break")` / `Ident("continue")` 認識、後続不正トークンの拒否。
- `src/semantic.rs` および `src/semantic/range_foreach.rs` におけるループ深度 `loop_depth` の追跡と、ループ外・`defer` 内（内部ネストループ含む）での不適切な使用の静的診断。
- `src/semantic/moves/flow.rs` におけるループ早期脱出のデータフロー追跡（`LoopFlowContext`、脱出時 defer のインプレース `unwind` 検証、合流点および戻り辺への状態反映、到達不能 match arm の状態隔離）。
- `src/codegen.rs` および `src/codegen/range_foreach.rs` における関数ローカル番号付け C ラベル（`cytlus_break_<n>`, `cytlus_continue_<n>`）への `goto` 下降、参照時のみのラベル出力制御（末尾空文 `;` 付加）、`emit_block_body` での重複 defer 抑止、および `defer` フレームの LIFO 順出力。
- `src/semantic/returns.rs`, `src/semantic/evaluation.rs`, `src/semantic/references.rs`, `src/cnames.rs` における網羅的 `Statement` match アームの整合。
- `docs/LANGUAGE_SPEC.md`, `.kiro/steering/ownership-review.md` の記述更新、仕様コード抽出テスト `tests/loop_control/docs.py` の新設。
- 互換性検証スクリプト `tests/loop_control/compat.ps1` および `tests/loop_control/compat/inventory.json` の整備と全テストケースでの完全一致証明。

### Out of Boundary

- `src/token.rs` および `src/lexer.rs` の字句仕様変更（`"break"` / `"continue"` は既存どおり `TokenType::Ident` として字句解析される）。
- ラベル構文・ラベル名前空間の言語仕様への導入。
- `match` 式 arm 内での制御文の許可。
- `returns.rs` の既存の戻り値解析意味論の変更（`while (true)` 等のループは `break` の有無にかかわらず非発散として扱う既存方針を維持）。
- C ターゲット以外のバックエンド生成。

### Allowed Dependencies

- Rust 標準ライブラリ (`std`)。
- 既存の内部クレートモジュール（`crate::token`, `crate::lexer`, `crate::ast`, `crate::parser`, `crate::semantic`, `crate::codegen`, `crate::cnames`, `crate::types`）。
- 外部クレートの追加や Cargo.toml の変更は一切行わない。

### Revalidation Triggers

- `defer` 文の実行タイミングやセマンティクスの変更（`defer-statements` の改定）。
- `match` 文の C コード下降の変更（C形式 `switch` の採用等）。
- `for-each` ループの展開形式（`range_foreach.rs`）の制御フロー構造の変更。
- C コンパイラ警告フラグ（`tests/e2e/run_e2e.ps1`）の追加・変更。

## Architecture

### Existing Architecture Analysis

現行コンパイラにおける反復文とスコープ脱出の処理構造は以下の通りである：

1. **構文解析 (`src/parser.rs`)**:
   `parse_statement`（904行目）においてトークン種別に応じて文を振り分ける。
   現在 `"break"`, `"continue"` はキーワード登録されておらず（`src/token.rs` 243行目 `lookup_ident`）、`TokenType::Ident` として字句解析される。C予約語表（`src/creserved.rs` 277, 281行目）にあるため、識別子位置（`let break = 1;` や `fn break()`, `struct S { break: i32 }`）に置かれた場合は意味解析（`src/semantic.rs` 1426行目）で `error: `break` is a C keyword and cannot be used as a variable name` として拒否される（`tests/cli.rs:698-752`）。文頭で `break;` と書いた場合は式文として解析され、`error: undefined variable `break`` となる。
2. **意味解析 (`src/semantic.rs`)**:
   `struct BodyOutputs<'a>`（3022行目）で各種解析テーブルを管理。`Statement::While`（3701行目）、`Statement::For`（3722行目）、`range_foreach::analyze`（`src/semantic/range_foreach.rs` 5行目）で各ループの本体を走査。
   `defer` 文の本体解析時（3489行目）に `out.defer_names.references` にフレームを push しており、`Statement::Return`（3680行目）では `!out.defer_names.references.is_empty()` を見て `"`return` is not allowed inside `defer`"` を報告している。ループの入れ子深度は現在追跡されていない。
3. **Move フロー解析 (`src/semantic/moves/flow.rs`)**:
   `MoveFlow`（676行目）は確定代入および move 追跡を行う。`Clone` ではなく、`unwind(depth)`（774行目）はインプレースでスタック上の defer を実行して `self.state` を前進させる。
   `Statement::Return`（876行目）は `self.unwind(0)?;` を呼んで `FlowExit::Unreachable` を返している。分岐呼び出し元（`if`, `match`, `loop`）は分岐前に `self.frames` を保存・復元している。
   `check_loop`（1077行目）は不動点反復を実行しているが、早期脱出（`break`/`continue`）経路が存在しない前提となっている。
4. **C コード生成 (`src/codegen.rs`, `src/codegen/range_foreach.rs`)**:
   - `while`: 条件が真偽値リテラルでなければ `while (1) { if (!(cond)) { break; } ... }` として出力（1168行目 `emit_loop_start`）。
   - C形式 `for`: `{ init; while (1) { if (!(cond)) { break; } { body } update; } }`（1108〜1125行目）。
   - 範囲 `for-each`: `{ current = start; ... while (cond) { binding = current; { body } overflow_guard; current = current + stride; } }`（`range_foreach.rs` 105〜135行目）。
   - 配列 `for-each`: `for (index = 0; index < len; ++index) { binding = ...; { body } }`（`range_foreach.rs` 37〜48行目）。
   - `emit_block_body`（854行目）: 最後の文が `Return` でなければ末尾で `self.emit_defers(1)` を呼ぶ。
   - `defer` フレーム: `defer_frames: Vec<DeferFrame>`（308行目）。`emit_defers(frame_count)`（888行目）により直近のフレームから順に LIFO で展開。

### Architecture Pattern & Boundary Map

コンパイラパイプライン全体における本仕様のコンポーネント配置と境界関係を以下に示す：

```mermaid
flowchart TD
    subgraph Frontend["1. Frontend (Parsing & AST)"]
        Lexer["src/lexer.rs & src/token.rs<br/>(変更なし: Ident(&quot;break&quot;) として供給)"]
        Lexer --> Parser["src/parser.rs<br/>parse_statement: Ident(&quot;break&quot;) 認識<br/>parse_defer_statement: break/continue 認識"]
        Parser --> AST["src/ast.rs<br/>Statement::Break<br/>Statement::Continue"]
    end

    subgraph SemanticAnalysis["2. Semantic Analysis & Flow"]
        AST --> Semantic["src/semantic.rs<br/>BodyOutputs.loop_depth<br/>defer_names check (ネスト含む全面禁止)"]
        Semantic --> MoveFlow["src/semantic/moves/flow.rs<br/>LoopFlowContext<br/>In-place self.unwind(depth)<br/>check_loop fixed-point"]
        AST --> Returns["src/semantic/returns.rs<br/>statement_always_returns = false"]
        AST --> References["src/semantic/references.rs<br/>check_statement (no-op)"]
        AST --> Evaluation["src/semantic/evaluation.rs<br/>walk_body & planner (no-op)"]
    end

    subgraph Backend["3. Backend (Codegen & Lowering)"]
        AST --> Codegen["src/codegen.rs<br/>LoopControlContext (next_loop_id reset per func)<br/>emit_defers unwinding<br/>goto cytlus_break_N; / cytlus_continue_N;<br/>emit_block_body dead defer suppression"]
        Codegen --> RangeForeach["src/codegen/range_foreach.rs<br/>Label placement before stride/overflow guard"]
    end

    Frontend --> SemanticAnalysis
    SemanticAnalysis --> Backend
```

### Technology Stack

| 領域 | 使用技術 / 基準 | 備考 |
|---|---|---|
| 実装言語 | Rust 2021 (MSRV 1.83.0 / locked) | プロジェクト共通規定 |
| 出力ターゲット | C11 標準 C (`-std=c11`, `-pedantic-errors`) | `tests/e2e/run_e2e.ps1` 準拠 |
| C ラベル名前空間 | C11 §6.2.3 (label names, function scope) | `cnames.rs:96-97` に対する正当な例外 |
| 診断管理 | `Diagnostic::new(message, span)` (`src/diagnostic.rs`) | 原文完全一致 |
| 互換性テスト | PowerShell 7 / Python 3 (`compat.ps1`, `inventory.json`) | 全 `.cyt` ファイルの SHA-256 出力比較 |

## File Structure Plan

### Directory Structure

```
newlang_to_C/
├── src/
│   ├── ast.rs                      # [M] Statement::Break / Continue ノード定義
│   ├── parser.rs                   # [M] parse_statement, parse_defer_statement での文頭構文解析
│   ├── semantic.rs                 # [M] BodyOutputs.loop_depth, 文脈診断 (defer 内・ループ外)
│   ├── semantic/
│   │   ├── range_foreach.rs        # [M] analyze 内での loop_depth 増減管理
│   │   ├── moves/
│   │   │   └── flow.rs             # [M] LoopFlowContext, インプレース unwind, 不動点合流, match 隔離
│   │   ├── returns.rs              # [M] statement_always_returns にアーム追加 (false 返却)
│   │   ├── references.rs           # [M] check_statement にアーム追加 (式検査なし)
│   │   └── evaluation.rs           # [M] EvaluationPlanner, walk_body にアーム追加
│   ├── cnames.rs                   # [M] 式・宣言走査 match アーム追加
│   ├── codegen.rs                  # [M] LoopControlContext, next_loop_id, defer 展開, goto 下降
│   └── codegen/
│       └── range_foreach.rs        # [M] 範囲・配列 for-each のラベル配置
├── docs/
│   └── LANGUAGE_SPEC.md            # [M] 未対応記述の削除、break/continue 構文と defer 順序の仕様追記
├── .kiro/
│   └── steering/
│       └── ownership-review.md     # [M] 32, 131, 134行目の break/continue 対応記述の更新
└── tests/
    ├── loop_control.rs             # [C] loop-control 単体・結合テスト
    ├── loop_control/
    │   ├── docs.py                 # [C] LANGUAGE_SPEC.md 内のコード例抽出・実行検証スクリプト
    │   ├── compat.ps1              # [C] ベースコミットとの生成 C バイト完全一致検証スクリプト
    │   └── compat/
    │       └── inventory.json      # [C] 全 .cyt ファイルおよび埋め込みソースのインベントリ
```
*(凡例: `[M]` = 既存ファイルの変更, `[C]` = 新規作成)*

### Modified Files

| ファイルパス | 主な責務（単一責務の原則） |
|---|---|
| `src/ast.rs` | 抽象構文木における `Statement::Break { token }`, `Statement::Continue { token }` の定義。 |
| `src/parser.rs` | 文頭位置での `break;` / `continue;` 構文解析、後続不正トークンの拒否、および `defer` 直下の受理。 |
| `src/semantic.rs` | `BodyOutputs` によるループ深度の追跡と、ループ外・`defer` 内（ネスト含む）での静的検査。 |
| `src/semantic/range_foreach.rs` | 範囲および配列 `for-each` ループ本体解析時におけるループ深度の増減管理。 |
| `src/semantic/moves/flow.rs` | `LoopFlowContext` を用いたインプレース defer 巻き戻し検証、二重消費防止、合流点・戻り辺への状態反映。 |
| `src/semantic/returns.rs` | `break` / `continue` 文に対する非発散（常に値を返すとはみなさない）戻り値到達性判定。 |
| `src/semantic/references.rs` | `break` / `continue` 文に対する参照安全性走査アームの整合（何もしない）。 |
| `src/semantic/evaluation.rs` | 式評価計画（`EvaluationPlanner`）および AST 巡回（`walk_body`）における match アーム整合。 |
| `src/cnames.rs` | AST 走査関数の match アーム整合。 |
| `src/codegen.rs` | 関数単位のループ番号付け、defer 巻き戻し展開、`goto` 文出力、末尾重複 defer 抑止、およびラベル配置。 |
| `src/codegen/range_foreach.rs` | 範囲および配列 `for-each` における再開ラベル（更新式直前）および脱出ラベル（ループ直後）の配置。 |
| `docs/LANGUAGE_SPEC.md` | 利用者向け言語仕様書における未対応記述の解除と、ループ制御構文・defer評価順序の追記（要件 6.4）。 |
| `.kiro/steering/ownership-review.md` | 所有権・defer・脱出制御に関するステアリング記述の更新（要件 6.4）。 |
| `tests/loop_control.rs` | 構文解析・文脈エラー診断・move 追跡・defer 評価順序・C コード出力の包括的ユニットテスト。 |
| `tests/loop_control/docs.py` | `docs/LANGUAGE_SPEC.md` 内に記述された全サンプルコードの自動抽出・実行検証（要件 6.4）。 |
| `tests/loop_control/compat.ps1` | リポジトリ全域の既存プログラムの生成 C コードがベースコミットとバイト完全一致することの自動検証。 |
| `tests/loop_control/compat/inventory.json` | 互換性検証の対象となる全 `.cyt` ファイルおよび埋め込みケースの一覧定義。 |

## System Flows

### 制御フローと defer 巻き戻しシーケンス (`break;` / `continue;`)

```mermaid
sequenceDiagram
    autonumber
    actor Caller as 実行スレッド
    participant Loop as ループ外枠 (Codegen)
    participant Body as ループ本体ブロック
    participant InnerBlock as ネストされたブロック (例: if)
    participant Exit as 脱出点 (break; / continue;)

    Loop->>Body: ループ突入 (loop_entry_depth 記録)
    Body->>Body: defer D1 登録 (本体フレーム)
    Body->>InnerBlock: if ブロック突入
    InnerBlock->>InnerBlock: defer D2 登録 (内側フレーム)
    InnerBlock->>Exit: break; または continue; 実行
    
    rect rgb(240, 248, 255)
        note over Exit: defer 巻き戻し (emit_defers)
        Exit->>Exit: 内側フレームの D2 を逆順実行 (LIFO)
        Exit->>Exit: 本体フレームの D1 を逆順実行 (LIFO)
    end

    alt break; の場合
        Exit->>Loop: goto cytlus_break_N; (ループ外へ直接ジャンプ)
        Loop->>Caller: ループ直後の後続文を実行
    else continue; の場合
        Exit->>Loop: goto cytlus_continue_N; (更新位置へ直接ジャンプ)
        Loop->>Loop: 更新式 (update 式 / 刻み幅加算 / 添字加算) 実行
        Loop->>Loop: 条件式再評価 -> 次反復へ
    end
```

### Move データフロー反復解析フロー (`check_loop`)

```mermaid
flowchart TD
    Start["check_loop 開始 (head = entry)"] --> FrameInit["frame_depth = self.frames.len()<br/>outer_bindings = self.state.bindings.len()"]
    FrameInit --> Cond["条件式評価 (condition_exit 記録)"]
    Cond --> PushContext["LoopFlowContext push (break_states/continue_states 初期化)"]
    PushContext --> CheckBody["check_block(body) 実行"]
    
    CheckBody --> StmtLoop{本体内の各文}
    StmtLoop -- "break;" --> CheckDeferB["インプレース self.unwind(target_depth)"]
    CheckDeferB --> RecBreak["Reachable(state) なら truncate して break_states 保存<br/>(FlowExit::Unreachable 返却)"]
    
    StmtLoop -- "continue;" --> CheckDeferC["インプレース self.unwind(target_depth)"]
    CheckDeferC --> ExecUpdate["update 式評価 (あれば)"]
    ExecUpdate --> RecCont["Reachable(state) なら truncate して continue_states 保存<br/>(FlowExit::Unreachable 返却)"]
    
    StmtLoop -- 通常文 --> NextStmt["後続文の解析継続"]
    
    RecBreak & RecCont & NextStmt --> EndBody["本体走査完了"]
    
    EndBody --> JoinBack["戻り辺合流: back_edge = body_end ∪ continue_states"]
    JoinBack --> CalcNext["next = entry ∩ back_edge"]
    
    CalcNext --> Converged{"next == head ? (不動点収束)"}
    Converged -- No --> UpdateHead["head = next"] --> Cond
    Converged -- Yes --> JoinExit["ループ脱出点合流:<br/>exit = condition_exit ∩ break_states"]
    JoinExit --> ReturnExit["FlowExit::Reachable(exit) 返却<br/>(無限ループかつ break なしなら Unreachable)"]
```

> 注: 以下のコード断片で `{break_label}:;` を外側ブロックの `}` の内側に出力している箇所は、各「意図する生成C」の例に合わせて、外側ブロックの `}` の直後に出力する（ループ初期化変数と一時変数のスコープを閉じた後に着地させる）。

## Requirements Traceability

| 要件 ID | 要件の概要 | 設計コンポーネント | 実装方針・検証方法 |
|---|---|---|---|
| **1.1** | ループ本体からの `break;` 即時終了と直後への制御移行 | `src/codegen.rs` | `goto cytlus_break_N;` を出力し、ループ直後に `cytlus_break_N:;` を配置。 |
| **1.2** | 入れ子ループにおける最内ループのみの終了 | `src/codegen.rs`, `src/semantic.rs` | ループコンテキストスタック（`loop_stack.last()`）により最内ループのラベルのみを対象とする。 |
| **1.3** | ループ内 `match` 文 arm 内の `break;` による最内ループ脱出 | `src/codegen.rs`, `src/codegen/tagged_unions.rs` | `match` はラベルスタックを変更しないため、最内ループの `cytlus_break_N` へ安全に脱出。 |
| **1.4** | 補助ブロック・補助ループと干渉しない直接脱出 C コード | `src/codegen.rs` | C言語の直接 `break` ではなくループ固有の `goto cytlus_break_N;` を使用し、C構造と干渉させない。 |
| **1.5** | `break;` を含むループの非発散扱い（戻り値解析） | `src/semantic/returns.rs` | `statement_always_returns` において `Break` / `Continue` は `false` を返し、ループ直後への到達性を維持。 |
| **2.1** | `while` ループでの `continue;` による条件再評価 | `src/codegen.rs` | ループ末尾の `cytlus_continue_N:;` へジャンプし、C の `while` 条件再評価へ移行。 |
| **2.2** | C形式 `for` での `continue;` による `update` 実行後の条件再評価 | `src/codegen.rs` | `cytlus_continue_N:` を `update` 式文の直前に配置し、確実に更新式を実行。 |
| **2.3** | 範囲 `for-each` での `continue;` による刻み幅加算・境界検査後の次反復 | `src/codegen/range_foreach.rs` | `cytlus_continue_N:` をオーバーフローガードおよび刻み幅加算の直前に配置。 |
| **2.4** | 固定長配列 `for-each` での `continue;` による添字更新後の次反復 | `src/codegen/range_foreach.rs` | `cytlus_continue_N:` を本体末尾（C `for` の `++index` 直前）に配置。 |
| **2.5** | 入れ子ループにおける最内ループ次反復移行 | `src/codegen.rs` | 最内ループコンテキストの `cytlus_continue_N` を使用。 |
| **2.6** | ループ内 `match` 文 arm 内の `continue;` による次反復移行 | `src/codegen.rs` | 最内ループの `cytlus_continue_N` へジャンプ。 |
| **3.1** | `break;` 脱出時の脱出先ループ境界までの各ブロック `defer` のLIFO実行 | `src/codegen.rs` | `self.emit_defers(self.defer_frames.len() - loop_entry_depth)` をジャンプ直前に展開。 |
| **3.2** | `continue;` 実行時のループ本体ブロックまでの各ブロック `defer` のLIFO実行 | `src/codegen.rs` | `self.emit_defers(self.defer_frames.len() - loop_entry_depth)` をジャンプ直前に展開。 |
| **3.3** | C形式 `for` / 範囲 `for-each` での本体 `defer` 完了後の更新式・刻み幅加算評価 | `src/codegen.rs`, `src/codegen/range_foreach.rs` | `emit_defers` を出力した後に `goto cytlus_continue_N;` で更新式手前へ跳ぶため順序保証。 |
| **3.4** | `defer` 内での `break;` / `continue;` 禁止診断 | `src/semantic.rs` | `!out.defer_names.references.is_empty()` 時に診断 `` `break` is not allowed inside `defer` `` 等を出力（内部ループ含む）。 |
| **4.1** | `break;` 脱出経路の move 状態のループ後合流への反映と移動後使用診断 | `src/semantic/moves/flow.rs` | インプレース `unwind` 後の `break_states` をループ直後の合流点に交差反映。二重消費を含む移動後使用を診断。 |
| **4.2** | `continue;` による戻り辺への move 状態反映と後続反復での移動後使用診断 | `src/semantic/moves/flow.rs` | インプレース `unwind` 後の `continue_states` を戻り辺に合流反映。後続反復での使用を診断。 |
| **4.3** | `break;` / `continue;` 脱出経路上 `defer` による移動変数使用の保護規則診断 | `src/semantic/moves/flow.rs` | 脱出解析時にインプレース `self.unwind(target_depth)` を実行して defer 内の変数を検査。 |
| **5.1** | ループ外 `break;` の診断 | `src/semantic.rs` | `out.loop_depth == 0` の場合に `` `break` outside of a loop `` を出力。 |
| **5.2** | ループ外 `continue;` の診断 | `src/semantic.rs` | `out.loop_depth == 0` の場合に `` `continue` outside of a loop `` を出力。 |
| **5.3** | 不正後続トークン（ラベル・戻り値等）の構文エラー診断 | `src/parser.rs` | 文頭ガード `&& self.peek_token_is(&TokenType::Semicolon)` により、後続に値やラベルがある場合は式文へフォールスルーし、式文のセミコロン検査（`expected ';' after the expression statement, found ...`）により単一の構文エラーとして拒否。 |
| **5.4** | 不正文脈診断後の後続文の解析・診断継続 | `src/semantic.rs` | 意味解析フェーズにおいて文脈エラー（ループ外・defer内）を報告後も後続文の解析を継続。 |
| **6.1** | `break`/`continue` 未使用プログラムの判定・診断・生成Cバイト完全一致 | 全体, `tests/loop_control/compat.ps1` | `TokenType` を追加せず、ラベル出力を使用時のみに制限して全既存プログラムでバイト完全一致を達成。 |
| **6.2** | 戻り値解析（`returns.rs`）の既存挙動維持（`while (true)` 等を非発散扱い） | `src/semantic/returns.rs` | `statement_always_returns` で `Break` / `Continue` を `false` とし、既存の保守的ルールを維持。 |
| **6.3** | E2E警告検証（`tests/e2e/run_e2e.ps1` に `-Werror=unused-label` を追加）に合格するC11出力 | `src/codegen.rs`, `tests/e2e/run_e2e.ps1` | C11 §6.8.1 に従いラベル直後に空文 `;` を付加し、参照時のみ出力することで `-Werror=unused-label` 下で警告・エラーゼロを達成（`tests/loop_control.rs` ではテスト単位で `-Wall -Wextra -Werror` を適用可能）。 |
| **6.4** | 利用者文書への機能・評価順序・禁止文脈の記述および検証 | `docs/LANGUAGE_SPEC.md`, `tests/loop_control/docs.py` | 仕様書を更新し、`docs.py` による自動テストでコード例の正当性を証明。 |

## Components and Interfaces

### 1. Syntax & Parsing (`src/ast.rs`, `src/parser.rs`)

#### トークン定義および字句解析方針（TokenType を変更しない）
- `src/token.rs` および `src/lexer.rs` には一切手を加えない。
- `"break"` および `"continue"` は既存どおり `TokenType::Ident("break")` および `TokenType::Ident("continue")` として字句解析される。
- これにより、`let break = 1;`, `fn break()`, `struct break`, `struct S { break: i32 }` などのあらゆる識別子位置において、現行の C 予約語診断（`src/semantic.rs:1426`）である `error: `break` is a C keyword and cannot be used as a variable name` がバイト単位で完全に維持される（`tests/cli.rs:698-752` のピン留めを維持）。

#### AST ノード定義 (`src/ast.rs`)
`Statement` enum（330〜407行目）に以下のバリアントを新設する（新規）：
```rust
pub enum Statement {
    // ... 既存バリアント ...
    /// `break;` 文
    Break {
        token: Token,
    },
    /// `continue;` 文
    Continue {
        token: Token,
    },
}
```

#### 構文解析器 (`src/parser.rs`)
1. `parse_statement`（904〜915行目）に文頭識別子ディスパッチを追加：
```rust
    fn parse_statement(&mut self) -> PResult<Statement> {
        match self.cur_token.token_type {
            TokenType::Let => self.parse_statement_let(),
            TokenType::Return => self.parse_return_statement(),
            TokenType::Ident(ref name)
                if name == "break" && self.peek_token_is(&TokenType::Semicolon) => {
                self.parse_break_statement()
            }
            TokenType::Ident(ref name)
                if name == "continue" && self.peek_token_is(&TokenType::Semicolon) => {
                self.parse_continue_statement()
            }
            TokenType::While => self.parse_while_statement(),
            TokenType::For => self.parse_for_statement(),
            TokenType::If => self.parse_if_statement(),
            TokenType::Defer => self.parse_defer_statement(),
            _ if self.is_statement_match_start() => self.parse_match_statement(),
            _ => self.parse_block_expression_statement(),
        }
    }
```

2. `parse_defer_statement`（962〜985行目）に `break` / `continue` 文の認識を追加：
```rust
    fn parse_defer_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.next_token();
        let body = match self.cur_token.token_type {
            TokenType::LBrace => DeferBody::Block(self.parse_block_statement()?),
            TokenType::If => DeferBody::Statement(Box::new(self.parse_if_statement()?)),
            _ if self.is_statement_match_start() => {
                DeferBody::Statement(Box::new(self.parse_match_statement()?))
            }
            TokenType::Ident(ref name)
                if name == "break" && self.peek_token_is(&TokenType::Semicolon) => {
                DeferBody::Statement(Box::new(self.parse_break_statement()?)) // 新規
            }
            TokenType::Ident(ref name)
                if name == "continue" && self.peek_token_is(&TokenType::Semicolon) => {
                DeferBody::Statement(Box::new(self.parse_continue_statement()?)) // 新規
            }
            TokenType::Let
            | TokenType::While
            // ... 既存のエラーバリアント ...
```
これにより、`defer break;` および `defer continue;` は構文的に `Statement::Defer` として受理され、意味解析段階で要件 3.4 の診断（`` `break` is not allowed inside `defer` ``）が出力される。

3. 構文解析ヘルパーメソッドの新設（新規）：
```rust
    fn parse_break_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::Semicolon, "`;` after `break`")?;
        Ok(Statement::Break { token })
    }

    fn parse_continue_statement(&mut self) -> PResult<Statement> {
        let token = self.cur_token.clone();
        self.expect_peek(TokenType::Semicolon, "`;` after `continue`")?;
        Ok(Statement::Continue { token })
    }
```
- **不正後続トークンおよび非制御文のフォールスルー挙動**:
  - `break 42;`, `break x;`, `break = 1;`, `break.x = 1;`, `break[0] = 1;`, `break(1);` など、直後がセミコロンでない文頭 `break` / `continue` は、上記の文頭ガード（`&& self.peek_token_is(&TokenType::Semicolon)`）に一致せず、既存の式文解析 `parse_block_expression_statement()` へフォールスルーする。
  - `break 42;` や `break x;` の場合、`break` が式として解析された直後の式文終端検査で `error: expected `;` after the expression statement, found `42`` / `found `x`` が報告される（現行コンパイラの出力とバイト単位で完全一致し、要件 5.3 の単一構文診断を満たす）。
  - `break = 1;` や `break(1);` の場合、代入式・関数呼び出し式として解析された後、意味解析で `error: undefined variable `break`` / `error: undefined function `break`` が報告される（現行と完全一致）。
  - `break 'a;` の場合、字句解析器が `'` を無効文字として `LexErrorKind::InvalidCharacter`（`error: unknown character \'`）を報告し、パーサー同期に入る。
  - したがって、意味が変わるのは `break;` および `continue;` のみであり、現行の未定義変数エラーから `Statement::Break` / `Statement::Continue` への遷移となる。
  - **構文解析のエラー回復**: `parse_block_contents`（861行目）は `parse_statement()?` で直ちにエラーを呼び出し元へ伝播させ、トップレベル関数宣言の解析を中断して次の宣言先頭（`synchronize()`、305行目）から回復する。

---

### 2. Context Checks & Defer Guard (`src/semantic.rs`, `src/semantic/range_foreach.rs`)

#### 状態モデル (`src/semantic.rs`)
`struct BodyOutputs<'a>`（3022行目）にループ深度フィールドを追加する（新規）：
```rust
struct BodyOutputs<'a> {
    // ... 既存フィールド ...
    loop_depth: usize, // 新規: 現在のループ入れ子深度 (初期値 0)
    diagnostics: &'a mut Vec<Diagnostic>,
}
```

#### ループ走査時の深度管理
1. `src/semantic.rs` 3701行目 `Statement::While`:
   ```rust
   out.loop_depth += 1;
   analyze_block(body, scopes, globals, names, return_type, out);
   out.loop_depth -= 1;
   ```
2. `src/semantic.rs` 3722行目 `Statement::For`:
   ```rust
   out.loop_depth += 1;
   analyze_block(body, scopes, globals, names, return_type, out);
   out.loop_depth -= 1;
   ```
3. `src/semantic/range_foreach.rs` 5行目 `analyze`:
   ```rust
   out.loop_depth += 1;
   analyze_statements(&body.statements, scopes, globals, names, return_type, out);
   out.loop_depth -= 1;
   ```

#### 意味解析文脈検査
`src/semantic.rs` の `analyze_statements`（3574行目）に以下の match アームを追加する（新規）：
```rust
    Statement::Break { token } => {
        let deferred = !out.defer_names.references.is_empty();
        if deferred {
            out.diagnostics.push(Diagnostic::new(
                "`break` is not allowed inside `defer`",
                token.span,
            ));
        }
        if out.loop_depth == 0 {
            out.diagnostics.push(Diagnostic::new(
                "`break` outside of a loop",
                token.span,
            ));
        }
    }
    Statement::Continue { token } => {
        let deferred = !out.defer_names.references.is_empty();
        if deferred {
            out.diagnostics.push(Diagnostic::new(
                "`continue` is not allowed inside `defer`",
                token.span,
            ));
        }
        if out.loop_depth == 0 {
            out.diagnostics.push(Diagnostic::new(
                "`continue` outside of a loop",
                token.span,
            ));
        }
    }
```
- **defer 内ネストループの完全禁止**:
  `!out.defer_names.references.is_empty()` は、`defer` 本体の直下だけでなく、`defer` のブロック内部にネストされたループ（例: `defer { while (c) { break; } }`）の内部でも真となる。Cコード生成時に defer 本体が複製されることによる C ラベル重複（`error: duplicate label`）を防ぐため、defer 内部での `break` / `continue` は一貫して要件 3.4 の診断を出力して拒否する。
- **解析の継続（要件 5.4）**:
  上記のエラーは `out.diagnostics` に push されるのみであり、`analyze_statements` のループは中断されないため、同一ブロック内の後続の独立した文の意味解析が継続される。

---

### 3. Move Flow Analysis (`src/semantic/moves/flow.rs`)

#### ループフローコンテキスト
`MoveFlow<'a>`（676行目）にアクティブなループのコンテキストスタックを追加する（新規）：
```rust
struct LoopFlowContext {
    frame_depth: usize,
    outer_bindings: usize,
    break_states: Vec<FlowState>,
    continue_states: Vec<FlowState>,
}

struct MoveFlow<'a> {
    // ... 既存フィールド ...
    loop_stack: Vec<LoopFlowContext>, // 新規
}
```
- **構造体インスタンス化箇所の初期化**:
  `MoveFlow` は `src/semantic/moves/flow.rs:302`（通常フロー解析開始時）および `flow.rs:1477`（ユニットテスト `rejects_branch_reinit_on_conflicted_root`、1484行目付近）でリテラル構築されている。双方の初期化に `loop_stack: Vec::new()` を追加する。

#### インプレース unwind と二重消費防止
`check_statement`（816行目）に match アームを追加する（新規）：
```rust
    Statement::Break { .. } => {
        let (target_depth, outer_bindings) = match self.loop_stack.last() {
            Some(ctx) => (ctx.frame_depth, ctx.outer_bindings),
            None => return Some(FlowExit::Unreachable),
        };
        // インプレースで defer を巻き戻し実行 (Return: flow.rs:880 と同一)
        if let FlowExit::Reachable(mut state) = self.unwind(target_depth)? {
            state.bindings.truncate(outer_bindings);
            if let Some(ctx) = self.loop_stack.last_mut() {
                ctx.break_states.push(state);
            }
        }
        return Some(FlowExit::Unreachable);
    }
    Statement::Continue { .. } => {
        let (target_depth, outer_bindings) = match self.loop_stack.last() {
            Some(ctx) => (ctx.frame_depth, ctx.outer_bindings),
            None => return Some(FlowExit::Unreachable),
        };
        // インプレースで defer を巻き戻し実行
        if let FlowExit::Reachable(mut state) = self.unwind(target_depth)? {
            state.bindings.truncate(outer_bindings);
            if let Some(ctx) = self.loop_stack.last_mut() {
                ctx.continue_states.push(state);
            }
        }
        return Some(FlowExit::Unreachable);
    }
```
- **インプレース unwind の利点と整合性**:
  `MoveFlow` は `Clone` ではないため、`self.unwind(target_depth)` を直接実行する。これにより、脱出経路上の defer 内で消費された変数は確実に `self.state` において move 済みとなり、その状態が `break_states` に保存される。呼び出し元（`if`, `match`, `loop`）は分岐前に `self.frames` をクローン保存しており、脱出後に正しく復元される。
- **二重消費（double consume）の防止**:
  `while (true) { defer eat(h); break; } eat(h);` の場合、`break;` の時点で `defer eat(h)` が評価され、`h` が消費された状態が `break_states` に入る。ループ直後の合流点はこの状態を引き継ぐため、ループ後の `eat(h)` は「移動後使用（use of moved value）」として確実に拒否される（要件 4.1, 4.3）。
- **借用の安全性**:
  `self.unwind` を呼び出す前に `(target_depth, outer_bindings)` をコピー取得し、`loop_stack.last_mut()` をメソッド呼び出しをまたいで保持しない。

#### `check_loop` における不動点反復
`check_loop`（1077〜1130行目）:
1. ループ突入時、`self.loop_stack.push(LoopFlowContext { frame_depth: self.frames.len(), outer_bindings: self.state.bindings.len(), break_states: Vec::new(), continue_states: Vec::new() })`。
2. 反復の各周回開始時に `context.break_states.clear()`, `context.continue_states.clear()`。
3. ループ本体実行後、戻り辺（back-edge）の入力状態を計算：
   ```rust
   let mut back_edge_states = Vec::new();
   if let FlowExit::Reachable(body_state) = body_exit {
       let mut state = body_state;
       state.bindings.truncate(outer);
       if let Some(update) = update {
           self.state = state;
           self.check_expression(update, UseMode::Value)?;
           state = self.state.clone();
       }
       back_edge_states.push(state);
   }
   for mut cont_state in context.continue_states.drain(..) {
       if let Some(update) = update {
           self.state = cont_state;
           self.check_expression(update, UseMode::Value)?;
           cont_state = self.state.clone();
       }
       back_edge_states.push(cont_state);
   }
   let next = if back_edge_states.is_empty() {
       entry.clone()
   } else {
       let joined_back = back_edge_states.into_iter().reduce(|a, b| a.intersect(&b)).unwrap();
       entry.clone().intersect(&joined_back)
   };
   ```
4. 不動点収束（`next == head`）後の脱出状態の計算：
   - 非無限ループの場合、ループ条件不成立時の `condition_exit` に、すべての `context.break_states` を交差（`intersect`）させる（要件 4.1）。
   - `while (true)` の場合、到達可能な `break_states` が存在すれば `FlowExit::Reachable(joined_breaks)`、存在しなければ `FlowExit::Unreachable` とする（要件 1.5, 4.1）。
5. ループ終了時、`self.loop_stack.pop()`。

#### 到達不能 match arm の状態隔離 (`check_guarded_match`)
`flow.rs:1022-1029` において静的に到達不能な arm を再検査する際、その内部の `break` / `continue` がループコンテキストを汚染しないよう状態長を隔離する：
```rust
            if !reached {
                let saved_breaks = self.loop_stack.last().map(|c| c.break_states.len());
                let saved_conts = self.loop_stack.last().map(|c| c.continue_states.len());
                self.state = entry.clone();
                self.frames = frames.clone();
                if let Some(guard) = &arm.guard {
                    self.check_match_guard(guard, observed)?;
                }
                self.check_selected_arm(&resolved.bindings, &arm.body, &mut check_arm)?;
                if let (Some(len), Some(ctx)) = (saved_breaks, self.loop_stack.last_mut()) {
                    ctx.break_states.truncate(len);
                }
                if let (Some(len), Some(ctx)) = (saved_conts, self.loop_stack.last_mut()) {
                    ctx.continue_states.truncate(len);
                }
            }
```

---

### 4. Return Analysis & AST Walkers (`src/semantic/returns.rs`, `src/semantic/evaluation.rs`, `src/semantic/references.rs`, `src/cnames.rs`)

すべての網羅的 `Statement` match 箇所に以下の通り新規アームを追加する：

1. **戻り値解析 (`src/semantic/returns.rs`)**:
   `statement_always_returns`（19〜43行目）：
   ```rust
   Statement::Let { .. }
   | Statement::PatternLet { .. }
   | Statement::TupleLet { .. }
   | Statement::TupleAssign { .. }
   | Statement::Defer { .. }
   | Statement::While { .. }
   | Statement::For { .. }
   | Statement::ForEach { .. }
   | Statement::Expression { .. }
   | Statement::Break { .. }       // 新規: 終端へ到達しないため戻り値解析上は false (要件 1.5, 6.2)
   | Statement::Continue { .. }    // 新規: false
   => false,
   ```
2. **参照安全性検査 (`src/semantic/references.rs`)**:
   `check_statement`（143〜195行目）：
   ```rust
   Statement::Break { .. } | Statement::Continue { .. } => {} // 新規: 式を持たないため検査なし
   ```
3. **式評価計画 (`src/semantic/evaluation.rs`)**:
   - `EvaluationPlanner::statement`（445〜535行目）：
     ```rust
     Statement::Break { .. } | Statement::Continue { .. } => false, // 新規: 一時変数要求なし
     ```
   - `walk_body::statement`（949〜1009行目）：
     ```rust
     Statement::Break { .. } | Statement::Continue { .. } => {} // 新規: 子式ノードなし
     ```
4. **C 識別子管理 (`src/cnames.rs`)**:
   - `collect_statement_expressions`（1386〜1455行目）：
     ```rust
     Statement::Break { .. } | Statement::Continue { .. } => {} // 新規
     ```
   - `collect_statement_declarations`（2116〜2210行目）：
     ```rust
     Statement::Break { .. } | Statement::Continue { .. } => {} // 新規
     ```
   - `collect_statement_pattern_binding_spans`（2315〜2386行目）：
     ```rust
     Statement::Break { .. } | Statement::Continue { .. } => {} // 新規
     ```
5. **Move 入力検査 (`src/semantic/moves/flow.rs`)**:
   - `check_statement_inputs`（345〜375行目）：
     ```rust
     Statement::Break { .. } | Statement::Continue { .. } => Some(()), // 新規
     ```
   - `statement_uses`（152〜226行目）：
     ```rust
     Statement::Break { .. } | Statement::Continue { .. } => {} // 新規
     ```

---

### 5. C Lowering & Control Transfer (`src/codegen.rs`, `src/codegen/range_foreach.rs`)

#### ループ制御ラベルの命名方針と正当化
`src/cnames.rs:96-97` には「生成器は割当て済みのこの名前群だけを使い、識別子を自分で組み立てません」という原則が存在する。
しかし、C言語規格（C11 §6.2.3）においてラベル名は通常識別子とは完全に独立した名前空間（label names）を持ち、関数スコープ（function scope）に属する。Cytlus には利用者定義のラベルが存在しないため、生成 C コード内のラベルはコンパイラが生成するループ脱出・再開ラベルのみである。
したがって、`CodeGenerator` が各関数（ジェネリクスインスタンスを含む）の出力開始時にカウンタ `next_loop_id: usize` を 0 にリセットし、`cytlus_break_<n>`, `cytlus_continue_<n>` をローカルに採番する。これを `cnames.rs:96-97` に対する文書化された正当な例外とする。`CNames` 構造体への余分なテーブル追加や、`NameRegistry`（`cnames.rs:23`）への不要な変更は行わない。

#### コード生成器におけるループスタック (`src/codegen.rs`)
`CodeGenerator`（294行目）に以下の構造体とスタックフィールドを新設する（新規）：
```rust
struct LoopControlContext {
    loop_entry_depth: usize,
    break_label: String,
    continue_label: String,
    break_used: bool,
    continue_used: bool,
}

pub struct CodeGenerator<'a> {
    // ... 既存フィールド ...
    loop_stack: Vec<LoopControlContext>, // 新規
    next_loop_id: usize,                // 新規 (関数開始ごとに 0 にリセット)
}
```
- **カウンタのリセット位置**:
  `src/codegen.rs:785-786` の `generate_function` において、`self.current_function = Some(func_id);` が設定される位置で `self.next_loop_id = 0;` を実行する（通常関数およびジェネリクスインスタンス関数のコード生成開始時に確実に 0 にリセットされる）。

#### `Statement::Break` および `Statement::Continue` の生成
`generate_statement`（972行目）のアーム：
```rust
    Statement::Break { .. } => {
        let (count, label) = {
            let context = self.loop_stack.last_mut().expect("break belongs to a loop");
            context.break_used = true;
            (self.defer_frames.len() - context.loop_entry_depth, context.break_label.clone())
        };
        // 脱出するブロックの defer を逆順展開 (要件 3.1)
        self.emit_defers(count);
        self.emit(&format!("goto {label};"));
    }
    Statement::Continue { .. } => {
        let (count, label) = {
            let context = self.loop_stack.last_mut().expect("continue belongs to a loop");
            context.continue_used = true;
            (self.defer_frames.len() - context.loop_entry_depth, context.continue_label.clone())
        };
        // ループ本体ブロックまでの defer を逆順展開 (要件 3.2)
        self.emit_defers(count);
        self.emit(&format!("goto {label};"));
    }
```

#### ブロック末尾の重複 defer 出力防止 (`emit_block_body`)
`emit_block_body`（854〜866行目）を改訂し、ブロック末尾が `Return`, `Break`, `Continue` のいずれかである場合は `emit_defers(1)` をスキップする：
```rust
    fn emit_block_body(&mut self, block: &BlockStatement) {
        self.defer_frames.push(DeferFrame::default());
        self.indent_level += 1;
        for stmt in &block.statements {
            self.generate_statement(stmt);
        }
        if !matches!(
            block.statements.last(),
            Some(Statement::Return { .. } | Statement::Break { .. } | Statement::Continue { .. })
        ) {
            self.emit_defers(1);
        }
        self.defer_frames.pop();
        self.indent_level -= 1;
    }
```

#### 各ループ構文におけるラベル配置と C コード生成形状

##### 1. `while` ループの C コード生成形状
```rust
    Statement::While { condition, body, .. } => {
        let loop_id = self.next_loop_id;
        self.next_loop_id += 1;
        let break_label = format!("cytlus_break_{loop_id}");
        let continue_label = format!("cytlus_continue_{loop_id}");
        
        self.loop_stack.push(LoopControlContext {
            loop_entry_depth: self.defer_frames.len(),
            break_label: break_label.clone(),
            continue_label: continue_label.clone(),
            break_used: false,
            continue_used: false,
        });

        self.emit_loop_start(Some(condition));
        self.emit_block_body(body);
        
        let context = self.loop_stack.pop().unwrap();
        if context.continue_used {
            // C11 §6.8.1: ラベル直後には文が必要なため空文 ; を付加
            self.emit(&format!("{continue_label}:;"));
        }
        self.emit("}");
        if context.break_used {
            self.emit(&format!("{break_label}:;"));
        }
    }
```

**[実機 C 出力 (probe_loops.cyt より採取した現行出力に intended shape を反映)]**:
```c
i32 test_while(i32 n) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;

    i32 sum = 0;
    i32 i = 0;
    while (1) {
        if (!(i < n)) {
            break;
        }
        if (i == 2) {
            goto cytlus_continue_0;
        }
        if (i > 4) {
            goto cytlus_break_0;
        }
        sum = (cytlus_temp0 = sum, cytlus_checked_add_i32(cytlus_temp0, i));
        i = (cytlus_temp1 = i, cytlus_checked_add_i32(cytlus_temp1, 1));
cytlus_continue_0:;
    }
cytlus_break_0:;
    return sum;
}
```

##### 2. C形式 `for` ループの C コード生成形状 (`src/codegen.rs:1101-1125`)
`cytlus_continue_N:;` を `update` 式文の直前に配置し、`cytlus_break_N:;` を外側ブロックの直後に配置する：
```rust
    Statement::For {
        initializer,
        condition,
        update,
        body,
        ..
    } => {
        self.emit("{");
        self.indent_level += 1;
        if let Some(initializer) = initializer {
            self.generate_statement(initializer);
        }
        let loop_id = self.next_loop_id;
        self.next_loop_id += 1;
        let break_label = format!("cytlus_break_{loop_id}");
        let continue_label = format!("cytlus_continue_{loop_id}");
        self.loop_stack.push(LoopControlContext {
            loop_entry_depth: self.defer_frames.len(),
            break_label: break_label.clone(),
            continue_label: continue_label.clone(),
            break_used: false,
            continue_used: false,
        });
        self.emit_loop_start(condition.as_ref());
        self.indent_level += 1;
        self.emit("{");
        self.emit_block_body(body);
        self.emit("}");
        let context = self.loop_stack.pop().expect("loop context present");
        if context.continue_used {
            self.emit(&format!("{continue_label}:;"));
        }
        if let Some(update) = update {
            self.generate_expression_statement(update);
        }
        self.indent_level -= 1;
        self.emit("}");
        if context.break_used {
            self.emit(&format!("{break_label}:;"));
        }
        self.indent_level -= 1;
        self.emit("}");
    }
```

**[intended shape]**:
```c
i32 test_for(i32 n) {
    i32 cytlus_temp2;
    i32 cytlus_temp3;

    i32 sum = 0;
    {
        i32 j = 0;
        while (1) {
            if (!(j < 5)) {
                break;
            }
            {
                if (j == 1) {
                    goto cytlus_continue_0;
                }
                sum = (cytlus_temp3 = sum, cytlus_checked_add_i32(cytlus_temp3, j));
            }
cytlus_continue_0:;
            j = (cytlus_temp2 = j, cytlus_checked_add_i32(cytlus_temp2, 1));
        }
    }
cytlus_break_0:;
    return sum;
}
```

##### 3. 範囲 `for-each` ループの C コード生成形状 (`src/codegen/range_foreach.rs:105-134`)
`cytlus_continue_N:;` をオーバーフローガード文の直前に配置し、`cytlus_break_N:;` をループ外側ブロックの直後に配置する：
```rust
        let loop_id = self.next_loop_id;
        self.next_loop_id += 1;
        let break_label = format!("cytlus_break_{loop_id}");
        let continue_label = format!("cytlus_continue_{loop_id}");
        self.loop_stack.push(LoopControlContext {
            loop_entry_depth: self.defer_frames.len(),
            break_label: break_label.clone(),
            continue_label: continue_label.clone(),
            break_used: false,
            continue_used: false,
        });
        self.emit(&format!("while ({condition}) {{"));
        self.indent_level += 1;
        self.emit(&format!("{binding} = {current};"));
        self.emit(&format!("(void){binding};"));
        self.emit("{");
        self.emit_block_body(body);
        self.emit("}");
        let context = self.loop_stack.pop().expect("loop context present");
        if context.continue_used {
            self.emit(&format!("{continue_label}:;"));
        }
        if signed {
            self.emit(&format!("if ({stride} > 0) {{"));
            self.indent_level += 1;
            self.emit(&format!("if ({current} > {max} - {stride}) {{ break; }}"));
            self.indent_level -= 1;
            self.emit("} else {");
            self.indent_level += 1;
            self.emit(&format!(
                "if ({current} < INT{bits}_MIN - {stride}) {{ break; }}"
            ));
            self.indent_level -= 1;
            self.emit("}");
        } else {
            self.emit(&format!("if ({current} > {max} - {stride}) {{ break; }}"));
        }
        self.emit(&format!(
            "{current} = ({})({current} + {stride});",
            crate::cnames::integer_name(&ty)
        ));
        self.indent_level -= 1;
        self.emit("}");
        if context.break_used {
            self.emit(&format!("{break_label}:;"));
        }
        self.indent_level -= 1;
        self.emit("}");
```

**[intended shape]**:
```c
i32 test_range_foreach(void) {
    i32 cytlus_temp4;
    i32 cytlus_temp6;
    i32 cytlus_temp7;
    i32 cytlus_temp8;
    i32 cytlus_temp9;

    i32 sum = 0;
    {
        cytlus_temp6 = 0;
        cytlus_temp7 = 10;
        cytlus_temp8 = (i32)1;
        while (cytlus_temp8 > 0 ? cytlus_temp6 < cytlus_temp7 : cytlus_temp6 > cytlus_temp7) {
            cytlus_temp9 = cytlus_temp6;
            (void)cytlus_temp9;
            {
                if (cytlus_temp9 == 4) {
                    goto cytlus_break_0;
                }
                if (cytlus_temp9 == 2) {
                    goto cytlus_continue_0;
                }
                sum = (cytlus_temp4 = sum, cytlus_checked_add_i32(cytlus_temp4, cytlus_temp9));
            }
cytlus_continue_0:;
            if (cytlus_temp8 > 0) {
                if (cytlus_temp6 > INT32_MAX - cytlus_temp8) { break; }
            } else {
                if (cytlus_temp6 < INT32_MIN - cytlus_temp8) { break; }
            }
            cytlus_temp6 = (i32)(cytlus_temp6 + cytlus_temp8);
        }
    }
cytlus_break_0:;
    return sum;
}
```

##### 4. 固定長配列 `for-each` ループの C コード生成形状 (`src/codegen/range_foreach.rs:34-50`)
`cytlus_continue_N:;` を C `for` 本体の末尾（`++index` の直前）に配置し、`cytlus_break_N:;` を外側ブロックの直後に配置する：
```rust
        let loop_id = self.next_loop_id;
        self.next_loop_id += 1;
        let break_label = format!("cytlus_break_{loop_id}");
        let continue_label = format!("cytlus_continue_{loop_id}");
        self.loop_stack.push(LoopControlContext {
            loop_entry_depth: self.defer_frames.len(),
            break_label: break_label.clone(),
            continue_label: continue_label.clone(),
            break_used: false,
            continue_used: false,
        });
        self.emit("{");
        self.indent_level += 1;
        self.emit(&format!("{snapshot} = {value};"));
        self.emit(&format!(
            "for ({index} = 0; {index} < {length}; ++{index}) {{"
        ));
        self.indent_level += 1;
        self.emit(&format!(
            "{binding} = {snapshot}.{}[{index}];",
            self.names.array_items()
        ));
        self.emit(&format!("(void){binding};"));
        self.emit_block_body(body);
        let context = self.loop_stack.pop().expect("loop context present");
        if context.continue_used {
            self.emit(&format!("{continue_label}:;"));
        }
        self.indent_level -= 1;
        self.emit("}");
        if context.break_used {
            self.emit(&format!("{break_label}:;"));
        }
        self.indent_level -= 1;
        self.emit("}");
```

**[intended shape]**:
```c
i32 test_array_foreach(void) {
    i32 cytlus_temp5;
    cytlus_array_i32_3 cytlus_temp10;
    u64 cytlus_temp11;
    i32 cytlus_temp12;

    i32 sum = 0;
    const cytlus_array_i32_3 arr = { { 10, 20, 30 } };
    {
        cytlus_temp10 = arr;
        for (cytlus_temp11 = 0; cytlus_temp11 < 3; ++cytlus_temp11) {
            cytlus_temp12 = cytlus_temp10.cytlus_items[cytlus_temp11];
            (void)cytlus_temp12;
            {
                if (cytlus_temp12 == 20) {
                    goto cytlus_continue_0;
                }
                sum = (cytlus_temp5 = sum, cytlus_checked_add_i32(cytlus_temp5, cytlus_temp12));
            }
cytlus_continue_0:;
        }
    }
cytlus_break_0:;
    return sum;
}
```

##### 5. `defer` との組み合わせにおける C コード生成形状
```cytlus
while (i < n) {
    defer sum = sum + 1;
    if (i == 2) {
        continue;
    }
    if (i > 4) {
        break;
    }
    i = i + 1;
}
```

**[intended shape]**:
```c
    while (1) {
        if (!(i < n)) {
            break;
        }
        if (i == 2) {
            sum = (cytlus_temp0 = sum, cytlus_checked_add_i32(cytlus_temp0, 1));
            goto cytlus_continue_0;
        }
        if (i > 4) {
            sum = (cytlus_temp0 = sum, cytlus_checked_add_i32(cytlus_temp0, 1));
            goto cytlus_break_0;
        }
        i = (cytlus_temp1 = i, cytlus_checked_add_i32(cytlus_temp1, 1));
        sum = (cytlus_temp0 = sum, cytlus_checked_add_i32(cytlus_temp0, 1));
cytlus_continue_0:;
    }
cytlus_break_0:;
```

---

## Data Models

### Logical Data Model
1. **構文モデル**:
   - `Statement::Break { token: Token }`: ループの中断指示。
   - `Statement::Continue { token: Token }`: ループ反復の継続指示。
2. **意味解析コンテキストモデル**:
   - `loop_depth: usize`: カレントのループ包含レベル。0 はループ外を示す。
3. **データフロー解析モデル**:
   - `LoopFlowContext`:
     - `frame_depth: usize`: ループ境界の defer フレーム深度。
     - `outer_bindings: usize`: ループ外スコープの束縛数。
     - `break_states: Vec<FlowState>`: 全 break 経路の変数可用性状態リスト。
     - `continue_states: Vec<FlowState>`: 全 continue 経路の変数可用性状態リスト。
4. **コード生成コンテキストモデル**:
   - `LoopControlContext`:
     - `loop_entry_depth: usize`: ループ突入時の defer フレーム数。
     - `break_label: String`: 脱出先 C ラベル（`cytlus_break_<n>`）。
     - `continue_label: String`: 再開先 C ラベル（`cytlus_continue_<n>`）。
     - `break_used: bool`: `break;` から参照されたかのフラグ。
     - `continue_used: bool`: `continue;` から参照されたかのフラグ。

---

## Error Handling

### Error Strategy
- 不正な構文（後続がセミコロンでない場合）は、構文解析フェーズで即時構文エラー（`ParseAbort::Unreported`）として検知し、宣言解析を中断して次のトップレベル宣言から再同期する。
- 文脈違反（ループ外使用、`defer` 内使用）は、意味解析フェーズで静的診断として `out.diagnostics` に記録し、後続文の解析を継続しつつ C コードの生成を抑止する（要件 5.4）。
- Move 違反（移動後使用、保護された値の移動、二重消費）は、データフロー解析フェーズのインプレース unwind および合流点検査で検知して診断を蓄積する。

### Error Categories and Diagnostic Messages
すべての診断文は、要求仕様および既存コンパイラ文面と厳密に完全一致（verbatim）させる：

| エラー種別 | 検出フェーズ | 厳密な診断メッセージ | 発生契機 |
|---|---|---|---|
| ループ外 break | 意味解析 | `` `break` outside of a loop `` | `out.loop_depth == 0` での `break;` |
| ループ外 continue | 意味解析 | `` `continue` outside of a loop `` | `out.loop_depth == 0` での `continue;` |
| defer 内 break | 意味解析 | `` `break` is not allowed inside `defer` `` | `!out.defer_names.references.is_empty()` での `break;`（内部ループ含む） |
| defer 内 continue | 意味解析 | `` `continue` is not allowed inside `defer` `` | `!out.defer_names.references.is_empty()` での `continue;`（内部ループ含む） |
| 不正構文 (後続不正) | 構文解析 | `` expected `;` after the expression statement, found `42` `` | `break 42;` 等（式文として解析され現行診断と完全一致） |
| 不正構文 (後続不正) | 構文解析 | `` expected `;` after the expression statement, found `1` `` | `continue 1;` 等（式文として解析され現行診断と完全一致） |
| 不正構文 (引用符) | 字句解析 | `unknown character \'` | `break 'a;` 等（字句解析器が拒否） |
| 名前位置 C 予約語 | 意味解析 | `` `break` is a C keyword and cannot be used as a ... name `` | `let break = 1;` 等（完全一致維持） |
| 名前位置 C 予約語 | 意味解析 | `` `continue` is a C keyword and cannot be used as a ... name `` | `let continue = 1;` 等（完全一致維持） |
| 移動後使用 | フロー解析 | `use of moved value` | break後合流点、continue後戻り辺、または二重消費での移動値使用 |
| defer 保護違反 | フロー解析 | `cannot move a value protected by defer` | 脱出経路上の defer が参照する値の事前移動 |

---

## Testing Strategy

### 1. 既存ピン留めテストの整合表 (Pinned Tests Continuity Table)

`TokenType` を追加せず文頭認識とするため、既存の予約語ピン留めテストはバイト単位でそのまま成功を維持する：

| 対象テスト | 現行診断 | 新仕様での診断 | 整合確認 |
|---|---|---|---|
| `let break = 1;` | `error: `break` is a C keyword and cannot be used as a variable name` | 現行とバイト完全一致 | `tests/cli.rs:698-752` のピン留め維持 |
| `let continue = 1;` | `error: `continue` is a C keyword and cannot be used as a variable name` | 現行とバイト完全一致 | 同上 |
| `tests/cli.rs:698-752` | C予約語位置の拒否 | 現行とバイト完全一致 | 変更なしでパス |

### 2. ユニットテスト (`tests/loop_control.rs`)
以下の独立したテストケース群を実装する：
1. **構文・文脈検証**:
   - トップレベル、関数直下、`if` 直下での `break;` / `continue;` の拒否（`` `break` outside of a loop ``）。
   - `defer break;`, `defer continue;` の拒否（`` `break` is not allowed inside `defer` ``）。
   - `defer { while (true) { break; } }` のように defer 内ループでの使用も拒否されることの検証。
   - `break 42;` や `continue 1;` が式文として解析され、式文終端のセミコロン検査により単一の構文エラーとして拒否されることの検証（現行診断と完全一致、要件 5.3）。
   - 文脈エラー後も後続の文が解析されることの検証（要件 5.4）。
2. **制御フロー & defer 実行順序**:
   - `while`, C形式 `for`, 範囲 `for-each`, 配列 `for-each` における `break` 脱出。
   - 各種ループにおける `continue` スキップと更新式評価。
   - ループ内に複数のブロックと defer がある場合の LIFO 順実行（内側ブロック defer -> 本体 defer -> ループ脱出/更新式）。
   - ネストループにおける内側ループのみの脱出・継続。
   - ループ内 `match` 文 arm 内の `break` / `continue` によるループ脱出・継続。
   - ブロック末尾が `break;` / `continue;` の場合に重複した dead defer が出力されないことの検証。
3. **Move データフロー検証**:
   - ループ内で move された変数が `break` 脱出後の外側スコープで再使用された場合の `use of moved value` 検出。
   - ループ内で move された変数が `continue` 後の次反復で再使用された場合の `use of moved value` 検出。
   - `break` / `continue` 脱出経路上で実行される defer が、直前に move された変数を使用している場合の `use of moved value` または `cannot move a value protected by defer` 検出。
   - **二重消費防止テスト**: `while (true) { defer eat(h); break; } eat(h);` がインプレース unwind により確実に `use of moved value` として拒否されることの検証。
   - `match` の静的到達不能 arm 内の `break` / `continue` が外側のループ状態に影響を与えないことの検証。

### 3. E2Eテストおよび警告検証 (`tests/e2e/run_e2e.ps1`)
- `tests/e2e/run_e2e.ps1`（177〜187行目）のコンパイル引数に `"-Werror=unused-label"` を追加。既存テストの出力にはラベルが一切含まれないため既存139ケースの破壊はゼロであり、本仕様で導入されるラベルが万が一未使用のまま出力された場合は E2E で確実に検知・拒否される。
- 既存の `run_e2e.ps1` 引数は全ケース共通であり、`-Wall -Wextra` を無差別に付加すると既存49ケースが未使用変数等（例: `26_overflow_add_i32_trap_direct`）で失敗するため、E2E共通引数は変更せず `-Werror=unused-label` のみを追加する。
- 一方、新設する統合テスト `tests/loop_control.rs` において、`loop-control` 関連の生成 C コードをコンパイルする際にテスト単位で `-Wall -Wextra -Werror` を明示指定し、`-pedantic-errors` と合わせて警告・エラーゼロであることを厳格に検証する。

### 4. 互換性完全一致検証 (`tests/loop_control/compat.ps1`)
- `tests/let_patterns/compat.ps1` および `tests/let_patterns/compat/inventory.json` をベースとして `tests/loop_control/compat.ps1` と `tests/loop_control/compat/inventory.json` を作成。
- 開始版コミット（`b4c02c5`、spec/let-patterns の先端でコンパイラのコードが同一）を `$startCommit` として設定。
- リポジトリ内の全 `.cyt` ファイルおよび埋め込みテストケースを対象に、`hosted` および `freestanding` の両プロファイルで実行し、生成 C コードおよび診断結果がバイト単位で完全に一致することを自動検証する。

### 5. 仕様書コード例の検証 (`tests/loop_control/docs.py`)
- `tests/let_patterns/docs.py` をベースとして `tests/loop_control/docs.py` を作成。
- `docs/LANGUAGE_SPEC.md` の反復制御節に記載されたコード例を抽出し、コンパイル・実行して正常終了（終了コード一致）することを自動検証する。

---

## Supporting References

- 言語仕様書: `docs/LANGUAGE_SPEC.md`
- ステアリング文書: `.kiro/steering/ownership-review.md` (`OWN-DEFER`, `OWN-DEFER-MOVE`)
- 関連仕様書: `.kiro/specs/loop-control/requirements.md`
- 既存テスト・スクリプト: `tests/e2e/run_e2e.ps1`, `tests/let_patterns/compat.ps1`, `tests/cli.rs`
