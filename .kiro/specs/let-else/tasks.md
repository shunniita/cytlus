# 実装計画 (Implementation Plan)

要件（`requirements.md`）と設計（`design.md`）に対応する。対象版のハッシュは `spec.json` に記録する。工程の進行許可は `workflow-delegation.md` による仮決定で、正式なhuman承認は保留する。

## 共通の規則

- 記載順に直列で実装する。各sub-taskの完了時に `cargo build`（警告なし）と `cargo test` が通り、Task 1 の互換比較 `tests/let_else/compat.ps1` が通る状態を保つ（要件5.1）。
- コード生成が入るまでは、正しい let-else を1か所・1件の暫定診断 `` `let`-`else` code generation is not yet supported `` で止める。診断を文言で絞り込む処理は書かない。
- 開始版は `e9ba351`（`spec/compound-assignment` の先端）。

- [x] 1. 開始版の互換比較の基準を作る
  - `tests/compound_assignment/compat.ps1` と `tests/compound_assignment/compat/inventory.json` を `tests/let_else/` に写し、開始版を `e9ba351`、worktree を `target/wt-le-base`、基準の出力先を `target/test-logs/let-else/compat-baseline/` に変える。比較対象に `tests/compound_assignment.rs` と `tests/let_patterns.rs` の入力を含める。`|` の中に文字列を持つ反駁不能なパターン（`let "a" | _ = s;`、`let (x, "a" | _) = t;`、仮引数 `(x, "a" | _): (i32, str)`）を使う入力も1件足す。
  - 未変更のツリーとの比較が400件で一致し、負対照が正しく失敗することを確かめる。
  - _Requirements: 5.1_

- [x] 2. AST と構文解析
  - `src/ast.rs` に `Statement::LetElse`（設計の定義どおり）を足し、網羅的な `match` のすべて（設計「その他の走査」の一覧と `flow.rs` の3か所、`returns.rs`、`codegen.rs`）に腕を足す。この段階では、semantic.rs の腕は `else` の位置に暫定診断を1件出し、右辺・`else` ブロックは解析しない。ほかの腕は `PatternLet` と同じ扱いに `alternative` の走査を足すか、到達しないなら `PatternLet` と同じ処理にする。
  - `src/parser.rs`: `parse_pattern_let_statement` で `else` ブロックを読む。`parse_let_statement` に `in_statement: bool` を足し、`parse_statement_let` からは `true`、C形式 `for` の初期化節からは `false` を渡す。文の位置の平坦な `let` とタプル `let` で、要件1.5 の診断と回復を行う。
  - パーサの単体テスト（`src/parser.rs` の既存テストの形）: let-else の AST、`else if`、`;` の欠落、平坦な `let` / `let mut` / タプル `let` の診断、`for` 初期化節の今と同じ診断、`if` 式を右辺にした let-else。
  - _Requirements: 1.1–1.7_

- [x] 3. 型検査・抜ける判定・所有権・評価計画
  - `src/semantic/patterns.rs`: `check_let_pattern` を `begin_let_pattern` / `finish_let_pattern` に分ける（設計どおり、切り詰めと `pattern_ok` は `begin` で行う）。`coverage.rs` に `pattern_is_irrefutable` を足す。`MatchTable` に `let_else_sites` を足し、`Else` で記録したときに位置を積む。
  - `src/semantic/returns.rs`: `block_always_leaves` を足し、単体テストを足す。
  - `src/semantic.rs` の `LetElse` 腕を設計どおりにする。暫定診断は、同じ腕の末尾で、`finish_let_pattern` がパターンを記録し（`let_pattern_at(token.span)` が `Some`）かつ `block_always_leaves(alternative)` が真のときだけ出す。
  - `src/semantic/moves/flow.rs` の3か所、`references.rs`、`evaluation.rs`（:447、:471 の戻り値、:969、:1891）、`generic_types/uses.rs`（:44、:127）を設計どおりにする。
  - テスト（`tests/let_else.rs`、`rejects` は `tests/let_patterns.rs` から写す）: 設計「Testing Strategy」の拒否のケースすべてと、正しい let-else が暫定診断1件だけになること。defer が守る値の移動の回帰テストを含める。
  - _Requirements: 2.1–2.6, 3.1–3.6, 4.5_

- [x] 4. C生成
  - `src/codegen.rs`: `emit_pattern_let` を設計どおりに切り出し、`LetElse` を生成する。`src/codegen/tagged_unions.rs` に `pattern_let_condition` を足す。`src/cnames.rs:513-519` に let-else の腕だけの文字列パターンの条件を足す（Task 3 で `MatchTable` に足した `let_else_sites` と、`BodyModel` の `let_else_arms()`）。暫定ゲートとそのテストを消す。
  - テスト: 設計「Testing Strategy」の受理と実行のケースすべてを、gcc と clang で実行する（`run_c` は `tests/let_patterns.rs` から写し、E2E のフラグと `-Werror=unused-label` を付ける）。
  - `pwsh -NoProfile -File tests/let_else/compat.ps1` が通ること。
  - _Requirements: 4.1–4.5, 5.1, 5.2_

- [x] 5. 文書
  - `docs/LANGUAGE_SPEC.md`: 「対象外の構文位置」から let-else を消し、「パターンによる束縛」の後ろに let-else の節を足す（構文、パターンの規則、`else` ブロックの規則、評価、束縛の有効範囲、拒否される形と正確な診断）。例には `<!-- let-else-example: name -->` を付ける。現行の仕様だけを書き、変更履歴は書かない。
  - `tests/let_else/docs.py` を `tests/compound_assignment/docs.py` から写し、すべての例を検査する。期待する診断を1文字変えると失敗することを確かめてから戻す。
  - _Requirements: 5.3_
