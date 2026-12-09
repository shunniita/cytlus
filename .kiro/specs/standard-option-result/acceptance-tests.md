# 標準OptionとResultの受入検証

要件の番号は[要件本文](requirements.md)に対応する。Rustの入力は[受入テスト](../../../tests/standard_option_result.rs)、生成Cの入力は[専用matrix](../../../tests/standard_option_result/matrix.cyt)と[固定期待値](../../../tests/standard_option_result/cases.csv)にある。

| 要件 | 確認した動作と証拠 |
|---|---|
| 1.1 | ローカルなしの同梱利用、大小文字の異なるrootとの分離、実ファイルの`Std.cyt`と同梱版への切り替え。[1.1](verification/task-1.1.md)・[3.1](verification/task-3.1.md) |
| 1.2 | ローカル独自のvariantが使え、読めない完全一致ファイルはimport位置で診断する。構文または意味エラーのある完全一致ファイルも選択し、Cを出力しない。[1.1](verification/task-1.1.md)・[3.1](verification/task-3.1.md)・[統合検証](verification/task-3.3.md) |
| 1.3 | 他moduleが`std`をimportしても、直接importしないrootからの参照をその位置で拒否する。[1.2](verification/task-1.2.md) |
| 1.4 | rootと依存moduleで別々にimportし、同じ入れ子の具体型を受け渡す。[1.2](verification/task-1.2.md)・[2.1](verification/task-2.1.md) |
| 1.5 | `Option`、`Result`の利用者定義と、`Some`、`None`、`Ok`、`Err`の利用者関数が同じファイルで同梱版と共存する。[1.2](verification/task-1.2.md) |
| 1.6 | 完全一致の有無を確認できない場合は、import位置に探索失敗を返す。参照経由のRust APIでも失敗が伝わる。[1.1](verification/task-1.1.md) |
| 2.1 | `Some(7)`と`None()`を別入力で生成して分岐し、固定の戻り値とtraceを照合する。[2.1](verification/task-2.1.md) |
| 2.2 | `Ok`と`Err`を別入力で生成して分岐し、固定の戻り値とtraceを照合する。[2.1](verification/task-2.1.md) |
| 2.3 | 修飾した構築構文を使う4variantをstd未配置のCLIから生成Cへ変換して実行する。[2.1](verification/task-2.1.md)・[3.1](verification/task-3.1.md) |
| 2.4 | payloadを束縛した実行結果と、variantを省いたmatchの拒否を確認する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 2.5 | 個数の合わない型引数・payload、異なるpayload型、同名でも宣言元の異なるpatternを拒否する。[2.2](verification/task-2.2.md) |
| 3.1 | 入れ子を通常関数で受け渡す。型引数を入れ替えた具象型は違反位置で拒否する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.2 | copy元の再利用、観察とdeferでの所有match、Noneでも有効なmove分類、観察でのmove束縛拒否を確認する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.3 | 外部C関数の引数とC公開関数の戻り値に使った場合を拒否する。[2.2](verification/task-2.2.md) |
| 3.4 | hostedとfreestandingを別々に生成し、両Cコンパイラ、4規格、2最適化の160観測を確認する。[2.1](verification/task-2.1.md)・[3.2](verification/task-3.2.md) |
| 3.5 | `std`をimportするだけの入力と、importしない入力の生成C全文を比較する。[1.2](verification/task-1.2.md) |
| 3.6 | 既存moduleのRustテストと、非genericの固定636観測で生成C、診断、実行結果を比較する。[1.2](verification/task-1.2.md)・[統合検証](verification/task-3.3.md) |
