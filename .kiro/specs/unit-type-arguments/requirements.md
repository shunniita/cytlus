# unit-type-argumentsの要件

## Project Description (Input)
Cytlus で成功時に渡すデータがない処理を表すため、利用者は `Result<Unit, E>` を返し、呼び出し側で `?` を使って失敗を伝播したい。現状は `Unit` を型引数に指定できず、戻り値を省略した関数の呼び出しも値として渡せない。

`Unit` を型引数として認め、`()` と戻り値を省略した関数の呼び出し `u()` をどちらも `Unit` の値にする。`id(())` と `id(u())` はともに `T = Unit` と推論する。代入文は引き続き値を持たない。出力関数そのものは後続の `io-print` で扱う。

## はじめに

成功時に付け加える情報がない処理でも、成功と失敗を区別したい。`std.Result<Unit, E>` なら、成功は `Ok(())`、失敗は `Err(e)` で表せる。呼び出し側は `write(x)?;` と書いて、成功したときだけ次の処理に進める。ここで `write` は利用者が定義する関数とする。

## 対象範囲

- [v0.2 の第2項](../../steering/roadmap.md) として、型名に `Unit`、唯一の値の表記に `()` を使う。本文中の `u` は戻り値を省略した関数、`id` は `fn id<T>(x: T) -> T { return x; }` とする。
- この仕様を実装した版から、[型引数推論の要件3.4](../generic-type-argument-inference/requirements.md) のうち、戻り型が `Unit` の呼び出しを値なしとする規則を要件1・3で置き換える。関数そのものを型引数の推論に使わない規則は維持する。
- [io-print](../io-print/requirements.md) がこの仕様の値とエラー伝播を使う。出力関数の追加、型引数の部分指定、空タプルの導入、参照や関数型の利用範囲の拡張、C向けの新しい公開型は対象外とする。

## 要件

### 要件1 値と引数の個数を区別する

**目的**　利用者は、処理を実行した結果を、追加のデータがなくても別の関数に渡せる。

#### 受け入れ基準

1. When 式の位置に `()` がある, the Cytlus compiler shall これを型 `Unit` の唯一の値として受理する。
2. When 戻り型を省略した関数または `-> Unit` と宣言した関数が正常に戻る, the Cytlus compiler shall 呼び出しの結果を `()` と同じ値として扱う。
3. When 呼び出しの引数を検査する, the Cytlus compiler shall `f()` を引数なし、`f(())` を引数1個として扱い、宣言と個数が異なれば呼び出し位置で診断する。
4. If 通常の代入または複合代入を値の位置に書いた, then the Cytlus compiler shall 括弧の有無や期待型にかかわらずその代入を拒否し、式文とC形式の `for` の初期化節・更新節での既存の使い方は維持する。
5. If 型名やパターンの位置に単独の `()` を書いた, then the Cytlus compiler shall その位置で診断する。引数なしの関数や中身のない列挙子の括弧にはこの制限を適用しない。

### 要件2 値を格納して返す

**目的**　利用者は、直接書いた `Unit` と型引数を置換して得た `Unit` を同じように使える。

#### 受け入れ基準

1. When 通常の関数の仮引数、ローカル変数、構造体のフィールド、列挙子の中身、固定長配列やタプルの要素に `Unit` を指定する, the Cytlus compiler shall それぞれの位置で `Unit` の値を受け渡しできるようにする。
2. When `let x = u();` のように初期値が `Unit` で型注釈がない, the Cytlus compiler shall 変数の型を `Unit` とし、その値を読み出せるようにする。
3. When 戻り型が省略または `Unit` の関数で `return ();` または `return u();` のように `Unit` の値を返す, the Cytlus compiler shall 式を評価してから関数を終了する。値を書かない `return;` と関数末尾への到達も、`Unit` の値を返す終了として認める。戻り型が `Unit` でない関数（generic関数の `T` と無名関数を含む）の `return;` は拒否する。
4. If 値の受け渡しで一方が `Unit`、他方が異なる具体的な値型である, then the Cytlus compiler shall 暗黙に値を捨てたり補ったりせず、型の不一致を診断する。
5. When `if` 式または `match` 式に値を返す経路があり、そのすべてが `Unit` の値を返す, the Cytlus compiler shall 分岐の網羅性など既存の条件を満たせば式全体を `Unit` の値として扱う。

### 要件3 型引数を明示または推論する

**目的**　利用者は、データの有無にかかわらず同じ汎用の型と関数を使える。

#### 受け入れ基準

1. When 構造体・列挙型・関数の型引数に `Unit` を明示する, the Cytlus compiler shall 他の型引数と同じく宣言順に置換し、`Box<Unit>` のフィールド `T` や `[T; N]` の要素にも要件2を適用する。
2. When 実引数が `Unit` の値で対応する仮引数が `T` である, the Cytlus compiler shall `id(())` と `id(u())` のどちらでも `T = Unit` と推論し、`id::<Unit>` に同じ値を渡した場合と同じ結果にする。
3. When 既存の推論対象の型の中に `Unit` が現れる, the Cytlus compiler shall 例えば仮引数 `std.Option<T>` と実引数 `std.Option<Unit>` の照合でも `T = Unit` と推論する。
4. If 同じ型仮引数に `Unit` と別の型が要求される, then the Cytlus compiler shall その矛盾を呼び出し箇所で診断し、Cを出力しない。
5. If 有効な実引数だけでは型引数の情報が不足する, then the Cytlus compiler shall 戻り値の期待型が `Unit` でも `Unit` を既定値にせず、従来どおり明示を求める。
6. If 代入を `id(x = y)` のように渡す, then the Cytlus compiler shall 明示指定した場合と同じく代入の位置で拒否し、その代入だけが原因の推論失敗を重ねて報告しない。

### 要件4 コピーと等値比較で副作用を保つ

**目的**　利用者は、値が1種類しかない場合も処理の実行順を予測できる。

#### 受け入れ基準

1. The Cytlus compiler shall `Unit` が組み込みの `Copy` と `Eq` を満たすと判定し、同じ値の再利用を認める。格納先の型のコピー可否には既存の要素型と `#[move]` の規則を適用する。
2. When `Unit` 同士の比較で両辺の評価が完了する, the Cytlus compiler shall 直接の比較でも `T: Eq` を通じた比較でも `==` の結果を真、`!=` の結果を偽にする。
3. If `Unit` に組み込みの `Ord` 境界、順序比較、算術演算または条件式の真偽値を要求する, then the Cytlus compiler shall その要求を満たさないと診断する。
4. When 呼び出しの実引数、比較の両辺、格納する要素に `Unit` を返す処理がある, the Cytlus compiler shall 結果を使わない場合も各式を左から順に1回ずつ評価し、早期返却やトラップが起きたら後続の式を評価しない。

### 要件5 成功と失敗を区別して伝播する

**目的**　利用者は、成功側で値を使わない処理でも失敗を呼び出し元へ返せる。

#### 受け入れ基準

1. When `std.Result::<Unit, i32>::Ok(())` や `std.Option::<Unit>::Some(())` を構築する, the Cytlus compiler shall 中身を1個持つ値として受理し、`Ok()` や `Some()` のように中身を省略した構築は引数不足として診断する。
2. When `std.Result<Unit, E>` または `std.Option<Unit>` を既存の列挙子パターンで照合する, the Cytlus compiler shall 成功側を `std.Result::Ok(_)` や `std.Option::Some(_)` で選べるようにし、中身を変数に束縛した場合は型を `Unit` とする。
3. When 関数の戻り型が同じエラー型の `std.Result` または入力と同じく `std.Option` で、既存の伝播条件を満たす `?` の入力が `Ok(())` または `Some(())` である, the Cytlus compiler shall 入力を1回評価して `Unit` の値を取り出し、式文なら次の文へ進み、値の位置ならその値を渡す。成功した `?` の位置では後始末を開始しない。
4. When 要件5.3と同じ伝播条件の下で入力が `Err(e)` または `None()` である, the Cytlus compiler shall 入力を1回評価し、後続の通常処理を行わずに失敗を返す。`Err` では登録済みの `defer` と `errdefer`、`None()` では登録済みの `defer` を、同じ失敗を明示的に返す場合と同じ順序で実行する。`std.Result<T, Unit>` の `Err(())` もそのまま伝播する。
5. If `u()?` や `()?` のように `Unit` 自体に `?` を使うか、伝播先の型が既存の条件を満たさない, then the Cytlus compiler shall 伝播できないことを診断する。
6. If `match (()) { _ => 0 }` のように `Unit` 自体を照合対象にする, then the Cytlus compiler shall 既存の照合対象型の制限に従って拒否する。要件5.2のように列挙子の中身を照合する場合はこれに含めない。

### 要件6 Cとの境界を維持する

**目的**　利用者は、既存のC側の宣言や呼び出し方を変えずにCytlus内で `Unit` を使える。

#### 受け入れ基準

1. When `extern "C"` または `#[export]` の関数が戻り型を省略するか `Unit` を返す, the Cytlus compiler shall C側の戻り型を従来どおり `void` とし、引数なしの宣言も従来の `(void)` のままにする。
2. If Cに公開する関数の引数や `#[repr(C)]` のフィールドに `Unit` を直接または格納する型を通じて含める, then the Cytlus compiler shall 公開できない位置を診断し、Cを出力しない。
3. When 既存の対応環境で `Unit` を格納・受け渡しする適格なプログラムを変換する, the Cytlus compiler shall 各環境の対応C規格でコンパイルでき、実行時に要件1から5の結果と副作用を保つCを出力する。
