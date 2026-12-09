# 文と値の構文解析

`cd44374` からのTask 1.2は、値ifと局所束縛を独立したASTノードにした。文ifの入口には従来の文ブロックを使う。設計にある共有の `parse_if_expression` は開始版の構造を指す。変更後、値位置のprefixは `parse_value_if_expression`、文位置は従来の入口を使う。

開始版で失敗した `direct.cyt` と `let-in.cyt` は構文解析を通過した。現在の公開CLIは両プロファイルとも型検査で未対応の診断を出し、終了1・C出力0バイト。値ifの実行は後続タスクで扱う。既存構文の `reference.cyt` の生成Cはhosted 3662バイト、freestanding 3681バイトで、開始版とバイト一致した。

`cargo test --lib -- --test-threads=1` は1247件成功。`cargo test --test for_statements --test move_types --test type_diagnostics --test value_if_expressions` は最終版で127件成功、終了0。変更したRust 13ファイルのccccは1796関数を解析し、解析エラー0。値if解析の認知/循環複雑度は2/3、枝の解析は0/1、let-inは1/2。独立レビューはAPPROVED。実行ログは `target/if-spec/lib-fixed.*.log`、`integrations-final.{stdout.log,stderr.log,exit}`、比較結果は `task1.2-checks.json` にある。
