# 長さの異なる配列を一つの関数で更新する

4チャンネルと8チャンネルのセンサーに同じ補正をかける場合、現行の Cytlus でも、測定値一つに3を足す処理は `correct(sample: &mut i32)` にまとめられる。配列を巡回するループを関数に移すには、仮引数を `&mut [i32; 4]` と `&mut [i32; 8]` にした二つの関数が必要になる。

## 呼び出し方の案

```cytlus
fn correct(sample: &mut i32) { sample += 3; }

fn correct_all(samples: &mut [i32]) {
    for i in 0..samples.len { correct(&mut samples[i]); }
}
```

呼び出し側は、元の配列を更新するときは `correct_all(&mut four)`、元の配列を残すときは `let mut corrected = eight;` の後に `correct_all(&mut corrected)` と書く。コピーするかどうかを呼び出し側で選べる。

## 現行版で確かめたこと

コンパイラ `cfae3c3` で hosted・freestanding の両方に変換し、受理例を GCC と Clang の C11・`-O2` で実行した。freestanding の生成 C は `-ffreestanding -fno-builtin` でコンパイルした。

| 入力 | 観測結果 |
| --- | --- |
| 長さごとの関数で `[-3, 0, 4, 7]` を補正 | 呼び出し後に `[0, 3, 7, 10]` の全要素が一致 |
| `[8, 7, 6, 5, 4, 3, 2, 1]` のコピーを補正 | コピーは `[11, 10, 9, 8, 7, 6, 5, 4]` と一致し、元の8要素も保持。コピー末尾の期待値を3に変えると4構成すべてで不一致を検出 |
| 同じ呼び出しで `&mut a` と `&a[1]` を渡す | 借用の重なりを診断。別の変数を読む場合は受理し、更新後の値は14 |
| 長さ4の可変参照引数に長さ8の配列を渡す | 期待した長さ4と実際の長さ8を診断 |
| 不変の `eight` を可変借用する | 不変な場所への可変借用を診断 |
| 上記の `correct_all` を宣言 | `mutable slice parameters are not supported` と診断 |

## 仕様の境界

候補は、通常の Cytlus 関数が呼び出し中だけ固定長配列全体を排他的に借り、長さを読み、境界検査を通して要素を更新する引数。現行の読み取り専用引数 `&[T]` は引き続き読み取り専用とする。要素の再借用には場所の重なりと既存の評価順を適用する。[読み取り専用スライス](../readonly-array-slices/requirements.md)・[関数引数の参照](../second-class-references/requirements.md)・[境界検査](../array-bounds-checks/requirements.md)

センサーの補正には、部分範囲、スライスの保存や返却、外部Cへの受け渡しは必要ない。入力と同じ長さの配列を**値として返す**ことを型で保証する用途には、配列長パラメータが別の候補となる。
