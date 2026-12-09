# Requirements review

| Pass | Verdict | 主な指摘 | 対応 |
|---|---|---|---|
| 1（担当agent、review gate） | PASS | 数字のID、EARSの形、実装の用語、範囲・互換・隣接契約を確認 | — |
| 2（Codex、読み取り専用） | NEEDS_FIXES（P2 4件） | 1.8がdeferした処理の中の宣言まで外の束縛で解決する読みになる。3.x・6.3・6.5が停止より前に実行したdeferまで「実行しない」と読める。`defer`の直後の`if`の終端と、受理しない形（`defer let`など、単独のblock文）が不明確。1.5・1.6の診断の位置・件数の契約がない | 全件を修正。1.5は既存の予約語の診断（名前の位置に1件、`let for`・`fn import`・`struct S { while: i32 }`・`fn f(as: i32)`で確認）に合わせた |

3回目のレビューはしていない（修正は指摘の範囲に限った）。
