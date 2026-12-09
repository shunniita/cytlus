# 要件レビュー記録

2026-11-05。独立したnative reviewer（Claude Code subagent、model opus、読み取り専用）が、brief・review gate・EARS規則・隣接spec（extern-c-functions、c-export-functions）・関連コードと照合した。

| 回 | 判定 | 指摘 | 対応 |
|---|---|---|---|
| 1 | NEEDS_REPAIR | 必須2（repr(C)名と字面保持名の31文字衝突規則の欠落、field名がC側の標準header macroと衝突しうる）、軽微9 | 全件を修正 |
| 2 | NEEDS_REPAIR | 必須1（struct名に標準header macroの検査がない）、軽微4（macro接頭辞の予約、6.2の入れ子、3.4/3.5/3.6の重複発火、計測TUのlink） | 全件を修正 |

修正2回で局所的な指摘がすべて解消したため、review gateをPASSとした。2回目の修正後に再レビューは行っていない（gateの上限2回）。

最終版のSHA-256（作業コピー）: `de5047fd99760892c259bba320dea7ce552c2e380d6d9a2c6bc7e8fae95ca3fa`

既存コードとの食い違いとして、空の通常struct `struct E {}` が `typedef struct E { } E;`（C99–C17では構文違反）として出力されることを確認した。本specは`#[repr(C)]`の空structだけを拒否し、通常structの挙動は変えない。
