# 1.2 Rust公開APIと既存moduleの回帰

開始版は `747a0b9`。単一ソースのRust API、異なるmodule間での具体型の共有、直接importによる可視性、利用者定義の6名称、未使用時の生成Cの全文一致を確認した。ローカル優先の検証は[1.1](task-1.1.md)と同じ入力を使った。

`cargo test --locked --test standard_option_result --test generic_types_contract --test modules` はWindowsのPowerShell 7.7とMSYS2 UCRTで終了0。標準型11件、既存ジェネリック32件、既存module81件が成功した。整形確認は終了0、cccc 1.8.0は1ファイル・21関数・解析エラー0。原本は `target/standard-option-result/task-1.2/`。受入テストの追加なので製品コードのREDは対象外。

独立CodexレビューはAPPROVED。対象テストのハッシュと結果を照合した。
