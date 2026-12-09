# 設計レビュー記録

2026-11-05。独立したnative reviewer（Claude Code subagent、model opus、読み取り専用）が要件・review gate・lexer/parser/semantic/typing/evaluation/cnames/codegenのコードと照合した。

| 回 | 判定 | 指摘 | 対応 |
|---|---|---|---|
| 1 | NEEDS_REPAIR | 高3（moduleをまたぐ固定名と通常名のC名の衝突、別moduleのlocalによるCのblock scopeでの隠蔽、C名を綴りで引く呼び出し側にmoduleの情報がない）、中5（`QualifiedName`の網羅`match`の各腕、修飾付きstructリテラルの構文、2.8の満たし方、externの統合の比較、struct名の集合のmodule化）、低2 | 全件を修正。C名を`FunctionId`・`StructId`で引き、型検査が解決結果を記録する形へ変更 |
| 2 | NEEDS_REPAIR | 高1（固定名は改名できないので、別moduleのlocalに隠される）、低1（値の位置の腕は到達しない） | 複数ファイルの入力では、別moduleの固定名と同じ綴りの仮引数・localを改名する規則を加えた |

base offsetによる`SourceMap`の方式は、lexerのspanの作り方と、spanをkeyにした既存の表に対して妥当と確認された。specは分けない（複数ファイルの診断は小さく、危険はC名に集中し名前空間と分けられないため）。修正2回でgateをPASSとした（2回目の修正後の再レビューは行っていない）。

最終版のSHA-256: `cd201cc5d20ccea423276284b98bfd42dbd9f5b46ed00c7f0130e5c6c3f60c9b`

## 承認後の改訂のレビュー

2026-11-07、実装の検証後にdesign.mdをコードに合わせて改めた（`ae27857`。規則3(c)の範囲、rootの`main`の例外、完全一致とrootの扱い、symlink、`TypeSyntax::Named.module`の型）。独立reviewer（Codex、読み取り専用）が改めた5点を実装と要件1.5–1.7・3.1・4.2・4.7に照らし、PASS（指摘なし）とした。
