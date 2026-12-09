# タスク1　起動署名の判定

基点 `b1dcbc29`。ルートの通常定義を選び、起動なし、Unit、i32を区別する。引数と戻り型の両方が不正なら、仮引数の範囲と戻り型をソース順で返す。複数モジュール入力でも元のファイルの位置に対応する。公開コンパイル経路への接続はタスク5で行う。

| 検証 | 結果 |
|---|---|
| 判定の単体試験 | 常に起動なしを返す仮実装で8件中5件が失敗し、実装後は8件成功 |
| `cargo test --lib` | 1,065件成功 |
| compile・modules・freestanding_profile・c_export_functions | 計146件成功 |
| fmt、差分、cccc | 終了値0。Rust 2ファイル、21関数、解析エラー0。判定関数の認知的複雑度5、循環的複雑度6 |

対象は `src/entry_point.rs`（SHA-256 `c1cd4c789e30c0f101d3e44f469577972e0611cc920f940757d0434fb9127454`）と `src/lib.rs`（`5d8110d6b8083afc4c200b6b7a46bfa66604ad14bb1d568a74a61f8f01d6554d`）。独立担当者は実装・出力・対象ハッシュを照合しAPPROVEDと判定した。最終ログは `target/hosted-entry-task1/` の `lib-toolchain-path.log` と `affected-toolchain-path.log`。WindowsではMSYS2のUCRT64、Clang64、usrの各binをPATHに加えて実行した。
