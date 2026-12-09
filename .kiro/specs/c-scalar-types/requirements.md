# Cの整数型

## Project Description (Input)
Cytlusを使う開発者は、既存のCライブラリの `int`・`size_t` などを使う関数を、C側にラッパーを書かずに呼び出したい。また、`#[export]` 関数をCの整数型の引数と戻り値で公開したい。

現状のCytlusは、外部C関数と `#[export]` 関数の境界で、固定幅整数（`i8`〜`i64`・`u8`〜`u64`）・`bool`・`#[repr(C)]` structしか受け渡せない。`int` の幅はCの処理系で決まるため、`i32` で宣言すると、型の食い違いをCのコンパイラが検出できず、移植先で壊れる。参照は8つの固定幅整数型と `#[repr(C)]` structに限られ、`int *` の出力引数（合格用ライブラリの `cia_divide`）を表せない。

この仕様では、roadmapのC連携の2番目として、`size_t` と `char`・`short`・`int`・`long`・`long long`（各 `unsigned` を含む）を、`extern "C" fn` と `#[export]` の宣言だけで使える型にする。計算には固定幅整数へ変換させ、値が収まらない変換はtrapする。汎用の `usize` は導入しない。外部関数の引数では、C の `int` などへの可変参照を `int *` として渡せるようにする（`c-interop-acceptance` の設計「後続の仕様への求め」）。完了の変更で、`error_code_success`・`error_code_failure` を必須のシナリオに切り替え、`tests/c_interop/completed-specs.txt` と `docs/C_INTEROP_ACCEPTANCE.md` の状態の表を同じ変更で更新する。

## 背景

2026-12-06に利用者が次を決めた。

- 型の名前は、`size_t` だけCの綴りのままにし、ほかは `c_int` のように `c_` を付ける。
- Cの整数型は、Cとやりとりする場所にだけ使い、通常の使い方は制限する。値はCから受け取ったら固定幅整数へ変換して使い、Cへ渡す直前に固定幅整数から変換する。
- `#[repr(C)]` structのfieldには使えないようにする。後から認めても既存のプログラムは壊れないが、認めた後で取り消すと壊れるため。fieldで認めるかは、使いたいCライブラリが出てきたら後続の仕様で決める。

## 用語

- **Cの整数型**: 次の12の型。括弧内は対応するCの型。`c_char`（`char`）、`c_schar`（`signed char`）、`c_uchar`（`unsigned char`）、`c_short`（`short`）、`c_ushort`（`unsigned short`）、`c_int`（`int`）、`c_uint`（`unsigned int`）、`c_long`（`long`）、`c_ulong`（`unsigned long`）、`c_longlong`（`long long`）、`c_ulonglong`（`unsigned long long`）、`size_t`（`size_t`）。幅と、`c_char` の符号の有無は、生成したCをコンパイルするC処理系が決める。
- **C境界**: `extern "C" fn` と `#[export]` 関数の引数と戻り値。
- **固定幅整数**: `i8`・`i16`・`i32`・`i64`・`u8`・`u16`・`u32`・`u64`。
- **変換**: `as` による型の変換。
- **規格の最小範囲**: Cの規格が各型について全ての処理系に保証する値の範囲（例: `int` は-32767から32767）。

## Boundary Context

- **In scope**:
  - Cの整数型の12の名前と、C境界の引数と戻り値での使用
  - Cの整数型のローカル変数（宣言、代入、複写）
  - Cの整数型と固定幅整数の間、およびCの整数型どうしの変換と、値が収まらないときのtrap
  - 外部C関数の引数での、Cの整数型への参照（`&T`・`&mut T`）
  - hostedとfreestandingの両方の出力
  - 合格シナリオ `error_code_success`・`error_code_failure` の必須への切り替えと、進み具合の文書の更新
- **Out of scope**:
  - `usize`・`isize` などの汎用の大きさの型、`ptrdiff_t`・`ssize_t`・`intptr_t`・`wchar_t` など、上の12以外のCの型
  - Cの整数型どうし、またはCの整数型を含む算術・比較・ビット演算、`match` のパターン、リテラルの接尾辞
  - 通常の関数の引数と戻り値、structのfield（`#[repr(C)]` を含む）、配列・タプル・`Option` などの要素や型引数、定数でのCの整数型の使用
  - `#[export]` 関数の引数と、C境界の戻り値での参照
  - 浮動小数点数の型（`c-float-boundary`）、`c_char` のスライスやバッファ（`c-buffers-and-strings`）、コールバックの型（`c-callbacks`）
- **Adjacent expectations**:
  - `c-buffers-and-strings` は、この仕様で入れる `c_char` を要素型として使う
  - `c-callbacks` は、コールバックの引数と戻り値に、この仕様で入れるCの整数型を使う
  - 合格シナリオの切り替えは、`c-interop-acceptance` の「後続仕様の完了時」の手順に従う

## Requirements

### Requirement 1: Cの整数型の名前

**Objective:** As a Cytlusの開発者, I want Cの宣言と同じ型をCytlusの宣言に書けること, so that Cの処理系ごとに幅が変わる型を、幅を決め打ちせずに受け渡せる

#### Acceptance Criteria

1. The Cytlus Compiler shall 用語に挙げた12の名前を、組み込みの型の名前として受け付ける
2. If ユーザーがstruct・enumなどの型を、12の名前のいずれかで宣言したとき, then the Cytlus Compiler shall その宣言を、名前が予約されていることを示すコンパイルエラーにする
3. The Cytlus Compiler shall Cの整数型を、どの固定幅整数とも、またCの整数型どうしでも別の型として扱い、変換を書かずに互いの値を使う箇所をコンパイルエラーにする
4. The Cytlus Compiler shall `usize`・`isize` を型として受け付けない現在の扱いを変えない

### Requirement 2: C境界で受け渡す

**Objective:** As a Cytlusの開発者, I want Cの整数型を外部C関数と公開関数の引数と戻り値に使えること, so that Cライブラリの宣言をそのままCytlusに書け、Cから呼ばれる関数をCの型で公開できる

#### Acceptance Criteria

1. The Cytlus Compiler shall `extern "C" fn` と `#[export]` 関数の引数と戻り値に、Cの整数型を受け付ける
2. The Cytlus Compiler shall 生成したCで、C境界のCの整数型の引数と戻り値を、対応するCの型として宣言する
3. When Cytlusのプログラムが、Cの整数型の引数を持つ外部C関数を呼んだとき, the 生成したプログラム shall 渡した値をCの関数がそのまま受け取り、Cの関数が返した値をCytlusの側でそのまま受け取る
4. When Cの関数が、Cの整数型の引数を持つ `#[export]` 関数を呼んだとき, the 生成したプログラム shall Cが渡した値をCytlusの関数がそのまま受け取り、Cytlusの関数が返した値をCの側でそのまま受け取る
5. The Cytlus Compiler shall 生成したCを、hostedとfreestandingのどちらの出力でも、追加の宣言なしにコンパイルできるようにする

### Requirement 3: 外部C関数へ参照で渡す

**Objective:** As a Cytlusの開発者, I want Cの整数型の変数を外部C関数へ参照で渡せること, so that `int *` の出力引数を使うCの関数を、ラッパーなしで呼べる

#### Acceptance Criteria

1. The Cytlus Compiler shall 外部C関数の引数で、Cの整数型への `&T` と `&mut T` を受け付ける
2. The Cytlus Compiler shall 生成したCで、Cの整数型への `&T` を対応するCの型への `const` のpointer、`&mut T` を対応するCの型へのpointerとして宣言する
3. When 外部C関数が `&mut T` で受け取ったpointerを通して値を書いたとき, the 生成したプログラム shall 呼び出しから戻った後で、渡した変数がその値を持つ
4. When 外部C関数がpointerを通して値を書かずに戻ったとき, the 生成したプログラム shall 渡した変数が呼び出し前の値を保つ
5. The Cytlus Compiler shall Cの整数型への参照に、既存の固定幅整数への参照と同じ借用の検査（場所・権限・重なり）を行う
6. If `#[export]` 関数の引数またはC境界の戻り値に、Cの整数型への参照を書いたとき, then the Cytlus Compiler shall それを既存の参照と同じくコンパイルエラーにする

### Requirement 4: 使える場所を限る

**Objective:** As a Cytlusの開発者, I want Cの整数型がCとのやりとりの外へ広がらないこと, so that プログラムの計算は幅の決まった固定幅整数で書かれ、処理系による違いがC境界に閉じる

#### Acceptance Criteria

1. The Cytlus Compiler shall Cの整数型のローカル変数の宣言（型の注釈、または初期化式からの推論）、代入、別の変数への複写を受け付ける
2. If C境界とローカル変数以外の場所（通常の関数の引数と戻り値、structのfield、配列・タプルの要素、型引数、定数）にCの整数型を書いたとき, then the Cytlus Compiler shall その箇所を、Cの整数型はC境界とローカル変数にだけ使えることを示すコンパイルエラーにする
3. If Cの整数型の値に算術・比較・ビット演算の演算子を使ったとき, then the Cytlus Compiler shall その箇所を、固定幅整数へ変換してから計算するよう示すコンパイルエラーにする
4. If Cの整数型の値を `match` の対象にしたとき, then the Cytlus Compiler shall その箇所を、固定幅整数へ変換するよう示すコンパイルエラーにする

### Requirement 5: 固定幅整数との変換

**Objective:** As a Cytlusの開発者, I want Cの整数型と固定幅整数を明示の変換で行き来でき、値が収まらないときは止まること, so that 処理系によって幅が違っても、黙って値が変わらない

#### Acceptance Criteria

1. The Cytlus Compiler shall Cの整数型から固定幅整数へ、固定幅整数からCの整数型へ、およびCの整数型どうしの変換を受け付ける
2. When 変換する値が変換先の型の範囲に収まるとき, the 生成したプログラム shall 値を変えずに変換する
3. If 実行時に、変換する値が変換先の型の範囲に収まらないとき, then the 生成したプログラム shall 既存の整数の変換と同じくtrapする
4. The 生成したプログラム shall 変換の範囲を、生成したCをコンパイルしたC処理系でのCの整数型の幅と符号の有無に従って判定する
5. If 定数を変換し、その値がどの処理系でも変換先の型に収まらないとき（例: 負の値を符号なしの型へ）, then the Cytlus Compiler shall その変換をコンパイルエラーにする
6. When 定数を変換し、その値が変換先の型の規格の最小範囲の外にあるが、ある処理系では収まるとき, the Cytlus Compiler shall その変換を受け付け、実行時に5.3と5.4の判定を行う

### Requirement 6: 合格シナリオを必須にする

**Objective:** As a Cytlusの開発者, I want この仕様の完了で、エラーコードの合格シナリオが必須になること, so that C連携の進み具合が合格条件に反映され、以後の退行を検出できる

#### Acceptance Criteria

1. When この仕様を完了とするとき, the Cytlus Project shall 完了の記録に `c-scalar-types` を加え、`error_code_success` と `error_code_failure` を必須にし、進み具合の文書の状態の表を同じ変更で更新する
2. The Cytlus Project shall `error_code_success` と `error_code_failure` の仮の構文を、この仕様で決めた書き方にそろえる。合格用Cライブラリの宣言と振る舞いは変えない
3. The Cytlus Project shall 新たに必須となったシナリオが、標準検証とCIの全ての実行構成で通ってから、この仕様を完了とする
4. While `c-scalar-types` を必要とし、ほかの仕様も必要とするシナリオがある間, the Cytlus Project shall それらを保留のままにする

### Requirement 7: 処理系ごとの幅の違いを検証する

**Objective:** As a Cytlusの開発者, I want 幅の違う処理系で変換と受け渡しが正しいことを確かめられること, so that 特定の処理系の幅を前提にした誤りを検出できる

#### Acceptance Criteria

1. The Cytlus Project shall 12のCの整数型それぞれについて、外部C関数と `#[export]` 関数の受け渡し、およびその型の最小値と最大値の受け渡しを確かめるテストを、標準検証で実行する
2. The Cytlus Project shall 変換で範囲に収まらない値がtrapすることを、`c_long`・`c_ulong` のように処理系で幅が変わる型を含めて確かめるテストを、標準検証で実行する
3. The Cytlus Project shall 2.1から2.4・3.1から3.4・5.1から5.4のテストを、既存のE2Eと同じ実行構成（Windows x64とLinux x64のgcc・clang、WindowsのMSVC）で実行する

### Requirement 8: 文書

**Objective:** As a Cytlusの利用者, I want Cの整数型の書き方と制限を文書で確かめられること, so that Cライブラリの宣言をCytlusに書き写せる

#### Acceptance Criteria

1. The Cytlus Project shall 言語仕様の文書に、12のCの整数型と対応するCの型、使える場所、変換とtrap、外部C関数への参照の書き方を載せる
2. The Cytlus Project shall 言語仕様の文書に、Cの整数型のfieldを持つCのstructはまだ書けないことを載せ、固定幅整数での代用は処理系によって食い違うため勧めないと明記する
3. The Cytlus Project shall 言語仕様の文書に、Cライブラリの `int` の出力引数を持つ関数を呼ぶ例を載せる
