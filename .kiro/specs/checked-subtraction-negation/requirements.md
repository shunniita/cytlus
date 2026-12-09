# checked_subとchecked_negの要件

## 対象

整数の減算と符号反転を受け付け、結果を標準 `std.Option<T>` で返す。従来の未定義扱いを `checked_sub` と `checked_neg` の2名に限って置き換える。[折り返し演算の要件1.12](../explicit-wrapping-operations/requirements.md#requirement-1-演算の導入と受理する型)・[検査付き加算の要件4.1](../checked-addition/requirements.md#4-既存機能との互換性)

## 要件

### 1 呼び出しと標準型

1. When 呼び出すファイルが同梱 `std` を直接importし、同じ型の整数2値を `checked_sub(a, b)` に渡す場合, the Cytlus compiler shall 引数と同じ整数型 `T` の `std.Option<T>` を返す。対象は `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`。
2. When 呼び出すファイルが同梱 `std` を直接importし、符号付き整数1値を `checked_neg(a)` に渡す場合, the Cytlus compiler shall 引数と同じ整数型 `T` の `std.Option<T>` を返す。対象は `i8`、`i16`、`i32`、`i64`。
3. If 呼び出すファイルが同梱 `std` を直接importしていない場合, then the Cytlus compiler shall いずれの呼び出しも名前位置で診断し、同梱版を直接importする必要を示す。完全一致するローカル `std.cyt` が選ばれた場合と、別ファイルだけが同梱版をimportしている場合も同じとする。
4. When 結果を `std.Option<T>` として格納、受け渡し、またはmatchする場合, the Cytlus compiler shall 同じ型引数で構築した同梱型と同一として扱う。同名の利用者定義型との暗黙変換は行わない。
5. If `checked_sub` または `checked_neg` を呼び出さず値として使う場合, then the Cytlus compiler shall 既存の値の名前解決に従って診断する。内蔵の呼び出しは無修飾の名前に限り、修飾付きの参照は既存の名前解決に従う。

### 2 実引数の型

1. When `checked_sub` の片方が型の未確定な整数式で、もう一方が確定した整数型の場合, the Cytlus compiler shall もう一方の確定した整数型を使う。両方が未確定なら、呼び出し位置で要求される同梱 `std.Option<T>` の `T` が整数型ならその型を使い、それ以外では `i32` を使う。
2. When `checked_neg` の引数が型の未確定な整数式の場合, the Cytlus compiler shall 呼び出し位置で要求される同梱 `std.Option<T>` の `T` が整数型ならその型を使い、それ以外では `i32` を使う。その結果が符号なし整数型であれば、符号付き整数を要求する規則に従って拒否する。
3. If 引数が規定の個数と異なる、整数以外の値を渡す、`checked_sub` の2値の整数型が異なる、または `checked_neg` に符号なし整数を渡す場合, then the Cytlus compiler shall 違反箇所を診断し、Cを出力しない。暗黙の整数変換は行わない。
4. If リテラル自体が決定した整数型の値域に収まらない場合, then the Cytlus compiler shall 既存の値域診断を出し、Cを出力しない。

### 3 結果と評価

1. When 数学的な差 `a - b` または符号を反転した値 `0 - a` が型 `T` に収まる場合, the Cytlus compiler shall その値を持つ `std.Option::<T>::Some(value)` を返す。
2. When 数学的な結果が `T` の値域から外れる場合, the Cytlus compiler shall `std.Option::<T>::None()` を返す。符号なし減算の下限超過および符号付き最小値の符号反転も含む。
3. When 新しい演算を呼び出す場合, the Cytlus compiler shall 引数を左から右へ各1回評価する。符号反転の引数も1回だけ評価する。引数側で停止した場合は通常の評価規則に従い、結果を捨てる場合も引数の副作用を保つ。
4. When hostedまたはfreestandingの標準Cを生成する場合, the Cytlus compiler shall 両profileで同じ結果を得る。生成Cは符号付き整数オーバーフローに依存せず、この2演算の結果を得るためだけに停止入口を要求しない。

### 4 既存機能との互換性

1. When 既存の `+`、二項・単項の `-`、`wrapping_*`、`checked_add`、または今回の対象外の予約名を使う場合, the Cytlus compiler shall 既存の受理条件、評価、結果、診断を維持する。
2. When 既存の入力が今回の2名を参照しない場合, the Cytlus compiler shall 生成Cと診断を維持する。同梱型や `checked_add` を使っていても、新しい演算のためだけの宣言を出力しない。
