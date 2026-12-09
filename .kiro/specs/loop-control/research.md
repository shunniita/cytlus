# Research & Design Decisions: loop-control

## Summary

本調査は、Cytlus コンパイラ (`cytlusc`) においてラベルなし `break;` 文および `continue;` 文を安全に導入するための技術的設計根拠を確立することを目的とする。
機能種別は既存コンパイラパイプライン（構文解析・意味解析・データフロー解析・Cコード生成）への統合的拡張（Extension）であり、`rules/design-discovery-light.md` に基づく Integration-focused Light Discovery を実施した。外部レビュアーによる指摘（VERDICT FAIL: 11項目）を検証し、全項目をコード根拠に基づき改訂した。

実コードの精読、`cytlusc.exe`（probeファイル）による実機 C 出力および字句・構文エラーの採取、ならびに既存の設計指針（`.kiro/steering/ownership-review.md` `OWN-DEFER` 等）との整合性検証を通じて、以下の主要な設計判断を確定した：

1. **Move フロー解析におけるインプレース defer 巻き戻しと二重消費防止**
   `src/semantic/moves/flow.rs` において、`Statement::Break` / `Statement::Continue` 時に `self.unwind(target_depth)?` をインプレースで実行し、`Return`（`flow.rs:876-881`）と同様に脱出経路上の defer を実際に評価して move 状態を前進させる。これにより、`while (true) { defer eat(h); break; } eat(h);` のような二重消費（double consume）を確実に「移動後使用（use of moved value）」として検知する。また、`self` メソッド呼び出しをまたいで `loop_stack.last_mut()` の参照を保持しない構造とし、呼び出し元（`if`, `match`, `loop`）が `self.frames` を正しく復元する既存機構と整合させる。
2. **トークン・字句解析器を変更せず文頭での文脈認識（要件 6.1 完全維持）**
   `src/token.rs` に新規 `TokenType` を追加せず、`src/lexer.rs` も一切変更しない。`"break"` および `"continue"` は既存どおり `TokenType::Ident` として字句解析し、`src/parser.rs` の `parse_statement`（904〜915行目）および `parse_defer_statement`（962〜985行目）の文頭位置において、直後がセミコロンである場合（`&& self.peek_token_is(&TokenType::Semicolon)`）のみ構文制御文として認識する。直後がセミコロンでない文（`break 42;`, `break = 1;`, `break.x = 1;`, `break[0] = 1;`, `break(1);` 等）は式文へフォールスルーし、現行のエラーメッセージ（`expected ';' after the expression statement, found '42'`, 未定義変数等）がバイト単位でそのまま出力される。これにより、変数名・関数名・フィールド名等のあらゆる識別子位置において、現行の C 予約語診断（`tests/cli.rs:698-752` 等）がバイト単位で完全に維持され、要件 6.1 の例外規定文章自体が不要となる。
3. **C コード生成における制御移行：関数ローカル番号付けラベルへの `goto` 方式**
   C言語規格（C11 §6.2.3）においてラベルは文脈固有の名前空間と関数スコープを持つ。Cytlus には利用者定義ラベルが存在せず、生成 C 内のラベルはコンパイラ生成のループ制御ラベルのみであるため、`CodeGenerator` が関数ごと（`generate_function` において `self.current_function = Some(func_id);` を設定する `src/codegen.rs:785-786`）にリセットされるカウンタを用いて `cytlus_break_<n>` / `cytlus_continue_<n>` を生成する（`src/cnames.rs:96-97` の「生成器は識別子を組み立てない」原則に対する文書化された正当な例外）。実際に参照された場合のみラベルを出力し、C11 §6.8.1（ラベル直後には文が必要）に従って空文 `;` を付加することで、`-pedantic-errors` 下で構文的に正しく、`-Werror=unused-label` 下でも警告を出さず、未使用時には既存 C 出力とバイト完全一致する。

## Research Log

### 1. 字句・構文解析と要件 6.1 の完全維持（TokenType を追加しない決定）
- **対象ファイル**: `src/token.rs`, `src/lexer.rs`, `src/parser.rs`, `src/creserved.rs`, `src/semantic.rs`, `tests/cli.rs`
- **現行挙動の確認**:
  - `src/token.rs` の `lookup_ident`（243行目）には `"break"`, `"continue"` は含まれず、`TokenType::Ident` として返される。
  - C予約語表 `src/creserved.rs`（277行目 `break`, 281行目 `continue`）に登録されているため、識別子位置（例: `let break = 1;`）に置かれた場合は意味解析 `src/semantic.rs`（1426行目 `report_rejected_name`）で `error: `break` is a C keyword and cannot be used as a variable name` と診断される（`tests/cli.rs:698-752` の `cli_rejected_positions` でピン留め検証されている）。
  - 現行コンパイラで `break;` を文として書いた場合、式文 `Statement::Expression` として解析され、意味解析で `error: undefined variable `break`` と診断される（probe実測確認済み）。
- **方式比較と決定**:
  - **初版案（TokenType 追加）の問題点**: `src/token.rs` に `TokenType::Break` を追加すると、`let break = 1;` がパーサー段階で `expected a variable name after `let`, found `break`` に変わり、既存テスト（`tests/cli.rs` 等）の診断文が変わる。要件 6.1 に例外規定はあるものの、既存の固定ピンを壊すリスクがある。
  - **改訂決定**: `src/token.rs` および `src/lexer.rs` には一切手を加えない。`"break"` / `"continue"` は `TokenType::Ident` のまま維持する。
  - `src/parser.rs` の `parse_statement`（904行目）および `parse_defer_statement`（962行目）において、`TokenType::Ident(ref name) if (name == "break" || name == "continue") && self.peek_token_is(&TokenType::Semicolon)` のように、**直後のトークンがセミコロンである場合のみ** `parse_break_statement` / `parse_continue_statement` を呼び出す。
  - `parse_break_statement` / `parse_continue_statement` は `self.expect_peek(TokenType::Semicolon, ...)` でセミコロンを消費し、`Statement::Break` / `Statement::Continue` を生成する。
  - **セミコロンが後続しない文頭識別子のフォールスルー**:
    - `break 42;`, `break x;`, `break = 1;`, `break.x = 1;`, `break[0] = 1;`, `break(1);` など、直後がセミコロンでない場合はこのアームに一致せず、後続の `parse_block_expression_statement()` へフォールスルーする。
    - `break 42;` や `break x;` の場合、式文解析 `parse_expression_statement` のセミコロン検査により、直後のトークン位置で `error: expected ';' after the expression statement, found '42'` / `found 'x'` が報告される（現行コンパイラの出力とバイト単位で完全一致し、要件 5.3 の単一構文診断を満たす）。
    - `break = 1;` や `break(1);` の場合、代入式・関数呼び出し式として解析された後、意味解析で `error: undefined variable 'break'` / `error: undefined function 'break'` が報告される（現行と完全一致）。
    - `break 'a;` の場合、字句解析器が `'` を無効文字として `LexErrorKind::InvalidCharacter`（`error: unknown character \'`）を報告し、パーサー同期に入る。
  - **効果**: 意味が変わるのは `break;` および `continue;` のみであり（現行の「undefined variable」からループ制御文への移行）、他の文や変数名・関数名・フィールド名位置（`let break = 1;` 等）では、従来どおりのエラー（`is a C keyword and cannot be used as a variable name` や式文構文エラー等）がバイト単位で完全に出力される。要件 6.1 の例外規定文（「診断文は変わってよい」）自体を利用しない、より厳格な完全互換性を達成する。

### 2. 構文解析のエラー回復と要件 5.4 の正確な位置づけ
- **対象ファイル**: `src/parser.rs`, `src/semantic.rs`
- **現行挙動の確認**:
  - `src/parser.rs` の `parse_block_contents`（861行目）では `statements.push(self.parse_statement()?);` となっており、文の解析で構文エラー（`ParseAbort::Unreported`）が発生すると即座に `Err` を返してブロックの解析を中断する。
  - 中断されたエラーは `parse_program`（240行目）で記録され、`self.synchronize()`（305行目）によって次のトップレベル宣言（`fn`, `struct`, `enum`, `extern`, `import`, `#`）までトークンを読み飛ばして回復する。すなわち、**ブロック内の次の一文への構文回復機構は存在しない**。
  - 一方、意味解析 `src/semantic.rs` の `analyze_statements`（3574行目）では、ある文で意味規則違反（例: ループ外の `break` や `defer` 内の `break`）が検出されて `out.diagnostics.push(...)` されても、ループは中断せずブロック内の後続の文の解析を継続する。
- **設計の修正**:
  - 要件 5.4（「不正な文脈の `break` または `continue` を診断した後も、後続する独立した文の解析と診断を継続する」）は、パーサーの構文エラーではなく、**意味解析フェーズにおける文脈エラー（ループ外、defer内）に対する規定**であると位置づける。
  - 構文エラー（`break 42;` 等）は、現行コンパイラの標準規則どおり当該トップレベル関数全体の構文解析を中断し、次のトップレベル宣言から再同期する。

### 3. `defer break;` の構文解析と defer 内ループの禁止決定
- **対象ファイル**: `src/parser.rs`, `src/semantic.rs`, `src/codegen.rs`
- **現行挙動の確認**:
  - `src/parser.rs` の `parse_defer_statement`（962〜985行目）は、`{` であればブロック、`if` であれば `if` 文、`match` であれば `match` 文を解析し、それ以外を `parse_expression_statement` へ渡している。
  - そのため、そのままでは `defer break;` は式文解析に送られ、式として解釈できずに `expected an expression, `if`, or block after `defer`, found `break`` と構文エラーになってしまう。
- **設計判断**:
  - `parse_defer_statement` の match 式に以下を追加する：
    ```rust
    TokenType::Ident(ref name)
        if name == "break" && self.peek_token_is(&TokenType::Semicolon) => {
        DeferBody::Statement(Box::new(self.parse_break_statement()?))
    }
    TokenType::Ident(ref name)
        if name == "continue" && self.peek_token_is(&TokenType::Semicolon) => {
        DeferBody::Statement(Box::new(self.parse_continue_statement()?))
    }
    ```
    これにより、`defer break;` および `defer continue;` は構文的に `Statement::Defer { body: DeferBody::Statement(Statement::Break { .. }) }` として受理され、意味解析（`src/semantic.rs`）へ渡される。
  - 意味解析では、`analyze_defer`（3489行目）によって `out.defer_names.references` にフレームが積まれているため、`!out.defer_names.references.is_empty()` により要件 3.4 の診断（`` `break` is not allowed inside `defer` ``）が正確に出力される。
- **defer 内にネストしたループにおける break/continue の禁止決定**:
  - `src/codegen.rs`（868〜899行目）では、defer 本体は `render_defer` で一度 C コード文字列行として描画（`RenderedDefer`）され、ブロック脱出点や `return`、`break`、`continue` の各脱出点において `emit_defers` により複数箇所へそのまま複製出力される。
  - もし defer の内部にあるループ（例: `defer { while (cond) { break; } }`）で `break` や `continue` を許可すると、そのループのラベル（`cytlus_break_N:`）が defer の複製回数分だけ同一 C 関数内に出力され、**C コンパイラでラベル重複エラー（`error: duplicate label`）となる**。
  - したがって、**`defer` の本体内部（内部にネストしたループを含む）における `break` および `continue` は一切禁止**とし、一貫して要件 3.4 の診断（`` `break` is not allowed inside `defer` `` / `` `continue` is not allowed inside `defer` ``）を出力して拒否する。

### 4. C コード生成におけるラベル命名規則と例外規定の正当化
- **対象ファイル**: `src/cnames.rs`, `src/codegen.rs`, `tests/e2e/run_e2e.ps1`
- **現行挙動の確認**:
  - 識別子管理構造体は `NameRegistry`（`src/cnames.rs:23`）であり、`CNames::build`（183行目）のローカル変数としてのみ存在し、`CNames` 構造体（152行目）には保持されない。
  - `src/cnames.rs:96-97` には「生成器は割当て済みのこの名前群だけを使い、識別子を自分で組み立てません」という原則が規定されている。
  - しかし、C言語規格（C11 §6.2.3）において、ラベル名は通常識別子（変数・関数名）やタグ（構造体・列挙型名）とは独立した「label names (disambiguated by the syntax of the label declaration and use)」名前空間を持ち、関数スコープ（function scope）を持つ。
  - Cytlus には利用者定義のラベル構文や `goto` 文は存在しないため、生成 C コードの関数内に現れるラベルはコンパイラが生成するループ脱出・再開ラベルのみである。
- **設計判断**:
  - `cnames.rs:96-97` に対する文書化された正当な例外として、ループ制御ラベルの生成は `CodeGenerator` が関数単位で直接行う。
  - `CodeGenerator` に関数単位のカウンタ `next_loop_id: usize` を持たせ、関数定義（通常関数およびジェネリクスインスタンス関数）の出力開始時（`src/codegen.rs:785-786` の `generate_function` において `self.current_function = Some(func_id);` が設定される位置）で必ず `self.next_loop_id = 0` にリセットする。
  - ラベル名は `cytlus_break_<n>`, `cytlus_continue_<n>` とする。
  - `CNames` に余分な `LoopControlLabels` テーブルを保持させず、`NameRegistry` の `taken` 集合（HashSet）やカウンタへの影響も一切生じさせない。

### 5. C ラベル構文規則と警告制御（C11 §6.8.1 と run_e2e.ps1 の実態）
- **対象ファイル**: `src/codegen.rs`, `tests/e2e/run_e2e.ps1`
- **現行挙動の確認**:
  - `tests/e2e/run_e2e.ps1`（177〜187行目）のコンパイル引数は以下の通りである：
    ```powershell
    $compilerArguments = @(
        $cFile,
        "-o", $exeFile,
        "-std=$Std",
        "-$Opt",
        "-pedantic-errors",
        "-Werror=implicit-function-declaration",
        "-Werror=unused-function",
        "-Werror=parentheses"
    )
    ```
    引数は全139ケース共通であり、`-Wall` や `-Wextra` は含まれていない。ここに無差別に `-Wall -Wextra -Werror` を付加すると、既存49ケースが未使用変数等（例: `26_overflow_add_i32_trap_direct`）でコンパイル失敗する。
  - C11規格（§6.8.1）では「A label shall be followed by a statement.」と規定されており、複合文（ブロック）の末尾直前（`}` の直前）にラベルを置く場合、直後に文（空文 `;` を含む）が存在しなければ構文エラー（`-pedantic-errors` で拒否）となる。
- **設計判断**:
  - ラベル直後の `;`（例: `cytlus_continue_0:;`）は、警告抑止のためではなく、**C11 規格の構文要件（ラベル直後に文が必要）を満たすための必須の空文**として位置づける。
  - 一方で、ラベルを「参照された場合のみ出力する」制御（`break_used`, `continue_used`）は、以下の2つの理由から必須である：
    1. **要件 6.1**: `break` / `continue` を使わない既存プログラムにおいて、余分なラベルを出力せず、生成 C コードをバイト単位で完全一致させるため。
    2. `-Werror=unused-label` 下で、未使用ラベルによるコンパイルエラーを確実に防止するため。
  - **E2Eフラグ方針**:
    - `tests/e2e/run_e2e.ps1` の共通引数には `"-Werror=unused-label"` のみを追加する。既存139ケースの C 出力にはラベルが一切含まれないため既存ケースの破壊はゼロであり、本機能で万が一未使用ラベルが出力された場合は確実に検知できる。
    - `-Wall -Wextra -Werror` は `run_e2e.ps1` の共通引数には含めず、新設する統合テスト `tests/loop_control.rs` において、`loop-control` 関連のテストケース単位で個別引数として付加して警告・エラーゼロを厳格検証する。

### 6. ブロック末尾の重複 defer 出力防止 (`emit_block_body`)
- **対象ファイル**: `src/codegen.rs`
- **現行挙動の確認**:
  - `src/codegen.rs` の `emit_block_body`（854〜866行目）:
    ```rust
    fn emit_block_body(&mut self, block: &BlockStatement) {
        self.defer_frames.push(DeferFrame::default());
        self.indent_level += 1;
        for stmt in &block.statements {
            self.generate_statement(stmt);
        }
        // 最後の`return`がこのframeのdeferを貼り終えているので、到達しない終わりへは重ねない。
        if !matches!(block.statements.last(), Some(Statement::Return { .. })) {
            self.emit_defers(1);
        }
        self.defer_frames.pop();
        self.indent_level -= 1;
    }
    ```
  - ブロックの最後の文が `Return` の場合のみ `emit_defers(1)` をスキップしている。
- **設計判断**:
  - `generate_statement` において `Break` / `Continue` は `goto` の直前に当該ブロックを含む必要な defer をすべて展開する。
  - したがって、ブロックの最後の文が `Break` または `Continue` である場合にも、直後の `emit_defers(1)` をスキップしなければ、到達不能な重複 defer（dead code）が `goto` の後ろに出力されてしまう。
  - 条件を以下のように改訂する：
    ```rust
    if !matches!(
        block.statements.last(),
        Some(Statement::Return { .. } | Statement::Break { .. } | Statement::Continue { .. })
    ) {
        self.emit_defers(1);
    }
    ```

### 7. Move フロー解析のインプレース unwind と二重消費防止
- **対象ファイル**: `src/semantic/moves/flow.rs`
- **現行挙動の確認**:
  - `MoveFlow`（676行目）は `Clone` ではない。`unwind(depth)`（774〜790行目）は、スタック上の defer を実際に実行して `self.state` を前進させる。
  - `Statement::Return`（876〜881行目）では以下のようにインプレースで unwind している：
    ```rust
    Statement::Return { return_value, .. } => {
        if let Some(value) = return_value {
            self.check_expression(value, UseMode::Value)?;
        }
        self.unwind(0)?;
        return Some(FlowExit::Unreachable);
    }
    ```
  - `unwind` 後はその文以降のコードは到達不能（`FlowExit::Unreachable`）となるため、呼び出し元の分岐ブロック（`if`, `match`, `loop`）が保存しておいた `frames` を復元する。
- **設計判断**:
  - `Statement::Break` / `Statement::Continue` でも、`Return` と同様にインプレースで `self.unwind(target_depth)?` を実行する。
  - `self.loop_stack.last()` から `(target_depth, outer_bindings)` をイミュータブルに取得した上で `self.unwind` を呼び出す（`self` メソッドをまたいで `loop_stack` のミュータブル参照を保持しない）。
  - `unwind` に成功して `FlowExit::Reachable(mut state)` が返された場合、`state.bindings.truncate(outer_bindings)` を行い、`self.loop_stack.last_mut()` の `break_states` または `continue_states` に保存する。`Unreachable` の場合は何も記録しない。
  - **二重消費防止の保証**:
    `while (true) { defer eat(h); break; } eat(h);` の場合、`break;` のインプレース unwind により defer 内の `eat(h)` が評価され、`h` が消費（moved）状態となった `state` が `break_states` に記録される。ループ直後の合流点にはこの `state` が反映されるため、ループ後の `eat(h)` は「移動後使用（use of moved value）」として確実に拒否される。これをテストスイートに追加する。
  - **MoveFlow の構造体初期化**:
    `MoveFlow` は `src/semantic/moves/flow.rs:302`（通常フロー解析開始時）および `flow.rs:1477`（ユニットテスト `rejects_branch_reinit_on_conflicted_root`、1484行目付近）でリテラル構築されている。双方の初期化に `loop_stack: Vec::new()` を追加する。

### 8. `check_guarded_match` における到達不能 arm の状態隔離
- **対象ファイル**: `src/semantic/moves/flow.rs`
- **現行挙動の確認**:
  - `flow.rs:1022-1029` では、静的に到達不能な arm（`!reached`）について、内部のセマンティクスエラーを検出するために `entry` 状態から再検査を行っている：
    ```rust
    if !reached {
        self.state = entry.clone();
        self.frames = frames.clone();
        if let Some(guard) = &arm.guard {
            self.check_match_guard(guard, observed)?;
        }
        self.check_selected_arm(&resolved.bindings, &arm.body, &mut check_arm)?;
    }
    ```
  - もしこの到達不能な arm の中に `break;` や `continue;` が含まれていた場合、そのままでは外側の `LoopFlowContext` の `break_states` や `continue_states` に偽の脱出状態がプッシュされてしまう。
- **設計判断**:
  - `if !reached` ブロックの前後で、アクティブなループコンテキストの `break_states.len()` および `continue_states.len()` を保存し、検査終了後に `truncate` して元に戻す。これにより、到達不能な arm からの偽の状態混入を完全に防止する。

### 9. 要件 6.4 成果物および検証コーパスの拡充
- **対象ファイル**: `docs/LANGUAGE_SPEC.md`, `tests/loop_control/docs.py`, `.kiro/steering/ownership-review.md`, `tests/loop_control/compat.ps1`, `tests/loop_control/compat/inventory.json`
- **設計判断**:
  - `docs/LANGUAGE_SPEC.md`（~906行目「break/continueは未対応」、~1099行目「未対応構文」）から未対応の記述を削除し、反復制御文節を新設。
  - `tests/loop_control/docs.py` を新設し、仕様書内のコード例を自動抽出・コンパイル・実行して検証可能にする（`tests/let_patterns/docs.py` 踏襲）。
  - `.kiro/steering/ownership-review.md`（32行目「breakとcontinueは未対応」、131行目「break・continueが入ったら抜けるblockのdeferを実行」、134行目「gotoによる共通の後始末への変換」）の記述を更新・解決済みに変更。
  - 互換性テストは `tests/let_patterns/compat.ps1` と `tests/let_patterns/compat/inventory.json` に従い、`tests/e2e/` だけでなくリポジトリ内の全 `.cyt` ファイル（埋め込みソースを含む）を対象に、`hosted` および `freestanding` の両プロファイルで完全一致を検証する。

## Architecture Pattern Evaluation

| 評価軸 | 案 (a): 直接 C break/continue + 更新式複製 | 案 (b): C11 ラベルへの goto 方式 (採用) |
|---|---|---|
| **C形式 for / 範囲 for-each の更新式** | `continue` ごとに更新式・オーバーフロー判定を複製 | ラベル配置により1箇所の更新式へ合流（複製ゼロ） |
| **ループ内 `match` との干渉** | 将来 `match` を C `switch` 化した際に誤脱出するリスク大 | ループ固有のラベルへ脱出するため `switch` と完全直交 |
| **`defer` 実行との整合性** | 更新式と defer 実行の順序制御が複雑化 | defer 出力後にラベルへジャンプするため自明に順序保証 |
| **既存プログラムとのバイト完全一致** | 達成可能 | 未使用時はラベルを出力しないためバイト完全一致 |
| **C コンパイラ警告 (`-Wunused-label`)** | ラベルがないため警告なし | 使用時のみ出力 + 空文 `;` 付加で警告ゼロ |

## Design Decisions

### Decision: C-01 ループ制御のための関数ローカル `goto` ラベル方式
- **Context**: Cytlus の C形式 `for` および範囲 `for-each` は、C言語の `for` ではなく、補助変数・条件判定 `break;`・ループ末尾の更新式・オーバーフロー検査を含む複合ブロックとして展開されている。
- **Decision**: `CodeGenerator` が関数ごと（`src/codegen.rs:785-786` の `generate_function` で `self.current_function = Some(func_id);` が設定される位置）にカウンタ `self.next_loop_id = 0` をリセットし、`cytlus_break_<n>` および `cytlus_continue_<n>` を生成して `goto` 文で制御移行を行う。
- **Rationale**: C11 §6.2.3 によりラベルは関数スコープの独立名前空間を持ち、Cytlus に利用者ラベルが存在しないため名前衝突が起きない。`cnames.rs:96-97` に対する正当な例外として扱い、`CNames` を汚染しない。
- **Consequences**: 各関数（ジェネリクスインスタンスを含む）の出力開始時にカウンタを確実にリセットする必要がある。

### Decision: C-02 構文解析での文脈非依存キーワード認識（TokenType を追加しない）
- **Context**: `TokenType` を追加すると、変数名位置に置かれた `break` / `continue` の診断文が変わり、既存テストの固定ピンを壊すリスクがある。
- **Decision**: `TokenType` および `src/lexer.rs` は一切変更せず、`parse_statement` および `parse_defer_statement` の文頭において直後がセミコロンである場合（`&& self.peek_token_is(&TokenType::Semicolon)`）でのみ `Ident("break")` / `Ident("continue")` を構文制御文として認識する。
- **Rationale**: 直後がセミコロンでない文（`break 42;`, `break = 1;` 等）は式文へフォールスルーし、名前位置の C 予約語診断（`tests/cli.rs` 等）や既存の式文エラーがバイト単位で完全に維持され、要件 6.1 の例外規定自体が不要となるため。
- **Consequences**: `break;` / `continue;` のみが文頭制御文として認識され、`break 42;` や `break x;` は現行どおり式文のセミコロン構文エラーとして単一診断される。

### Decision: C-03 Move フロー解析におけるインプレース unwind と二重消費防止
- **Context**: `break` / `continue` で脱出する際、経路上で実行される defer が消費する move 変数の状態を反映しないと、ループ後の再消費を許してしまう。
- **Decision**: `Return` と同様に `self.unwind(target_depth)?` をインプレースで呼び出し、前進した `state` をループコンテキストに記録する。
- **Rationale**: `MoveFlow` は `Clone` ではなく、呼び出し元が `frames` を復元するため、インプレース unwind が最も正確かつ確実なデータフロー追跡となる。
- **Consequences**: 不動点反復の各ループでコンテキスト内の状態ベクタを適切にリセットし、到達不能 match arm からの偽の流入を隔離する必要がある。

## Risks & Mitigations

1. **リスク**: `-Wunused-label` または `-pedantic-errors` による C コンパイル失敗。
   - **対策**: 各ループのコード生成時に `break_used`, `continue_used` フラグを保持し、実際に `goto` が出力された場合のみラベルを出力する。また、C11 §6.8.1 に従いラベル直後に必ず空文 `;` を出力する。
2. **リスク**: `break` / `continue` を使わない既存プログラムの生成 C コードの予期せぬ変化。
   - **対策**: `break` / `continue` がないループではラベル出力も `goto` 出力も一切行わず、名前レジストリやトークン定義も変更しないため、既存全テストのバイト完全一致が保証される。
3. **リスク**: 到達不能な match arm からの break 状態混入。
   - **対策**: `check_guarded_match` の `!reached` アーム検査前後でループコンテキストの状態ベクタ長を保存・復元する。

## References

- 言語仕様: `docs/LANGUAGE_SPEC.md`
- ステアリング文書: `.kiro/steering/ownership-review.md` (`OWN-DEFER`, `OWN-DEFER-MOVE`)
- 関連要件: `.kiro/specs/loop-control/requirements.md`
- 既存テスト・スクリプト: `tests/e2e/run_e2e.ps1`, `tests/let_patterns/compat.ps1`, `tests/cli.rs`
