# c-buffers-and-strings の要件

## はじめに

既存のCライブラリには、バッファの先頭ポインターと長さを別々の引数で受け取るAPIや、NUL終端の `const char*` で文字列を受け取るAPIが多い。Cytlusの開発者が、C側にラッパーを書かずにこれらを呼べるようにする。スライスを渡すと長さはコンパイラが渡し、手で書いた長さとバッファが食い違う誤りを防ぐ。文字列は、NUL終端の文字列としても、読み取り専用のバイト列としても渡せるようにする。

範囲の判断は [workflow-delegation.md](workflow-delegation.md) に記録した。

## 対象範囲

- **対象**:
  - 外部C関数の仮引数の、読み取り専用スライス `&[T]` と可変スライス `&mut [T]`。要素型は8つの固定幅整数型と `c_char` に限る。
  - 長さの仮引数に付ける `#[length_of(スライスの仮引数名)]`。
  - 外部C関数の仮引数としての `str`。NUL終端の文字列として渡す。
  - `str` のバイト列を読み取り専用スライスとして借りる `&s.bytes` と `&s.bytes[a..b]`。
  - バイトリテラル `b'A'`。
  - 配列とスライスの要素型としての `c_char`。
- **対象外**:
  - Cから返る `const char*` の受け取り、文字型、所有する文字列型、`void*`（ロードマップでv0.1の対象外）。
  - `#[export]` 関数のスライス・`str` の仮引数と戻り値。
  - 長さを結び付けないスライス引数。C側が長さを別の手段で知る場合も、このspecでは受け付けない。
  - `c_char` 以外のCの整数型を配列やスライスの要素に使うこと。要件6で追加する位置を除き、`c_char` を使える位置は既存の規則に従う。構造体のフィールドでの使用は後続の候補 `c-scalar-struct-fields` で扱う。
  - リテラルや呼び出し結果などの一時値から直接借りる `&"abc".bytes`。
  - 文字列の部分 `&s[a..b]` を `str` として取り出すこと。
- **隣接する前提**:
  - Cライブラリは、渡された要素数を超えてバッファを読み書きしない。読み取り専用のスライスと `str` で渡した文字列は書き換えない。
  - Cライブラリが共有スライス、可変スライス、`str` のポインターを保持・使用できる期間は、ポインターを受け取った呼び出しの間に限る。
  - 実行時の停止は、既存の整数の検査と同じ停止の入口を使う。hostedでもfreestandingでも動く。

## 要件

### 要件 1 スライスと長さを結び付けて外部C関数を呼ぶ

**目的:** Cytlusの開発者として、ポインターと長さを受け取るC関数にスライスだけを渡したい。バッファと長さの食い違いを起こさないためである。

#### 受け入れ条件

1. When 外部C関数の仮引数に `&[T]` または `&mut [T]` を宣言し、別の仮引数に `#[length_of(その仮引数名)]` を付けたとき, the Cytlus Compiler shall その宣言を受け付ける。
2. When その外部C関数を呼ぶとき, the Cytlus Compiler shall 長さの仮引数を除いた仮引数の順に実引数を受け付ける。
3. When その呼び出しを実行したとき, the Cytlus Compiler shall スライスの先頭要素へのポインターと、スライスの要素数を、宣言した位置のC引数として渡す。
4. When `&[T]` を外部C関数へ渡すとき, the Cytlus Compiler shall 要素を `const` 修飾したポインターとして渡す。`&mut [T]` は `const` のないポインターとして渡す。
5. When 長さ0のスライスを渡したとき, the Cytlus Compiler shall 要素数0と、NULLでない有効なポインターを渡す。部分範囲から作った長さ0のスライスでは、基底（配列、スライス、文字列のバイト列）の該当位置を指すポインターとする。
6. When 長さの仮引数の型を、8つの固定幅整数型またはCの整数型の値にしたとき, the Cytlus Compiler shall その型で長さを渡す。
7. If スライスの要素数が長さの仮引数の型に収まらないとき, the Cytlus Compiler shall そのスライスの実引数を評価した時点で、既存の整数の検査と同じ経路で実行を停止する。後続の実引数は評価せず、C関数も呼ばない。
8. When 1つの外部C関数に複数のスライスの仮引数があるとき, the Cytlus Compiler shall それぞれに長さの仮引数を1つずつ結び付けて受け付ける。長さの仮引数は、対応するスライスの仮引数の前にも後にも置ける。
9. When 既存のスライスの作り方で実引数を書いたとき, the Cytlus Compiler shall それを外部C関数のスライスの実引数として受け付ける。既存の作り方とは、配列からの `&a`・`&mut a`・`&a[i..j]`・`&mut a[i..j]`、受け取ったスライスからの `&xs`・`&mut xs`・`&xs[i..j]`・`&mut xs[i..j]`、可変スライスの共有での再借用である。範囲の検査は既存の規則どおり行う。
10. The Cytlus Compiler shall 呼び出しの実引数を、呼び出し側に書いた順に左から右へ、各実引数をちょうど1回評価する。宣言のどこに長さの仮引数があっても、この順序は変わらない。
11. If 1つの外部C関数の呼び出しで、同じ配列やスライスから可変の借用を含む重なり得る2つの実引数を渡したとき, the Cytlus Compiler shall 通常の関数の呼び出しと同じ規則でコンパイルエラーを報告する。同じ完全式の中で、可変で借りる呼び出しの外にある重なる使用（`f(&mut a) + a[0]` など）も同じ規則で拒否する。共有の借用どうしの重なりは受け付ける。

### 要件 2 誤った結び付けを拒否する

**目的:** Cytlusの開発者として、長さの結び付けの誤りをコンパイル時に知りたい。C側が誤った長さでバッファにアクセスしないためである。

#### 受け入れ条件

1. If 外部C関数のスライスの仮引数に、長さの仮引数が結び付いていないとき, the Cytlus Compiler shall そのスライスの仮引数の位置でコンパイルエラーを報告する。
2. If `#[length_of(名前)]` の名前が、同じ宣言のスライスの仮引数を指していないとき, the Cytlus Compiler shall その属性の位置でコンパイルエラーを報告する。
3. If 1つのスライスの仮引数に複数の長さの仮引数が結び付いているとき, the Cytlus Compiler shall 2つ目以降の属性の位置でコンパイルエラーを報告する。
4. If 1つの仮引数に `#[length_of]` を複数書いたとき、または `#[length_of]`・`#[length_of()]`・`#[length_of(a, b)]` のように名前がちょうど1つでないとき, the Cytlus Compiler shall その属性の位置でコンパイルエラーを報告する。
5. If `#[length_of]` を付けた仮引数の型が、8つの固定幅整数型とCの整数型の値のいずれでもないとき（参照型を含む）, the Cytlus Compiler shall コンパイルエラーを報告する。
6. If `#[length_of]` を外部C関数以外の関数（通常の関数、汎用関数、メソッド、`#[export]` 関数、無名関数）の仮引数に書いたとき, the Cytlus Compiler shall その属性の位置でコンパイルエラーを報告する。
7. If 仮引数に `#[length_of]` 以外の属性を書いたとき, the Cytlus Compiler shall その属性の位置でコンパイルエラーを報告する。
8. If 外部C関数の呼び出しで、長さの仮引数に当たる実引数も書いたとき, the Cytlus Compiler shall 長さの仮引数を除いた数を期待値とする実引数の数の不一致を報告する。
9. If 外部C関数のスライスの要素型が、8つの固定幅整数型と `c_char` のいずれでもないとき, the Cytlus Compiler shall コンパイルエラーを報告する。
10. If `#[export]` 関数の仮引数または戻り値に、スライスまたは `str` を書いたとき, the Cytlus Compiler shall 従来どおりコンパイルエラーを報告する。

### 要件 3 `str` をNUL終端の文字列として外部C関数へ渡す

**目的:** Cytlusの開発者として、`const char*` を受け取るC関数に文字列を渡したい。C側のラッパーなしでCの文字列APIを使うためである。

#### 受け入れ条件

1. When 外部C関数の仮引数を `str` と宣言したとき, the Cytlus Compiler shall その仮引数をCの `const char*` として渡す宣言を受け付ける。
2. When その仮引数に `str` の値を渡して呼んだとき, the Cytlus Compiler shall 文字列の `s.len` バイトの直後に値0のバイトが続く領域の先頭を、C関数へ渡す。
3. If 渡す `str` の `s.len` バイトのいずれかが値0のとき（先頭と末尾を含む）, the Cytlus Compiler shall その実引数を評価した時点で、既存の整数の検査と同じ経路で実行を停止する。後続の実引数は評価せず、C関数も呼ばない。
4. When 空の文字列を渡したとき, the Cytlus Compiler shall 値0のバイトだけから成る文字列を渡す。
5. If 外部C関数の戻り値の型を `str` と宣言したとき, the Cytlus Compiler shall コンパイルエラーを報告する。
6. If 外部C関数の仮引数を `&str` または `&mut str` と宣言したとき, the Cytlus Compiler shall コンパイルエラーを報告する。
7. If `str` の仮引数に `#[length_of]` を結び付けたとき, the Cytlus Compiler shall コンパイルエラーを報告する。

### 要件 4 `str` のバイト列を読み取り専用スライスとして借りる

**目的:** Cytlusの開発者として、文字列をバイト列としてバッファ関数へ渡したい。長さ付きのバイト列を受け取るCの関数やCytlusの関数に、文字列をそのまま使うためである。

#### 受け入れ条件

1. When `str` 型の場所 `s`（ローカル変数、仮引数、構造体のフィールド、配列やスライスの添字で得た要素）について、実引数に `&s.bytes` と書いたとき, the Cytlus Compiler shall `s` の全バイトを要素とする読み取り専用スライス `&[u8]` として渡す。
2. When 実引数に `&s.bytes[a..b]` と書いたとき, the Cytlus Compiler shall `s` のバイト位置 `a` から `b` の手前までを要素とする読み取り専用スライスとして渡す。範囲の検査と評価順序は、既存の受け取ったスライスの部分スライスと同じ規則に従う（定数の負の位置と逆転した範囲はコンパイルエラー、長さを超える範囲は実行時に停止）。
3. When `&s.bytes` または `&s.bytes[a..b]` を、`&[u8]` を受け取る通常の関数・汎用関数・メソッド・外部C関数の実引数に書いたとき, the Cytlus Compiler shall いずれでも受け付ける。
4. The Cytlus Compiler shall `&s.bytes` と `&s.bytes[a..b]` を場所 `s` の共有の借用として扱い、同じ呼び出しや同じ完全式の中で、`&mut s` など `s` を可変で借りる使用との重なりを、既存の参照と同じ規則でコンパイルエラーとして報告する。
5. If `s.bytes` または `s.bytes[a..b]` を `&` なしで使ったとき, the Cytlus Compiler shall `&s.bytes` と書くよう案内するコンパイルエラーを報告する。
6. If `s.bytes[i]` または `&s.bytes[i]` のように1バイトを指そうとしたとき, the Cytlus Compiler shall `s[i]` を使うよう案内するコンパイルエラーを報告する。
7. If `&mut s.bytes` または `&mut s.bytes[a..b]` と書いたとき, the Cytlus Compiler shall 文字列のバイト列は変更できない旨のコンパイルエラーを報告する。`s` が `let mut` でも同じである。
8. If リテラルや関数呼び出しの結果など、場所でない `str` の式から `.bytes` を借りたとき, the Cytlus Compiler shall 変数へ束縛してから借りるよう案内するコンパイルエラーを報告する。
9. If `&s.bytes` または `&s.bytes[a..b]` を呼び出しの実引数以外の位置に書いたとき, the Cytlus Compiler shall 既存のスライスと同じくコンパイルエラーを報告する。

### 要件 5 バイトリテラル

**目的:** Cytlusの開発者として、ASCIIの1文字をその値で書きたい。バイト列やCの文字バッファを読み書きするコードで、文字を数値で書かないためである。

#### 受け入れ条件

1. When ソースに `b'A'` のように、`b'` と `'` の間に `'` と `\` を除く印字可能なASCII文字（0x20〜0x7E）を1つ書いたとき, the Cytlus Compiler shall その文字のASCIIコードを値とする `u8` 型の式として扱う。
2. When `b'` と `'` の間に `\n`、`\r`、`\t`、`\\`、`\'`、`\0` のいずれかのエスケープを書いたとき, the Cytlus Compiler shall 対応するバイト値の `u8` として扱う。
3. If バイトリテラルの中身が空、2文字以上、印字できないASCII文字（生のタブを含む）、ASCII以外の文字、エスケープしない `'` または `\`、上記以外のエスケープのいずれかのとき, the Cytlus Compiler shall その位置でコンパイルエラーを報告する。
4. If バイトリテラルが行末やファイル末尾までに閉じられないとき, the Cytlus Compiler shall リテラルの開始位置でコンパイルエラーを報告する。
5. When `u8` の整数リテラルを書ける位置（式、定数式、整数のパターン）にバイトリテラルを書いたとき, the Cytlus Compiler shall 同じ値の `u8` の整数リテラルと同じ意味で受け付ける。
6. If 文脈が `u8` 以外の型を求める位置にバイトリテラルを書いたとき, the Cytlus Compiler shall 型の不一致を報告する。暗黙の変換は行わない。
7. The Cytlus Compiler shall `b` という名前の識別子の扱いを変えない。`b` の直後に `'` が続く場合だけをバイトリテラルとして読む。

### 要件 6 `c_char` を配列とスライスの要素に使う

**目的:** Cytlusの開発者として、Cの `char` のバッファをCytlusの配列として持ちたい。`char*` を受け取るC関数に、変換なしでバッファを渡すためである。

#### 受け入れ条件

1. When 固定長配列の要素型に `c_char` を書いたとき（`[[c_char; 4]; 2]` のような入れ子を含む）, the Cytlus Compiler shall その配列型を、ローカル変数の型、配列リテラル、添字による要素の読み書き、ローカル変数どうしの値のコピーで受け付ける。
2. When スライスの要素型に `c_char` と具体的に書いたとき, the Cytlus Compiler shall 通常の関数・汎用関数・メソッドの仮引数 `&[c_char]`・`&mut [c_char]` と、外部C関数の仮引数で受け付ける。
3. When `c_char` の配列を外部C関数の `&mut [c_char]` の仮引数へ渡したとき, the Cytlus Compiler shall C側が書いた値を、呼び出しの後に配列の要素として読めるようにする。
4. When `c_char` の配列の要素 `frame[i]` を、外部C関数の `&c_char`・`&mut c_char` の仮引数へ `&frame[i]`・`&mut frame[i]` として渡したとき, the Cytlus Compiler shall 既存のCの整数型の参照引数と同じ規則で受け付ける。
5. The Cytlus Compiler shall `c_char` の要素の値の変換を、既存のCの整数型の `as` 変換の規則（収まらない値は停止）に従わせる。
6. The Cytlus Compiler shall `c_char` の要素に、既存のCの整数型と同じ演算と `match` の制限を適用する。
7. If `c_char` 以外のCの整数型を配列やスライスの要素型に書いたとき, the Cytlus Compiler shall 従来どおりコンパイルエラーを報告する。
8. If `c_char` またはその配列を、Cの整数型の既存の規則と6.1〜6.4のいずれでも許されない位置で使ったとき, the Cytlus Compiler shall コンパイルエラーを報告する。通常の関数・汎用関数の値の仮引数と戻り値、固定長配列への参照の仮引数、構造体のフィールド、タプルの要素、列挙型のペイロード、型引数（`id::<c_char>(frame[0])`、`std.Option::<[c_char; 6]>::Some(frame)` など）、`const`、無名関数の捕捉、配列の `for` による反復が該当する。単体の `c_char` を外部C関数の宣言、`#[export]` の値の仮引数と戻り値、ローカル変数に使う既存の規則は維持する。

### 要件 7 生成Cと文書、合格条件

**目的:** Cytlusの開発者として、生成されたCが対象のCコンパイラで正しく動き、使い方が文書で分かるようにしたい。

#### 受け入れ条件

1. When このspecの機能を使うプログラムのCを出力したとき, the Cytlus Compiler shall 外部C関数のヘッダーの宣言（`const unsigned char*` と `size_t`、`char*` と `size_t`、`const char*` など）と型が適合するCを出力する。C連携の合格条件の既存のコンパイラ設定で、警告やエラーなくコンパイルできる。
2. When freestanding向けに出力したとき, the Cytlus Compiler shall 標準Cライブラリの関数を呼ばずに、このspecの機能（NULの検査を含む）を実現する。
3. When このspecの機能を使わないプログラムのCを出力したとき, the Cytlus Compiler shall 従来と同じCを出力する。
4. The Cytlus Project shall `buffer_checksum` と `buffer_fill_letters` の2シナリオを、保証する全環境（Windows x64 の gcc・clang・MSVC、Linux x64 の gcc・clang）で必須として通す。
5. The Cytlus Project shall `str` を `const char*` として渡すことと、0バイトを含む文字列での停止を、合格条件ライブラリを変えずに、専用のテストで保証する全環境において確かめる。
6. The Cytlus Project shall 言語仕様の文書に、スライスと長さの結び付け、`str` の受け渡し、`&s.bytes`、バイトリテラル、`c_char` の配列について、C側の型の対応表、使用例、拒否される書き方を記載する。Cの整数型を使える位置の一覧と、「`str` は他の型と変換できない」という記述も、この仕様に合わせて改める。
