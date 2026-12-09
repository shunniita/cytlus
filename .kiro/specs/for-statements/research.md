# Research & Design Decisions

## Summary

- Feature: for-statements。Discovery Scope: Extension。
- 初期状態はwhileのみ。既存文書にはfor構文の定義がない。
- roadmap/productはPhase 2、LANGUAGE_SPECの予定だけがPhase 4と記載。現在地はroadmapに合わせる。
- 使用手順: ponytail、kiro-spec-init/requirements/design/tasks。最小のAST拡張と既存検証を利用する。

## Research Log

### 既存パイプライン

MCP project `C-Users-local-user-Documents-GitFiles-newlang_to_C`のroot一致とreadyを確認。
2026-10-11の索引で、13対象pathのcoverageはno_recorded_issueだがmetadata_changed。
read_source_and_reindex推奨のため対象は直接読んで補った。グラフは完全性の証明とはしない。
`parse_while_statement`、semantic文検査、evaluation visitor、cnamesの2収集、codegen、returnsを参照。
validated.rsとstruct_graph.rsには追加のstatement visitorを確認しなかった。

### 基準テスト

開始HEAD `1f5cfd7`で通常targetのcargo testはwrappingの5テストが旧実装相当の挙動で失敗。
`cargo test --offline --locked --all-targets --target-dir target/for-work`では新規ビルドで全成功。
完全ログ: `target/for-baseline-rust.log`（exit 101）、`target/for-baseline-fresh.log`（exit 0）。
古いビルド成果物との不整合を疑うが、原因を断定しない。検証は新規ビルドした成果物で行う。

## Architecture Pattern Evaluation

| Option | Strengths | Risks / Limitations |
|---|---|---|
| For ASTと全visitorの拡張 | 元ソースと節の区別を保持。後の拡張も審査可能 | 全visitorの伝播が必要 |
| parserでif/whileへ脱糖 | visitorの追加を省ける | 人工if/scopeとSpanを持ち込み、診断とreturn解析の意味が不明瞭 |
| Cのforへ直接生成 | 見た目が短い | letのconst・capture・更新scope・非終了保護の特別処理が増える |

## Design Decisions

For ASTを追加し、既存のscope・式計画・while保護を採用する。新しい汎用visitor frameworkは作らない。
初期化Statementの再帰的走査だけを既存の文単位の責務へまとめる。
C形式を仮採用し、for-each/区間・break/continueを先取りしない。

## Risks & Mitigations

- bodyのshadowが更新へ漏れる: 生成Cでも本体を別blockにする。
- 条件captureのhoist: 既存の完全式計画を使いguard内で評価する。
- 解析中の短絡で節を取りこぼす: 全節訪問を試験し、評価計画には非短絡の集計を用いる。

## References

- `docs/LANGUAGE_SPEC.md`、`.kiro/steering/tech.md`、`src/parser.rs`、`src/semantic.rs`、`src/semantic/evaluation.rs`、`src/cnames.rs`、`src/codegen.rs`。
