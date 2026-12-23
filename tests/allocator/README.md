# allocator の固定比較

`compat.py` は、開始版 `c744bdf` のコンパイラの出力と、終了値・標準出力・標準エラー・ヘッダーを1バイト単位で比べる。

| 範囲 | 入力 | 観測（hosted / freestanding） |
|---|---|---|
| [str-operations の固定比較](../str_operations/README.md) | 1,191 | 2,382 |
| その後に増えた `.cyt`、文書のコード例、Rust 試験に埋め込まれた入力、`compat/names/` | 5,604 | 11,208 |

`compat/names/` は、同梱版と同じ名前のモジュール・型・関数・変数を利用者が使う入力。`no_module/missing.cyt` と `no_module/missing_unused.cyt` は同梱版の公開で意味が変わるため、公開後は `--published` を付けて比較から外す。それまでは「見つからない」診断との一致を求める。

```powershell
python3 tests/allocator/compat.py <compiler> --scratch <空のフォルダー>
python3 tests/allocator/compat.py --self-test --scratch <空のフォルダー>
```

出力は OS によらず同じなので、Windows と WSL Ubuntu で同じ記録と比べる。`--capture` は開始版の記録を作るときだけ使った。記録があると拒否し、比較の前には記録の SHA-256 も照合する。変更後の出力で期待値を更新する機能はない。
