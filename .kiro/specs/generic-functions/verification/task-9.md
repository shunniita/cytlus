# Task 9 汎用関数の固定期待値と受入検証

開始版は `fa13429f72d5b5a7dcd2adfd07b9759fffde062d`。この記録と同じコミットで追加した検証をWindows x86_64、rustc 1.100.0、PowerShell 7.7.0、GCC 16.2.0、Clang 23.1.3で確認した。[42基準の検証入口](../acceptance-tests.md)を参照する。

## 固定期待値

| ケース | 値と順序を決めるCytlusの規則 |
|---|---|
| `first_copy` | 公開された `first` が `bool` の最初の値 `true` を返すため、`i32` の返り値25に、コピーして渡した元の25を加えて50。 |
| `first_move` | 最初の `Owned` を返すため、そのフィールドは19。 |
| `call_and_array_order` | 値引数を左から右へ各1回評価して1、2。汎用本体の配列要素を左から右へ各1回評価して3、4。先頭引数8と両配列要素10、20の和は38。 |
| `option` | `Some` のmove値のフィールド40と `None` の代替値2の和は42。 |
| `result` | `Ok` の値20と `Err` の代替値3の和は23。 |
| `borrow_and_defer` | 可変参照から更新したフィールドは7。return式が5を記録した後、deferを逆順に実行して6、7を記録する。更新したフィールド7と別フィールド11の和は18。 |
| `same_instance_recursion` | `i32` の同じ具体化で3から0まで再帰し、受け渡した17を返す。 |

拒否例の固定メッセージと主位置は[診断チェッカー](../../../../tests/generic_functions/check_rejections.py)に置いた。同じ具体化の複数要求、同じ原因箇所の別具体化、通常関数を経由するモジュール間の再入、出力に到達しない具体化を照合する。両モードとも終了1と空のC出力を要求する。

## 既存機能の回帰

`53e32e8` に対する本体チェックアウトの [Task 7の検証](task-7.md#pr-81のレビュー指摘に対する回帰確認)を採用した。`compare_baseline.ps1` の開始版 `d28c18c` と候補版の保存先は本体の `target/gf-task4-compare/{base,cand}/`。210入力のSHA-256を本体の入力と突き合わせ、作業ツリーでも改行を正規化した内容が一致した。1,260観測のマニフェストと、2,520個の標準出力・標準エラーのバイト列およびSHA-256が一致した。`53e32e8` からコンパイラ、比較スクリプト、既存E2E入力とスナップショットに差分はない。

本体の標準検証14段のログは `target/test-logs/20261122T203601396Z-b208454dcdba4eabae47eb78b382398e/`。既存スナップショット122件の成功を確認した。実行比較は[Task 1の記録と手順](task-1.md)を参照する。

## ローカル検証

- `pwsh -NoProfile -File tests/generic_functions/test_matrix.ps1 -RecordDirectory <作業ツリーの絶対パス>/target/test-logs/gf-contracts-final` は終了0。gcc/C11 `-O0` のhostedとfreestandingで、各7件の値とトレースが一致した。拒否例は各モード3件が一致した。自己テストで観測順の逆転、構成の欠落、起動失敗とタイムアウトを拒否した。終了状態とコマンドは `target/test-logs/gf-contracts-final/` に保存した。
- `python -B tests/generic_types/test_docs.py` は診断の欠落と再入経路の変更を拒否した。実行結果は[Task 8](task-8.md)に記載した。
- `python -B tests/generic_types/docs.py` は終了0。共用チェッカーの既存入口で受理例5件、拒否例12件が一致した。ログは `target/test-logs/generic-types/docs-20261122T211305957256Z-c04f5aa7832143cdaf20824916aca702/`。
- `cargo clippy --locked --all-targets --all-features -- -D warnings` と `cargo fmt --check` は終了0。Cargoのユーザーディレクトリのパス解決警告は開始版にも出る。
- `cccc 1.8.0 --no-cache` のPython既存2ファイルの比較は終了0、解析エラー0。認知的複雑度は85から91、循環的複雑度は88から96。主な変更は `check_examples` の29 / 21から33 / 24。新規PythonとCも解析エラー0。PowerShellは計測対象外。

## 本体チェックアウトで実行するコマンド

リポジトリのルートで実行する。CIと同じくC23対応のgcc・clang、PowerShell 7、Python 3をPATHに入れる。

```powershell
pwsh -NoProfile -File tests/generic_functions/run_matrix.ps1
```

全32構成で224件の実行結果と、両モードで6件の拒否結果を検証する。構成、固定期待値、実際のコマンドと出力は `target/test-logs/generic-functions/matrix-*/` に保存する。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 9.1
- EVIDENCE: 42基準の対応表、代表2構成の14実行と両モードの拒否6実行、自己テスト。

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 9.2
- EVIDENCE: 本体リポジトリで `bbf4a76` を単独実行した。`pwsh -NoProfile -File tests/generic_functions/run_matrix.ps1` は終了0で、gcc/clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding の32レーン・7ケース・224観測が固定期待値と一致した。`tests/run_compact.ps1` は終了0で全14段成功（Rust 1,635件）。`tests/generic_types/docs.py` も成功。
- GAPS: 正式承認、mainへの統合、releaseは保留。

## レビュー後の文書修正

独立レビュー（Gemini）で、`docs/LANGUAGE_SPEC.md` の参照仮引数の3か所が「通常の関数に限る」のままで、汎用関数の節と食い違っていると指摘された。汎用関数も `&T`・`&mut T` を仮引数に取れるため、3か所を「通常の関数と汎用関数」に改めた。
