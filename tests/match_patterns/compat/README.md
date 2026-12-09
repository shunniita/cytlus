# match-patterns の互換比較

メインチェックアウトで `pwsh -NoProfile -File tests/match_patterns/compat.ps1` を実行する。
`-NegativeControls` を付けると通常の比較に続けて、生成 C の 1 バイト改変、入力欠落、
ハッシュ不一致を検出できることを確認する。基準と現行版の出力は
`target/test-logs/match-patterns/` に残る。

`inventory.json` の `entries` は入力パスとサポートファイルの対応表で、各入力を
`profiles` の両方で変換する。 `files` のハッシュは先頭が開始版のバイト列で、
後続は確認済みの Git チェックアウト時の改行表現を示す。比較に渡す入力は開始版の
改行にそろえる。 `freeze_inventory.py` は開始版の Git blob から文書例と Rust テストの
受理ソースを抽出する。 `embedded/` のパスには出典の Rust ファイル名と行番号を含む。

承認済みの診断変更がある場合は、 `expected_changes` に `path`、 `profile`、
`exit_code`、 `stdout`、 `stderr` を入力とプロファイルごとに記録する。
`stdout` と `stderr` は改行を含む診断全文で、ケースの相対パスは実行ログと同じ表記を使う。
開始版で拒否された入力が受理に変わる場合は `exit_code` を `0`、診断を空文字列にする。
