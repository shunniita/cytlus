# ジェネリックなスライス引数と走査の検証記録

証拠の基点は作業用フォルダー `generic-slices-20261229-7c1e/` とし、以下の短いパスはここからの相対パスとする。

## 1.1 開始版と検証環境（2026-12-30）

開始版は `main` の `1860f99`。`git archive` で保存し（`t11/source-1860f99.tar`）、Windows と WSL Ubuntu でそれぞれ展開して `cargo build --locked --offline --bin cytlusc` を実行した。保存したバイナリはビルド先の外にあり、以後のビルドでは上書きされない。

| 保存物 | SHA-256 |
|---|---|
| `t11/windows/cytlusc-start.exe` | `648874bc0d58d3d22539aa08485e3a728d4d3e747a991fac223b21d5ee2d3d9c` |
| `t11/wsl/cytlusc-start` | `9421ac75265efcaee5e4faefcec66b3f8528f96846a4feb4dbf27d84aa69be4c` |

| ツール | Windows | WSL Ubuntu |
|---|---|---|
| Rust・Cargo | 1.100.1 | 1.100.1 |
| Python | 3.14.7 | 3.14.4 |
| GCC | MSYS2 ucrt64 16.2.0 | 14.3.0 |
| Clang | MSYS2 23.1.6 | 18.1.8 |
| MSVC | Visual Studio 2022 の x64 環境 | 対象外 |
| AddressSanitizer・UndefinedBehaviorSanitizer | clang64 の Clang だけ利用可 | GCC・Clang とも利用可 |

サニタイザーは、正常例が終了値0、違反例2件が非0になる構成だけを利用可とした（`t11/windows/tools.txt`・`t11/wsl/tools.txt`）。

所有配列の公開後の比較（`tests/owned_array/compat.py --through 7.2`）は、両環境とも21,758観測で差0件だった。再現は `t11/win.sh` と `t11/wsl.sh`。

## 1.2 開始版と比べる入力と、変更を許す観測（2026-12-30）

固定物は `tests/generic_slices/start.json.gz`（SHA-256 `570694c6acc73b8fee99b09977211ed7e66dba71cbce51314fbd1d9bb8aa8973`）。期待値は 1.1 の Windows 版から一度だけ採取した（`t12/freeze.py`）。内訳と段階は [README](../../../tests/generic_slices/README.md) に記す。

| 環境 | 観測数 | 差分 | 自己試験の負対照 | 終了値（比較・自己試験） |
|---|---:|---:|---:|---|
| Windows | 22,336 | 0 | 157,638 | 0・0 |
| WSL Ubuntu | 22,336 | 0 | 157,638 | 0・0 |

段階の判定は、実装前の試作（`proto/`）も対照に使って確かめた。表は、一致しない観測の数である。どの組も、一覧の観測だけが差になった。

| 比べる版 | `1.2` | `2.2` | `3.1` |
|---|---:|---:|---:|
| 開始版 | 0 | 6 | 22 |
| 試作 | 22 | 16 | 0 |

最初の採取（`t12/first/`）では、試作の `generic.cyt` が失敗になった。この入力は `#[export]` 関数を持つので公開ヘッダーも出すが、再利用した判定は受理に変わる入力のヘッダーを認めない。同じパスに同じ署名の関数だけを置き、開始版から得たヘッダーとの全バイトの照合を加えた。設計の「生成Cを実行し、要素数2を返す」に、この照合を足したことになる。

## 1.3 生成 C の実行試験（2026-12-30）

所有配列の Rust 側の入口を `tests/owned_array/harness.rs` に切り出し、両方の試験から使う。実行器は、組の置き場所を変えられるようにした。所有配列の試験は16件とも成功し、内容は変えていない。

最初の組 `concrete` は、具体的なスライスを添字で読み書きする。開始版でも動く入力である。期待値は手計算で決めた。

| 環境 | 構成 | 結果 |
|---|---|---|
| Windows | GCC・Clang の `-std=c99` × `-O0`・`-O2`（標準の試験） | 成功 |
| Windows | GCC C99 O2、Clang C23 O0 | 8/8 |
| Windows | MSVC C11 Od、C17 O2 | 8/8 |
| WSL Ubuntu | GCC C99 O2、Clang C23 O0 | 8/8 |

期待値だけの変更、期待値と固定ハッシュの両方の変更は、どちらも失敗になった（`t13/ctl/`）。実行の欠落・重複、停止と時間切れの取り違えは、実行器の自己試験が検出する。組を追加して試験を書き忘れた場合は `every_fixture_directory_has_a_test` が失敗する。

## グループ1の全体検査（2026-12-30）

`8d61b64` を専用の作業ツリーで検査した（`gate.sh`、`g1/`）。

| 検査 | 結果 |
|---|---|
| 書式、Clippy（警告をエラー） | 成功 |
| Rust 試験 | 3,950件成功、失敗0 |
| 固定比較 `--through 1.2`（Windows・WSL） | 各22,336観測、差0 |

コンパイラのソースは `1860f99` から変えていない。
