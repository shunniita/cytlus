# 2.2 標準型の拒否診断

開始版は `d8e9a4e`。型引数の個数・順序、payloadの個数・型、patternの宣言元と網羅性、Noneでも有効なmove分類、観察matchでのmove束縛、外部CとC公開関数の2方向を10入力で確認した。各入力で変換に失敗し、利用者ソースの違反位置へ該当理由を出すことを検査した。

WindowsのPowerShell 7.7とMSYS2 UCRTで `cargo test --locked --test standard_option_result` を実行し、12テスト成功、終了0。整形確認は終了0、cccc 1.8.0は1ファイル・24関数・解析エラー0。原本は `target/standard-option-result/task-2.2/`。既存診断の受入テストなのでREDは対象外。

独立CodexレビューはAPPROVED。10入力の区別、拒否理由、利用者ソースの診断開始位置を確認した。
