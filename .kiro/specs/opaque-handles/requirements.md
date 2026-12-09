# opaque-handles の要件

## はじめに

既存のCライブラリには、ライブラリだけが中身を知るポインターで資源を渡すAPIがある。Cytlusの開発者がその資源を受け取り、必要な間だけ借りて操作し、最後にCの解放関数へ渡せるようにする。資源の生成に失敗した場合は、Cytlusの `std.Option` で分岐できるようにする。

## 対象範囲

- 初版では、不透明型の宣言、ローカル束縛、Cytlusの通常関数での受け渡し、外部C関数での所有の移動と借用を扱う。
- 不透明型の直接構築、フィールドアクセス、比較、整数変換、ポインター演算は初版の対象外とする。配列や構造体への格納は、型引数や入れ子の型を経由する場合も対象外とする。Cytlus関数をCへ公開するときの不透明型のABIと、CへNULLを渡す引数も初版の対象外とする。
- Cライブラリは既存のC ABIと宣言した所有・借用の契約を守る。C側の資源の内部表現と解放方法はライブラリが決める。

## 要件

### 要件 1 不透明型を宣言する

#### 受け入れ条件

1. When ソースに `extern "C" type T;` と宣言したとき, the Cytlus Compiler shall 中身の宣言を求めず、`T` を名前で指定できる型として受け付ける。
2. When 異なる不透明型を外部C関数やCytlus関数の引数に渡したとき, the Cytlus Compiler shall 型の不一致を報告する。
3. When 不透明型の受け渡しを含むプログラムのCを出力したとき, the Cytlus Compiler shall C側で資源の完全な型定義を公開せずに、対応する不完全なCの構造体へのポインターをヘッダーの関数宣言と互換な形で受け渡せるようにする。

### 要件 2 所有を移し、必要な間だけ借りる

#### 受け入れ条件

1. When 所有する `T` を別のローカル束縛へ移すか、Cytlusの通常関数で値として渡すか返すとき, the Cytlus Compiler shall 既存の所有値と同じ移動規則を適用する。
2. When `extern "C" fn` の仮引数型 `T` に所有値を渡すとき, the Cytlus Compiler shall 対応するCの `T *` を渡し、C側へ所有を移す。
3. When `extern "C" fn` の仮引数型 `&T` に共有借用を渡すとき, the Cytlus Compiler shall 対応するCの `const T *` を渡す。
4. When `extern "C" fn` の仮引数型 `&mut T` に可変借用を渡すとき, the Cytlus Compiler shall 対応するCの `T *` を渡す。
5. When Cytlusの通常関数または外部C関数に不透明型の借用を渡したとき, the Cytlus Compiler shall 既存の参照のスコープと共有・排他の検査を適用する。C側がポインターを保持できる期間は呼び出し中に限る。
6. If 移動後の束縛を再初期化せずに使用したり、同じ値を再び解放関数に渡したり、借用が有効な間に所有を移したりしたとき, then the Cytlus Compiler shall 該当箇所をコンパイルエラーにする。
7. When 所有値を保持するスコープを出るか、値を上書きしたとき, the Cytlus Compiler shall 既存の所有値と同じ規則を適用する。解放には利用者が明示した関数呼び出しや `defer` を使い、解放漏れはコンパイルエラーの理由にしない。

### 要件 3 NULLを返し得るC関数を呼ぶ

#### 受け入れ条件

1. When 外部C関数の戻り型に `std.Option<T>` を指定し、`T` が不透明型のとき, the Cytlus Compiler shall C側の関数を `T *` を返す関数として呼び出す。
2. When そのC関数がNULLを返したとき, the Cytlus Compiler shall Cytlus側に `None` を返す。
3. When そのC関数が有効なポインターを返したとき, the Cytlus Compiler shall Cytlus側に資源の所有値を入れた `Some` を返す。利用者は既存の `match` で値を取り出せる。
4. When 外部C関数を戻り型 `T` で宣言したとき, the Cytlus Compiler shall C側が有効なポインターを返す契約のもとで、結果を所有値として扱う。
5. If `std.Option<T>` の値を取り出さずに、`T`、`&T`、`&mut T` のいずれかを取る関数に渡したとき, then the Cytlus Compiler shall 引数の型が合わないことを報告する。
6. If `std.Option<T>` を外部C関数の仮引数または `#[export]` 関数の境界に指定したとき, then the Cytlus Compiler shall その宣言をコンパイルエラーにする。

### 要件 4 初版の対象外の操作を診断する

#### 受け入れ条件

1. If 不透明型の値を直接構築するか、不透明型のフィールドにアクセスしたとき, then the Cytlus Compiler shall その操作をコンパイルエラーにする。
2. If 不透明型の値を比較するか、整数との間で変換するか、実体を参照外ししたりポインター演算をしたりしたとき, then the Cytlus Compiler shall その操作をコンパイルエラーにする。
3. If 配列の要素型または構造体のフィールド型が、型引数の具体化後に不透明型そのものか不透明型の値を含む型になったとき, then the Cytlus Compiler shall 直接の型指定、汎用型の具体化、入れ子の型のいずれでもコンパイルエラーにする。例えば `T` を不透明型とした `Box<T>`（`Box<U>` が `U` 型のフィールドを持つ場合）や、`std.Option<T>` をフィールドに持つ構造体を拒否する。ローカル束縛や通常関数での `std.Option<T>` の受け渡しには要件 3 の規則を適用する。
4. If 不透明型の借用をローカルに保存するか、関数の戻り値にしたとき, then the Cytlus Compiler shall 既存の参照規則に従って拒否する。
5. If 不透明型またはその参照を `#[export]` 関数の境界に指定したとき, then the Cytlus Compiler shall その宣言をコンパイルエラーにする。

### 要件 5 Cライブラリと組み合わせて検証する

#### 受け入れ条件

1. When C連携の合格条件を実行したとき, the C interop acceptance suite shall 固定のCヘッダーとライブラリを使い、`handle_lifecycle` で生成、共有借用、可変借用、明示的な解放が成功し、解放後の生存数が0になることを確かめる。
2. When C連携の合格条件を実行したとき, the C interop acceptance suite shall `handle_create_failure` でCのNULLを `None` として処理し、生存数が0であることを確かめる。
3. When 初版の実装が完了したとき, the C interop acceptance suite shall 両シナリオを必須として実行する。文書と完了仕様の記録にも反映する。
4. The validation suite shall 既存のC連携のWindowsとLinuxの構成で両シナリオを実行し、二重解放、移動後の使用、借用中の解放をそれぞれコンパイル時に拒否することを確かめる。
