# 言語ガイド・診断・既存CLIとの互換性

[言語仕様](../../../../docs/LANGUAGE_SPEC.md#後置によるresultの早期返却)の成功例では、個数が正なら在庫あり、0なら在庫なし、負ならエラーコード2を返す。`std.Result<i32, i32>` から成功値を取り出した関数は `std.Result<bool, i32>` を返す。従来の仕様書と[汎用型ガイド](../../../../docs/GENERIC_TYPES.md)にあった後置式の予定表記を更新し、式の一覧と優先順位表にも反映した。

- [文書試験](../../../../tests/postfix_propagation/docs.py)は掲載した3ブロックを抽出する。入力3・0・−1でプロセスの終了値がそれぞれ0・1・2になることを、GCC と Clang、hosted と freestanding で計12回確認した。2つの拒否例は両プロファイルで終了値1、空の標準出力だった。エラー型が `u8` と `i32` で異なる場合は4行40列、`defer` 内の伝播は4行14列で、理由と疑問符1文字の指示位置が本文と一致した。16件の記録は `target/test-logs/postfix-propagation/docs/20261128T120956880979Z/` にある。
- 通常CLIの最終比較は `tests/postfix_propagation/compat.py` に構文導入前と現在の実行ファイルを渡し、`--postfix-stage enabled` で実行した。254プログラム、入力292ファイル、除外0。受理468件と拒否36件は、終了値・標準出力・標準エラーが両プロファイルでバイト一致した。新構文4件は標準Resultを受理し、不正な入力を疑問符の位置で拒否した。終了値0。記録は `target/test-logs/postfix-propagation/task-1/20261128T120659238082Z/` にある。
- move値を成功・失敗の両payloadに持つ `Result<Ticket, Ticket>` を、`Result<i32, Ticket>` を返す関数で使った。成功時はTicketの値23を一度受け渡し、失敗時は登録済みの後始末を経て、呼び出し元がTicketの値71を受け取った。GCC と Clang、両プロファイルの8件でトレースと値が一致した。記録は `target/task6-2-root/ownership-results/` にある。既移動値・部分move・後始末が保護する値の拒否は、[所有matchと対にした試験](task-3.3.md)が標準検証のRust群に含まれる。

検証対象のCLIは `411dca4` で有効化したコンパイラ（SHA-256 `780aa83e24b1aae98297a4151600cebddb5adb3bc65d3c0a0d37fa53bc05faf5`）。その後に追加したファイルは試験入力・比較器・文書・検証記録で、標準検証の対象になるコンパイラと既存テスト群の内容は同じである。全項目と設計の照合は[統合検証](../validation.md)に記載する。

## 標準検証

Windowsで `pwsh -NoProfile -File tests/run_compact.ps1` を実行した。初回の終了値は1。ログは `target/test-logs/20261128T115920034Z-f183651ab48d43c1939bb127388ff840/` にある。

| 試験群 | 初回の結果 |
| --- | --- |
| Rust・snapshot・算術 | 順に2,314件、124件、9,564件成功 |
| C実行 | GCC・Clangの通常とO2の4群で各124件、C23の2群で各1件成功 |
| コマンド実行の契約・評価順序の検証器・評価順序の実行 | 順に1件、142件、4件成功 |
| 浮動小数点の候補作成・記録を移した後の再検証 | 候補18件成功。移動後はGCCの8構成が通り、Clangの8構成で起動用ファイルが記録の一覧に含まれず失敗 |
| hostedのエントリーポイント | 58件成功 |

初回はClangをCモードで起動するファイルを作業ツリーの `target` に置いた。再検証器がこの位置にある実行ファイルを同梱物として扱うため失敗した。続いて起動用ファイルをホストの一時ディレクトリに置いた試行では、校正中に呼び出し先の `clang++.exe` が見つからず、候補作成は終了値1だった（`target/task6-2-root/float-retry/`）。

最終試行では、作業ツリー外の固定ディレクトリにClang 23.1.3のCドライバ実体とその設定を置いた。`pwsh -NoProfile -File tests/float/run_float.ps1` は16構成と校正2件に成功した。続けて `pwsh -NoProfile -File tests/float/test_release.ps1 -CandidateLog target/task6-2-root/float-final/float.stdout.log` は、移動後の16構成を含む55件に成功した。両コマンドとも終了値0、失敗・スキップ0。標準15群すべての成功を初回とこの再実行で確認した。比較器・期待値・コンパイラのソースは同じである。両コマンドの標準出力・標準エラーと終了値は `target/task6-2-root/float-final/`、構成ごとの記録は `target/test-logs/float/candidate-20261128T122255131Z-47108/` と `target/test-logs/float/release-tests-20261128T122736563Z-42024/` に保存した。

文書と専用試験の独立レビューは APPROVED。保存した49コマンドの終了値と標準出力・標準エラー、6入力のハッシュ、要件表の32参照先を確認した。変更したRust・Python等の41ファイルを cccc 1.8.0 で解析し、2,979関数、解析エラー0件。文書試験の4関数は最大認知的複雑度18、最大循環的複雑度14だった。
