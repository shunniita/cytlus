# 生成Cの警告の試験

## 固定比較

`compat.py` は、`d96a4ea` のコンパイラと比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/generated_c_warnings/compat.py <compiler> --through 2.3 --scratch <新しい作業フォルダー>
python3 tests/generated_c_warnings/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

`tests/repr_c_slices/compat.py` の22,940観測に、32入力・64観測（`warnings`）を加えて、23,004観測とする。すべて全バイトで照合する。段階ごとの期待値は、開始版の生成 C に次の規則を適用して作る。

- 2.1: 変換の検査の行で、境界の丸括弧を複合リテラルに置き換える。
- 2.3: さらに、`UNUSED` にある入力から、使わない一時変数の宣言を削る。

過去の仕様の比較は、2.1以降では変換の検査の違いを報告する。

## 警告と変換の結果

`checks.py` は、`tests/generated_c_warnings.rs` が残した生成 C を使い、次のことを調べる。

- 380通りの変換と20種の長さの受け渡しが、`-Wall -Wextra -Werror -pedantic-errors` を通る。境界を変更前の丸括弧に戻すと、GCC がエラーにする。
- 配列リテラルを書く24の位置と14の書き方の組み合わせ、汎用関数の具体化、`return` の値が、同じ設定を通る。使わない一時変数の宣言を足すと、エラーになる。
- 利用者の使わない変数 `cytlus_temp5` がある関数では、その警告1件だけが残る。
- C の整数型が関わる324通りの変換が、境界の値で、変更前の形とも、独立に求めた正解とも一致する。

比べた値と停止の数は、変換ごとに、型の大きさと `char` の符号から独立に計算した数と照合する。

GCC と Clang では、変換、長さ、境界の値を、`-funsigned-char` を付けた場合と付けない場合の両方で調べる。配列リテラルと利用者の変数は `char` の符号に関係しないので、付けない場合だけで調べる。MSVC では、変換の結果だけを調べる。

`runtime.py` は `tests/export_buffers/runtime.py` を再利用し、組ごとの `entry.cyt` と `caller.c` を実行する。期待値は手で求め、ハッシュで固定する。

| 組 | 確かめること |
|---|---|
| `stops` | 符号あり、符号なし、`c_char` からの変換が、hosted と freestanding の両方で正しい経路で停止し、変換する式を1回だけ評価する |
| `order` | 配列リテラルの要素を書いた順に1回ずつ評価し、`?` が早期に返った後は評価しない |
