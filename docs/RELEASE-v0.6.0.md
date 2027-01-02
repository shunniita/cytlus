# Cytlus v0.6.0

C のプログラムが持つ構造体の配列を、コピーせずに Cytlus の関数へ貸せるようになりました。反対に、Cytlus の構造体の配列を C の関数へ貸すこともできます。生成した C を `-Wall -Wextra -Werror` でコンパイルしたときに出ていた、Cytlus 由来の警告2件も直しました。

次の例では、ノードごとの受信状態を呼び出し側の配列に残し、抜けた連番の数を数えます。

<!-- repr-c-slices-example: release -->
```cytlus
#[repr(C)]
struct NodeState { seen: bool, last_seq: u8, baseline: i32 }

#[export]
fn track(states: &mut [NodeState], #[length_of(states)] n: size_t, node: u8, seq: u8) -> i32 {
    let slot = node as i64;
    if slot >= states.len { return -1; }
    let mut lost = 0;
    if states[slot].seen {
        lost = (seq as i32 - states[slot].last_seq as i32 + 255) % 256;
    }
    states[slot].seen = true;
    states[slot].last_seq = seq;
    return lost;
}

fn main() -> i32 {
    let mut states: [NodeState; 2] = [NodeState { seen: false, last_seq: 0, baseline: 20 }; 2];
    if track(&mut states, 1, 254) != 0 { return 1; }
    let lost = track(&mut states, 1, 1);
    return states[1].baseline + lost;
}
```

終了コードは22です。`baseline` の20と、抜けた連番（255と0）の2件を足しています。`--emit-header` を付けると、構造体の定義と、C から呼ぶための宣言が生成されます。

<!-- repr-c-slices-example: release-declaration -->
```c
typedef struct NodeState {
    bool seen;
    uint8_t last_seq;
    int32_t baseline;
} NodeState;

int32_t track(NodeState *states, size_t n, uint8_t node, uint8_t seq);
```

## 構造体の配列を C と受け渡す

- `#[export]` 関数と外部 C 関数のスライスで、要素に `#[repr(C)]` 構造体を使えます。C 側の仮引数は、`&[S]` なら `const S *`、`&mut [S]` なら `S *` です。
- 長さ、借用、停止の規則は、整数のスライスと同じです。
- 型引数や move 型を含まない構造体に `#[repr(C)]` を付け忘れた場合は、構造体の名前と、属性が必要なことを示します。
- 構造体の定義と配置を両側で一致させること、読まれるフィールドを先に初期化しておくことなどは、C 側で守る必要があります。
- 構造体のスライスを受け取る `#[export]` 関数は、その仮引数ごとに、要素1個分のスタックを使います。
- `#[repr(C)]` 構造体のフィールドには、これまでどおり固定長配列を使えません。

[使い方と C 側で守る条件](https://github.com/shunniita/cytlus/blob/v0.6.0/docs/LANGUAGE_SPEC.md#構造体の配列をcと受け渡す)

## 生成 C の警告

どちらも実行結果には影響しませんでしたが、警告をエラーとして扱うビルドを止めていました。

- `c_int` などの C の整数型が関わる変換で、GCC の `-Wtype-limits` の警告が出なくなりました。
- `take([f()?, 2])` のように `?` を含む配列リテラルを書いても、使わない一時変数の警告（`-Wunused-variable`）が出なくなりました。利用者が書いた使わない変数の警告は、これまでどおり出ます。

## v0.5 からの移行

書き換えが必要な変更はありません。警告の修正に伴い、対象の変換や配列リテラルを含むプログラムでは、生成 C の文字列が変わります。動作は変わりません。

`size_t` が32ビットの環境では、警告なしでコンパイルできることだけを確かめています。実行は確かめていません。

[標準ライブラリ](https://github.com/shunniita/cytlus/blob/v0.6.0/docs/STD.md) · [v0.5.0 からの変更](https://github.com/shunniita/cytlus/compare/v0.5.0...v0.6.0) · [MIT ライセンス](https://github.com/shunniita/cytlus/blob/v0.6.0/LICENSE)
