# checked_addの要件

## 対象

整数の和が範囲を超えた場合に、利用者が停止の代わりに失敗を値として処理できるようにする。追加する名前は`checked_add`。[`explicit-wrapping-operations`の要件1.12](../explicit-wrapping-operations/requirements.md#requirement-1-演算の導入と受理する型)の未定義扱いは、この名前に限り以下の規則で置き換える。これ以外の明示的な整数演算には既存仕様を適用する。

## 要件

### 1 呼び出しと標準型

1. When ファイルが同梱`std`を直接importし、同じ整数型の2値を`checked_add(a, b)`に渡す場合, the Cytlus compiler shall 呼び出しを受理し、その整数型を`T`とする`std.Option<T>`を結果の型とする。対象は`i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`。
2. If 呼び出すファイルが同梱`std`を直接importしていない場合, then the Cytlus compiler shall `checked_add`の名前の位置に、同梱`std`が必要であることを診断し、Cを出力しない。`std`がローカル`std.cyt`を選ぶ場合、または別ファイルだけがimportしている場合も同じ規則を適用する。
3. When 呼び出しの結果を`std.Option<T>`として格納、受け渡し、またはmatchする場合, the Cytlus compiler shall 同じ型引数で構築した標準`std.Option<T>`と同じ型として扱う。
4. If `checked_add`を呼び出さず値として参照した場合, then the Cytlus compiler shall 既存の値の名前解決に従って診断し、Cを出力しない。

### 2 実引数の型

1. When 整数リテラルを含み型が未確定の整数式を渡す場合, the Cytlus compiler shall もう一方の確定した整数型に合わせる。両方の型が未確定なら、呼び出し位置で要求された標準`std.Option<T>`の`T`が整数型であればその型を使い、それ以外では`i32`を使う。
2. If 引数の個数が2個でない、型が整数でない、または両引数の整数型が異なる場合, then the Cytlus compiler shall 違反箇所を診断し、Cを出力しない。型が異なる引数を暗黙に整数変換しない。
3. If リテラル自体が引数の整数型に収まらない場合, then the Cytlus compiler shall 既存のリテラル診断を出し、Cを出力しない。

### 3 加算と実行時の動作

1. When 数学的な和が`T`で表現できる場合, the Cytlus compiler shall その和を持つ`std.Option::<T>::Some(sum)`と同じ値を返す。
2. When 数学的な和が`T`の範囲を超える場合, the Cytlus compiler shall `std.Option::<T>::None()`と同じ値を返し、その加算で停止しない。符号付き整数では上限と下限を扱う。
3. When 呼び出しを評価する場合, the Cytlus compiler shall 左引数から右引数の順に各1回評価する。引数の評価が停止した場合は、既存の評価順序と停止の規則に従う。結果を捨てる場合にも引数の副作用を保つ。
4. When hostedまたはfreestandingの標準Cを生成する場合, the Cytlus compiler shall 同じ整数型・同じ引数から同じ結果を得る。Cの符号付き整数オーバーフローに挙動を依存させない。

### 4 既存機能との互換性

1. When 通常の`+`、`wrapping_*`または`checked_add`以外の予約済み演算名を使う場合, the Cytlus compiler shall 既存の受理条件、評価、結果と診断を維持する。
2. When 既存の入力が`checked_add`を参照しない場合, the Cytlus compiler shall 生成Cと診断を維持する。同梱`std`を利用していても、新しい加算のためだけの宣言を生成Cに出力しない。
