# checked_addの引き継ぎ

`feat/checked-addition` は全7タスクを完了し、要件13基準のローカル技術検証でGOとなった。人による正式承認と公開は保留。開始版は標準Option/Resultのローカル検証済み `30f70cd`。Cytlusのソースでは同梱 `std` を直接importしたファイルから `checked_add(a, b)` を使う。和が範囲外なら標準 `None()` を返す。

- 標準14段、既存4matrixと非generic互換性、公開状況を記録した。[統合検証](verification/task-3.3.md)・[要件と実行の対応](acceptance-tests.md)
- 専用matrixは全32構成・480観測。別の加算専用入力も32構成で停止入口を使わず実行した。原本は `target/test-logs/checked-addition/`、証拠の照合と保存は `target/checked-addition/`。[専用matrix](verification/task-2.2.md)・[CIの設定](verification/task-3.2.md)
- Windows向けログアーカイブの修正は別のローカルブランチ `fix/evidence-windows-paths` の `580f185`。同じ標準型の開始点から分かれた修正である。

## 次の作業

`checked_sub` と、同じ範囲検査を使える符号付き `checked_neg` を次の単位として仮選定した。既存のCytlus機能だけで作った試作はgcc・clang、C99、O0/O2、hosted/freestandingの8構成で固定108件が通った。原本は `target/checked-subtraction/discovery/`。新仕様の要件レビューに入る前に比較用compilerのSHA-256と `checked_add` 専用matrixを開始点として固定する。人による正式承認は引き続き保留。
