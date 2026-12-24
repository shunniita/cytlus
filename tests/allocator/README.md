# allocator の試験

`tests/allocator.rs` は、同梱の `alloc` をライブラリと CLI の両方から使い、`cargo test` で動く。C を実行する試験には GCC か Clang、文書の例には Python と GCC、Clang が必要。

## 全構成の実行

`run.py` は、C を実行する試験と文書の例を構成ごとに動かす。`cargo test` は GCC・Clang の C99 の O0 と O2 だけを使う。

| 種類 | 構成 |
|---|---|
| GCC、Clang | C99・C11・C17・C23 × O0・O2 |
| MSVC（Windows） | C11・C17 × Od・O2 |
| AddressSanitizer、UndefinedBehaviorSanitizer | C99 × O0・O2。構成ごとに、誤りを含む C が報告されることも確かめる |
| 変異 | 生成 C から範囲検査、確保元・使用中・生存数の照合、ゼロ初期化、`size_t` に収まらない要求の拒否を1か所ずつ消し、どれも検出されることを確かめる |

狭い `size_t` は、`SIZE_MAX` を32ビットの値に置き換えた試験を全構成で動かす。

```powershell
python3 tests/allocator/run.py <新しい出力先のフォルダー> --jobs 4
```

結果は `summary.md` と `summary.json`、構成ごとのログに残る。使えないサニタイザーと MSVC は `unavailable` と記録し、成功に数えない。GCC か Clang がなければ失敗する。1つの構成だけを試すときは、`CYTLUS_ALLOCATOR_CC` に `gcc -std=c23 -O2` のように指定して `cargo test` を動かす。

## 文書の例

`docs.py` は、[標準ライブラリ](../../docs/STD.md#メモリの確保)と[言語仕様](../../docs/LANGUAGE_SPEC.md#確保したバイト列)の `<!-- allocator-example: 名前 -->` を付けた例を、使えるプロファイルごとに GCC と Clang で実行する。拒否例は診断の全文を比べ、C とヘッダーが出ないことも確かめる。

正常な例は1つのプロセスで2回続けて動かす。固定領域では使用終了の漏れと解放漏れを停止で、ヒープでは解放漏れを `malloc` と `free` の回数の差で見つける。例から解放を1つずつ消すと、必ず失敗することも確かめる。解放を忘れる例は、漏れが見つからなければ失敗とする。

```powershell
python3 tests/allocator/docs.py <compiler> <出力先のフォルダー>
```

## 固定比較

`compat.py` は、開始版 `c744bdf` のコンパイラの出力と、終了値・標準出力・標準エラー・ヘッダーを1バイト単位で比べる。

| 範囲 | 入力 | 観測（hosted / freestanding） |
|---|---|---|
| [str-operations の固定比較](../str_operations/README.md) | 1,191 | 2,382 |
| その後に増えた `.cyt`、文書のコード例、Rust 試験に埋め込まれた入力、`compat/names/` | 5,604 | 11,208 |

`compat/names/` は、同梱版と同じ名前のモジュール・型・関数・変数を利用者が使う入力。`no_module/missing.cyt` と `no_module/missing_unused.cyt` は、開始版では「見つからない」診断になるが、同梱版があると読み込みに成功する。`--published` は、この2つだけを比較から外す。

```powershell
python3 tests/allocator/compat.py <compiler> --published --scratch <空のフォルダー>
python3 tests/allocator/compat.py --self-test --scratch <空のフォルダー>
```

出力は OS によらず同じなので、Windows と WSL Ubuntu で同じ記録と比べる。`--capture` は開始版の記録を作るときだけ使った。記録があると拒否し、比較の前には記録の SHA-256 も照合する。変更後の出力で期待値を更新する機能はない。
