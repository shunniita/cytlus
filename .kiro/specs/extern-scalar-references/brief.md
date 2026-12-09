# 整数を参照で外部C関数に渡す

Cytlusから既存のCライブラリを使う開発者は、整数をポインターで受け取る関数をそのまま宣言できない。現在はCの中継関数を用意すれば呼び出せる。呼び出し元の整数を既存の借用記法で直接渡し、Cの処理が戻った後もその値をCytlusから使えるようにする。

```cytlus
extern "C" fn meter_read(n: &i32) -> i32;
extern "C" fn meter_update(n: &mut i32);

fn main() -> i32 {
    let mut n: i32 = 7;
    meter_update(&mut n);
    return meter_read(&n);
}
```

たとえばC側の宣言が `void meter_update(int32_t *n)` と `int32_t meter_read(const int32_t *n)` で、更新関数が5を加えるなら、期待する終了値は12になる。

## 開始時点の挙動

値ifを検証したCLI（SHA-256 `edf3c69f8871c8b90eccaa98598444d6f595c02652a7e87c6a9971450b811ae9`）で、読み取りと書き戻しを個別に試した。hosted・freestandingの双方で、外部関数の宣言は `references cannot be used at the external C boundary` と診断されて終了1、標準出力は空だった。通常のCytlus関数に同じ参照を渡す例と、値渡しの外部関数は両方で受理された。C側に値渡しの中継関数を置く現行の方法は、GCC・Clangの両プロファイルで終了12となった。測定記録は元のcheckoutの `target/ffi-ref-discovery/baseline.json` と `adapter-results.json` にある。

## 仮の範囲

- 呼び出す向きはCytlusからC。整数の読み取りと、初期化済みの可変な整数への書き戻しを仮案とする。この用途の選択は担当者による提案であり、利用者の正式確認は保留。
- 呼び出し中のアクセスに限定する。読み取り専用の引数はC側でも書き換えず、受け取ったアドレスを呼び出し終了後に利用しないことを外部実装の契約とする。対象の型・借用可能な場所・引数同士の競合は、既存の[参照の仕様](../second-class-references/requirements.md)と照合する。
- CからCytlusへ呼ぶ `#[export]`、参照の返却・保存、未初期化の出力先、NULL、生ポインター、スライスや集成型へのポインターは別の検討範囲とする。固定済みの参照仕様の要件1.4は、上記の外部関数宣言に限って見直す。

[言語ガイド](../../../docs/LANGUAGE_SPEC.md)・[ロードマップ](../../steering/roadmap.md)
