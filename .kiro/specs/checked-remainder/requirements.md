# checked_remの要件

## 対象

同じ固定幅整数型の2値から剰余を求め、標準 `std.Option<T>` で返す。従来の未定義扱いを `checked_rem` に限り置き換える。[折り返し演算の要件1.12](../explicit-wrapping-operations/requirements.md#requirement-1-演算の導入と受理する型)・[既存の検査付き除算の互換性要件](../checked-division/requirements.md#4-既存機能との互換性)

## 要件

### 1 呼び出しと標準型

1. When 呼び出すファイルが同梱 `std` を直接importし、同じ整数型の2値を `checked_rem(a, b)` に渡す場合, the Cytlus compiler shall 同じ整数型 `T` の `std.Option<T>` を返す。対象は `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`。
2. If 呼び出すファイルが同梱 `std` を直接importしていない場合, then the Cytlus compiler shall 名前位置で同梱版を直接importする必要を診断し、Cを出力しない。完全一致するローカル `std.cyt` が選ばれた場合と、別ファイルだけがimportしている場合も同じとする。
3. When 結果を標準 `std.Option<T>` として格納、受け渡し、またはmatchする場合, the Cytlus compiler shall 同じ型引数で構築した同梱型と同一として扱う。同名の利用者定義型との暗黙変換はしない。
4. If 名前を呼び出さず値として使う、または修飾付きの名前として使う場合, then the Cytlus compiler shall 既存の名前解決に従う。内蔵演算として受理するのは無修飾の呼び出しに限る。

### 2 実引数の型

1. When 片方が型の未確定な整数式で、もう一方が確定した整数型の場合, the Cytlus compiler shall もう一方の整数型を使う。両方が未確定なら、呼び出し位置で要求される同梱 `std.Option<T>` の `T` が整数型であればその型を使い、それ以外では `i32` を使う。
2. If 引数が2個でない、非整数の値を渡す、または2値の整数型が異なる場合, then the Cytlus compiler shall 違反箇所を診断し、Cを出力しない。暗黙の整数変換はしない。
3. If リテラル自体が決定した整数型の値域に収まらない場合, then the Cytlus compiler shall 既存の値域診断を出し、Cを出力しない。

### 3 結果と評価

1. When 除数が0以外で、0方向に丸めた数学的な商 `q` が型 `T` に収まる場合, the Cytlus compiler shall 剰余 `a − q × b` を持つ `std.Option::<T>::Some(value)` を返す。符号付きの非ゼロの剰余は被除数と同じ符号になる。
2. When 除数が0、または符号付き最小値を `-1` で割って商が値域を外れる場合, the Cytlus compiler shall `std.Option::<T>::None()` を返す。この規則はリテラル、整数定数式、実行時に求めた引数に適用する。
3. When 呼び出しを評価する場合, the Cytlus compiler shall 引数を左から右へ各1回評価する。引数の計算で停止したときは通常の評価規則に従い、結果を捨てる場合も両引数の副作用を保つ。
4. When hostedまたはfreestandingの標準Cを生成する場合, the Cytlus compiler shall 両profileで同じ結果を得る。Cで除数が0の剰余や符号付き整数オーバーフローに依存せず、剰余の検査と計算だけのために停止入口を要求しない。

### 4 既存機能との互換性

1. When 通常の整数演算、`wrapping_*`、既存の `checked_add`、`checked_sub`、`checked_neg`、`checked_mul`、`checked_div`、または他の予約名を使う場合, the Cytlus compiler shall 既存の受理条件、評価、結果、診断を維持する。
2. When 既存の入力が `checked_rem` を参照しない場合, the Cytlus compiler shall 生成Cと診断を維持する。同梱型や既存の検査付き演算を使う入力にも、剰余用の宣言を追加しない。
