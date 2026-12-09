# RED証拠の記録（タスク2.1・4.2・4.3）

実装担当の報告（`RED_PHASE_OUTPUT`）に残っていた失敗出力を、ここへ転記する。3件とも実装の前に採った出力ではなく、実装後に変更の一部を一時的に戻して再現したものである。どの場合も、戻した変更は元に戻し、同じテストが成功することを確認している。

## タスク2.1（計画型と32 helperの生成）

- 取り方: 実装後に `src/codegen/bitwise.rs` を一時的に退避し、`cargo test --all-targets bitwise` を実行した。
- 出力: `error[E0583]: file not found for module `bitwise``（`src/codegen.rs:2`）。`could not compile `cyan` (lib) due to 1 previous error`、`(lib test)` も同じ。
- 限界: コンパイル段階の失敗で、assertionの失敗ではない。レビューで指摘され、以降のタスクではassertion段階のREDを求める規則を Implementation Notes に加えた。判別力は別途、負の対照2件（Cの `~` への置換、u64変換の除去）が本文一致・構造検査で失敗することで示した。

## タスク4.2（二項 `&`・`|`・`^` の構文と型検査）

- 取り方: 実装したファイルを一時的に実装前の状態へ戻し、テストを実行した。
- 出力:
  1. 構文: `cargo test --lib parser::tests::bitwise_binary_precedence_relations`（parser.rsを戻した状態）→ panic `unexpected diagnostics: [Diagnostic { message: "expected `;` after the let statement, found `&`", ... }]`（`src/parser.rs:1600`）。
  2. 型検査: `cargo test --lib semantic::typing::tests::bitwise`（typing.rsだけHEADへ戻した状態）→ 4件が `internal error: entered unreachable code: the parser produces no infix operator `&``（`typing.rs:1166`）でpanic。
  3. CLI受理: `cargo test --test type_diagnostics bitwise_binary_expressions_are_accepted_and_emit_c`（parser.rsを戻した状態）→ `error: expected `;` after the let statement, found `&``、終了コードが非0でFAILED。
  4. 生成形: `cargo test --test bitwise_checks`（parser.rsを戻した状態）→ 3件すべて `CompileFailure { ... "expected `;` after the return value, found `&`" ... }` でFAILED。
- 復元後、同じテストはすべて成功した。

## タスク4.3（前置 `~` の構文と型検査）

- 取り方: 実装後に `src/parser.rs` の前置分岐から `TokenType::BitNot` を一時的に外し、`TokenType::Bang | TokenType::Minus` だけに戻した。
- 出力: `cargo test --all-targets` で lib 13件（parser 3件、semantic::typing 10件）がassertionで失敗（`src/parser.rs:1659` または `src/semantic/typing.rs:2200`）。`cargo test --test bitwise_checks` で3件、`cargo test --test type_diagnostics bitwise` で1件が、`expected an expression, found `~`` の診断による失敗。
- 限界: 実装担当が「厳密な先書きのREDではない」と明記している。構文分岐を外したREDでは型検査の分岐の正しさは示せないため、レビューで変異テストを追加した。変異A（PendingIntを早期に確定する）、変異B（`eval_integer_const` に `~` を加える）、変異C（Unit専用の分岐を戻す）、変異D（既知型を期待型で上書きする）の4種は、いずれも対応するテストで検出された。
