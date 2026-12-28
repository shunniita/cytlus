# 所有配列の固定比較

`compat.py` は所有配列の実装前の開始版 `74a4926`（コンパイラのソースは `a8ee9cc` と同じ）と比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/owned_array/compat.py <compiler> --through 1.2 --scratch <新しい作業フォルダー>
python3 tests/owned_array/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

作業先は未作成のパスを指定する。比較・実行・自己試験の処理は `tests/owned_string/compat.py` を再利用し、既存3群のデータは変更しない。

## 比較する記録

| 群 | 入力数 | hosted / freestanding の観測数 |
|---|---:|---:|
| `frozen` | 1,191 | 2,382 |
| `allocator` | 5,604 | 11,208 |
| `owned` | 494 | 988 |
| `array`（今回） | 3,590 | 7,180 |
| 合計 | 10,879 | 21,758 |

全観測で終了値・標準出力・診断・ヘッダーの有無と全バイトを照合し、除外はない。既存群のうち開始版で結果が変わっている24観測は、開始版の全バイトを `overrides` に持つ。内訳は、所有文字列の実装と公開で受理に変わった22観測と、文字列の負の定数添字を拒否する修正（PR #24）で変わった2観測である。

追加した3,590入力の内訳は次のとおり。

- 既存の単体試験と結合試験が実行時に組み立てた3,297入力。`alloc.Block` の添字・範囲・借用・長さ・競合の受理例と拒否例を含む。
- 既存の `collect` で見つけた283入力。現在の `.cyt`、文書のコード例、Rust に埋め込まれたリテラルを含む。
- 明示した10入力。ローカルの同名モジュール・型・関数、壊れたローカル版、同梱版の未配置、`main` から到達する `alloc.Block` の操作列を含む。

各入力の採取元は `start.json.gz` の `origins` にある。

## 変更を許す段階

| `--through` | 変更を許す記録 | 変更後の判定 |
|---|---|---|
| `1.2` | なし | 全記録の完全一致 |
| `7.2` | `array/missing-*` の3入力×2プロファイル | 未使用の import と型は `array/plain` の開始版出力と全バイト一致。使用例は固定領域で作成・追加・走査・添字・解放を行い、生成 C を実行して終了値0・出力なし |

7.1 までは `--through 1.2`、7.2 以降は `--through 7.2` を使う。一覧にない入力の差は失敗とする。測定結果から期待値や段階を書き換えない。

## 生成 C の実行試験

`runtime.py` は組ごとの入力を C にし、固定した期待値で実行する。組の入力は `tests/owned_array/<組>/`、共通の C は `common/` に置く。

```powershell
python3 tests/owned_array/runtime.py --suite runtime --compiler <compiler> --output <新しい作業フォルダー> --self-test
```

`--compiler` は通常の CLI で C にする。`tests/owned_array.rs` は全組を CLI とライブラリの両方で C にし、出力・ヘッダー・診断が1バイトまで同じことを確かめてから、`--generated` で渡す。組に `declarations.cyt` があれば、それをローカルの配列モジュールとして置く。なければ同梱版を使う。

`matrix.py` は、`tests/owned_array.rs` を1回実行して残した C を、指定した全構成でもう一度実行する。組・構成・事例の予定と結果を1件ずつ照合し、欠落・重複・失敗を成功に数えない。

```powershell
$env:CYTLUS_OWNED_ARRAY_RUN_ROOT = "<新しい作業フォルダー>"
cargo test --locked --test owned_array
python3 tests/owned_array/matrix.py --generated <その作業フォルダー> --output <別の新しい作業フォルダー> --cc "gcc -std=c99 -O2 -fstrict-aliasing" --cc "clang -std=c23 -O0"
```

MSVC は `--cc "cl /std:c11 /O2"` のように、Visual Studio の開発者環境から指定する。生成した状態を C から直接確かめる `src/codegen/owned_array/tests.rs` は、環境変数 `CYTLUS_ALLOCATOR_CC` に構成を1つ入れて `cargo test --lib codegen::owned_array` で実行する。

## 文書の例

`docs.py` は、文書と README の `<!-- owned-array-example: 名前 -->` を付けた例を実行する。期待する終了コードは検査側の表に持ち、文書の記載とも照合する。拒否例は診断の全文を比べる。

- 各例は1つのプロセスで2回実行する。解放か使用終了を1つ消した版が停止することと、秘密の上書きを消した版で領域に値が残ることも確かめる。
- 印のない例、重複、ほかの検査の印や `string`・`io` を使う例は、抽出の段階で拒否する。`tests/traits/docs.py` は `docs/STD.md` の例を件数だけ数える。
- 生成 C が要るので、`--extract` で入力を書き出し、C にしてから `--generated` で実行する。`tests/owned_array.rs` がこの手順を CLI とライブラリで通しで行うため、`tests/run_docs.py` には含めない。
