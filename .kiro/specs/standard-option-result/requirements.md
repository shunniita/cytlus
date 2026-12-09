# 標準OptionとResultの要件

## 対象

Cytlusの利用者は、値が無い場合や処理が失敗した場合を型で表現するたびに、型引数付きenumを自分で定義している。標準の2型をimportし、通常の関数から返した値を既存のmatchで処理できるようにする。

本書の標準型は、同梱モジュールに宣言された`Option`と`Result`を指す。ローカルの`std.cyt`に解決された場合は、そのファイルの宣言を適用する。

`import std;`に対応する同名ファイルが無い場合に限り、[module-importsの要件1.1と1.5](../module-imports/requirements.md#requirement-1-importの宣言とmoduleの読み込み)に同梱モジュールへの解決規則を加える。その他のimport、型引数、moveと参照、C境界は既存仕様に従う。汎用関数、型推論、型のメソッド、`?`、`errdefer`、`checked_*`は後続で扱う。

## 要件

### 1 標準モジュールへのアクセス

1. When 入力ファイルが`import std;`を宣言し、コンパイラがrootと同じディレクトリに完全一致する`std.cyt`が無いことを確認した場合, the Cytlus compiler shall 別途ファイルの配置を求めず、同梱の標準モジュールをそのファイルから利用できるようにする。大小文字の異なるファイル名は完全一致に含めない。
2. When rootと同じディレクトリに完全一致する`std.cyt`がある場合, the Cytlus compiler shall `import std;`を従来どおりそのファイルへ解決し、読込・構文・意味の失敗を従来の規則で報告する。
3. If ファイルが`std`を直接importせずに標準型を参照した場合, then the Cytlus compiler shall 既存の未解決名の規則で診断する。別のmoduleが`std`を利用している場合にも同じ規則を適用する。
4. When 2つ以上のファイルが同梱の標準モジュールをimportした場合, the Cytlus compiler shall それらのファイルで同じ型引数を持つ標準型を同一の型として扱う。
5. When 利用者が`Option`、`Result`、`Some`、`None`、`Ok`、`Err`という名前を既存の規則に従って宣言した場合, the Cytlus compiler shall 標準型の導入を理由とする予約名の診断を出さない。
6. If `import std;`に対応するファイルの有無を確認できない場合, then the Cytlus compiler shall importの位置へ探索失敗を診断し、Cを生成しない。

### 2 値の構築と分岐

1. When 利用者が`std.Option<T>`を使う場合, the Cytlus compiler shall payloadを1件持つ`Some(T)`とpayloadを持たない`None`を提供する。
2. When 利用者が`std.Result<T, E>`を使う場合, the Cytlus compiler shall 型`T`のpayloadを1件持つ`Ok(T)`と型`E`のpayloadを1件持つ`Err(E)`を提供する。
3. When 利用者が`std.Option::<T>::None()`など既存の型引数付きenumの構築構文を使う場合, the Cytlus compiler shall 指定したvariantとpayloadからその具体型の値を構築する。
4. When 利用者が`std.Option::Some(value)`など既存の修飾pattern構文で分岐する場合, the Cytlus compiler shall match対象の具体型からpayload型を決め、通常の網羅性検査を行う。
5. If 型引数の個数、payloadの型または個数、patternの宣言元が合わない場合, then the Cytlus compiler shall 該当箇所を診断し、Cを生成しない。

### 3 既存の型規則とC出力

1. When 標準型をネストし、通常関数の引数または返却値に使う場合, the Cytlus compiler shall 同じ形の利用者定義enumと同じ型規則を適用する。型引数の順序と宣言元を型同一性に含める。
2. When 標準型の具体化にmove型のpayloadを含む場合, the Cytlus compiler shall 既存のmove分類、所有match、観察match、deferの規則を適用する。実行時に選んだvariantでmove分類を変えない。
3. If 標準型を外部C関数またはC公開関数のABIに使った場合, then the Cytlus compiler shall 既存のenumをC ABIに使った場合と同様に診断し、Cを生成しない。
4. When hostedとfreestandingのどちらかで標準型を使ったプログラムを変換する場合, the Cytlus compiler shall 各variantに対応する値と分岐を保つ標準Cを生成する。標準型のためにヘッダーや実行時ライブラリを追加で要求しない。
5. When 同梱のモジュールを使うプログラムに標準型の到達可能な使用が無い場合, the Cytlus compiler shall 標準型の定義を生成Cに出力しない。
6. When 既存のプログラムの入力ファイルに`import std;`が無い場合, the Cytlus compiler shall 既存の生成Cと診断を維持する。
