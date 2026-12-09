# 値ifの型と束縛

両枝に期待型を渡し、束縛の初期値を外側のスコープで検査してから、後続の式に名前を導入する。無名関数の捕捉先は宣言位置で識別する。通常の関数、汎用宣言、具体化を型検査の対象にした。Task 2.1の段階では、型が正しい値ifも公開CLIの暫定診断で止まる。

独立レビューで、局所束縛の末尾にある配列リテラルの型は決まっても、C生成に使う情報が欠けることを確認した。両枝の配列がそれぞれのソース位置に登録されることを検査する回帰テストは修正前に失敗し、修正後に成功した。先行するdeferで保護した名前との衝突も回帰テストで確認した。Task 2.1の独立レビューはAPPROVED。

最終版の `cargo test --lib` と統合テスト6群（value_if_expressions、type_diagnostics、match_patterns_contract、nonescaping_closures、generic_function_diagnostics、tagged_unions_contract）は計1401件成功、終了0。構文追加以前の「値ifは型検査で拒否する」という内部テスト2件は、枝から推論した型を確かめるよう改訂した。公開CLIの4例をhosted・freestandingで検査し、各例が期待した診断だけを出し、終了1、C出力0バイトであることを確認した。

生ログと終了コードは作業ツリーの `target/task-2.1/final-suite.{log,exit}`、CLIのコマンド・診断・実行ファイルのSHA-256は `final-cli.json` に保存した。ccccは変更10ファイル・1406関数を解析し、解析エラー0。認知／循環複雑度は `type_if` が8／6、`type_binding` が4／4。
