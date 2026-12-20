# Requirements Document

## Project Description (Input)
Cytlusの利用者は、テキストを1文字ずつ扱う手段を持たない。今は `str`（不変のUTF-8テキスト）と、Cの `char` に当たる `u8`・`c_char`・バイトリテラル `b'A'` しかなく、ASCII以外の文字を1つの値として表せない。

v0.3 の1番目の仕様として、Unicodeスカラー値（U+0000〜U+10FFFF、サロゲートを除く）を表す `char` 型を導入する。範囲は、文字リテラル `'a'` とエスケープ、比較、`match` の pattern、`u32` との相互変換（範囲外は失敗）、同梱モジュール `io` での出力。方針は `.kiro/steering/roadmap.md` の「v0.3 文字と所有する文字列」節（2026-12-19決定）に従う。`str` の文字単位の走査や部分文字列は後続の `str-operations` で扱う。

## 目的と範囲

利用者が、1つの文字を値として変数・引数・戻り値・データ構造に保持し、比較・分岐・数値との変換・出力に使えるようにする。

2026-12-19 に利用者と決めた点:

- `u32` から `char` へは、失敗を `std.Option` で返す関数と、範囲外なら停止する `as` の両方を用意する
- コード番号で文字を書くエスケープ `\u{...}` を、文字リテラルと文字列リテラルの両方に加える
- `io.printf`・`io.sprintf` に変換 `%c` を加える

対象外:

- `str` の文字単位の走査、部分文字列、`&[u8]` からの変換（`str-operations`）
- `char` の算術・ビット演算、`u32`・`u8` 以外の整数型との `as`
- 外部C関数・`#[export]`・`#[repr(C)]` structで `char` を受け渡すこと。Cの `char` は従来どおり `c_char`・`u8` で扱う
- トップレベルの `const` と `const fn` で `char` を扱うこと
- 標準入力からの `char` の読み込み、大文字・小文字の変換、文字の種類の判定
- バイトリテラル `b'A'` の規則の変更

## 要件

### 要件1 `char` 型

**目的**　利用者が1つのUnicodeスカラー値を、ほかの値型と同じように保持・受け渡しできるようにする。

#### 受け入れ条件

1. The compiler shall 型名 `char` を、U+0000〜U+D7FF と U+E000〜U+10FFFF のいずれか1つの値だけをとる型として受け付ける。
2. The compiler shall `char` の値を、変数（`let mut` への再代入を含む）、仮引数、戻り値、structのfield、enumのpayload、固定長配列の要素、タプルの要素、汎用関数・汎用型の型引数に使えるようにする。
3. The compiler shall 関数引数の参照 `&char`・`&mut char` と、要素が `char` の共有・可変スライス引数 `&[char]`・`&mut [char]` を、整数を参照先・要素とする場合と同じ規則で使えるようにする。
4. The compiler shall `char` をコピーできる型として扱い、組み込みの境界 `Copy`・`Eq`・`Ord` を満たす型とする。
5. If `str` が予約された型名として拒否される位置に `char` を名前として使った場合, then the compiler shall 同じく予約された型名としてコンパイルエラーにする。fieldの名前など、`str` を名前に使える位置での `char` は、C のキーワードの名前に関する既存の規則に従う（2026-12-19 に利用者が確認。今のコンパイラは field の名前の `char` を C のキーワードとして拒否しており、これを変えない）。
6. If 外部C関数の仮引数・戻り値、`#[export]` 関数の仮引数・戻り値、`#[repr(C)]` structのfieldに `char` を含む型を使った場合, then the compiler shall Cとの受け渡しに使えない型としてコンパイルエラーにする。
7. If トップレベルの `const` 宣言の型、`const fn` の仮引数・戻り値・本体の評価で `char` を扱う場合, then the compiler shall 未対応であることを示すコンパイルエラーにする。
8. Where freestanding 出力を選んだ場合, the compiler shall `char` 型、文字リテラル、比較、pattern、変換を hosted 出力と同じ規則で提供する。

### 要件2 文字リテラル

**目的**　利用者がソースに文字をそのまま、またはエスケープで書けるようにする。

#### 受け入れ条件

1. When 利用者が `'` で囲んだ1つのUnicodeスカラー値を書いたとき, the compiler shall それを `char` 型の値として受け付ける。`'a'`、`'あ'`、`'😀'` を含む。
2. The compiler shall 文字リテラルの中で `\n`、`\r`、`\t`、`\\`、`\'`、`\"`、`\0` と `\u{...}` のエスケープを受け付ける。
3. If 文字リテラルが空の場合、2つ以上のスカラー値を含む場合（結合文字を後ろに付けた `'é'` を含む）、エスケープしていない `'` `\`・改行・制御文字（U+0000〜U+001F、U+007F）を含む場合、未知のエスケープを含む場合、または閉じる `'` がない場合, then the compiler shall 文字リテラルの位置を示してコンパイルエラーにする。
4. The compiler shall 既存のバイトリテラル `b'A'` を従来どおり `u8` の値として扱い、`'b'` のような文字リテラルと区別する。

### 要件3 `\u{...}` エスケープ

**目的**　利用者が、見えない文字や入力しにくい文字をコード番号で書けるようにする。

#### 受け入れ条件

1. When 文字リテラルまたは文字列リテラルに `\u{` と1〜6桁の16進数字（大文字・小文字可）と `}` を書いたとき, the compiler shall その数値をUnicodeスカラー値として扱う。文字列リテラルでは、そのスカラー値をUTF-8で表したバイト列を、その位置に置く。
2. If 数値がサロゲート（U+D800〜U+DFFF）または U+10FFFF を超える場合, then the compiler shall エスケープの位置を示してコンパイルエラーにする。
3. If `{}` の中が空の場合、7桁以上の場合、16進数字以外を含む場合、または `\u` の後に `{` か `}` がない場合, then the compiler shall エスケープの位置を示してコンパイルエラーにする。
4. The compiler shall `\u{0}` を含む文字列リテラルを、既存の `\0` と同じく埋め込みNULを含む `str` として扱う。
5. The compiler shall バイトリテラル `b'A'` では `\u{...}` を受け付けず、バイトリテラルの診断を変えずにコンパイルエラーにする（`b'\u{41}'` は2文字以上、`b'\u'` は未知のエスケープとして拒否される。2026-12-20 に、実装と既存の診断に合わせて記述を訂正）。

### 要件4 比較

**目的**　利用者が文字どうしを等しさとコード番号の順で比べられるようにする。

#### 受け入れ条件

1. When 2つの `char` の値を `==`・`!=`・`<`・`<=`・`>`・`>=` で比較したとき, the program shall スカラー値の大小で判定した `bool` を返す。
2. If `char` の値を整数・`str` などほかの型の値と比較した場合, then the compiler shall 暗黙の変換をせずにコンパイルエラーにする。
3. If `char` の値に算術・ビット・シフト・論理の演算子、単項の `-` `!` `~`、複合代入を使った場合, then the compiler shall コンパイルエラーにする。

### 要件5 `match` の pattern

**目的**　利用者が文字の値や範囲で分岐できるようにする。

#### 受け入れ条件

1. When `char` の値を `match` したとき, the compiler shall 文字リテラル、両端が文字リテラルの範囲 `'a'..'z'` と `'a'..='z'`、`_`、名前束縛を、`|` で並べたものも含めて pattern として受け付ける。範囲の意味は整数の範囲 pattern と同じとする。
2. The compiler shall `char` の pattern を、enum・タプル・struct・固定長配列の pattern の中、`let`・`let else` の pattern、ガード付きの腕でも、整数の pattern と同じ規則で使えるようにする。
3. When 範囲 pattern がサロゲートの領域をまたぐとき, the compiler shall その範囲を、範囲内の有効なスカラー値だけに一致する pattern として受け付ける。`'\u{0}'..='\u{10FFFF}'` は `char` の全値を覆う。
4. When `char` の `match` の網羅性を検査するとき, the compiler shall サロゲートを除く全スカラー値を対象とし、腕で覆われない値があれば、整数の `match` と同じ形式の診断でコンパイルエラーにする。サロゲートの範囲を覆う腕は求めない。
5. If 範囲の始点が終点より後にある場合、または範囲がスカラー値を1つも含まない場合, then the compiler shall 整数の範囲 pattern と同じくコンパイルエラーにする。
6. If `char` を照合する位置に整数・バイトリテラル・文字列の pattern を書いた場合、または整数を照合する位置に文字リテラルを書いた場合, then the compiler shall 型の不一致としてコンパイルエラーにする。

### 要件6 整数との変換

**目的**　利用者が文字とコード番号を相互に変換し、範囲外の値を安全に扱えるようにする。

#### 受け入れ条件

1. When `c as u32` と書いたとき, the program shall `char` の値 `c` のスカラー値を返す。
2. When `b as char` と書き `b` が `u8` のとき, the program shall スカラー値が `b` と等しい文字（U+0000〜U+00FF）を返す。
3. When `n as char` と書き `n` が `u32` のとき, the program shall `n` が有効なスカラー値ならその文字を返す。接尾辞のない整数リテラル（`65 as char`、`0x3042 as char`）は、既存の `0 as c_int` と同じく `as` の変換元として受け付け、`u32` の値として扱う。
4. If `n as char` の `n` が、既存の `as` の範囲外検査が定数として扱う式で、その値がスカラー値の範囲外（サロゲートまたは U+10FFFF 超）の場合, then the compiler shall コンパイルエラーにする。
5. If `n as char` の `n` が実行時にスカラー値の範囲外だった場合, then the program shall 既存の `as` の範囲外と同じく停止する（hosted では `abort()`、freestanding では `cytlus_trap_handler`）。
6. The compiler shall 標準ライブラリ `std` に、`u32` を受け取り、有効なスカラー値なら `std.Option::Some` にその文字を、範囲外なら `std.Option::None()` を返す関数を、`import` なしで使えるように加える。この関数は停止しない。
7. If `char` と `u32`・`u8` 以外の型との間で `as` を使った場合、または `c as u8` と書いた場合, then the compiler shall 未対応の変換としてコンパイルエラーにする。

### 要件7 `io` での出力

**目的**　利用者が文字を、ほかの値と同じ出力関数と書式付き出力で書き出せるようにする。

#### 受け入れ条件

1. When `char` の値を `io.print`・`io.eprint`・`io.println`・`io.eprintln` とそれらの `_with`・`_ref` 版に渡したとき, the program shall その文字をUTF-8で表した1〜4バイトを書き、既存の出力関数と同じ規則で成功・失敗を返す。
2. The compiler shall `char` を出力用トレイト `io.Print` を満たす型とし、型仮引数に `io.Print` の境界を持つ汎用関数へ渡せるようにする。
3. When `io.printf` または `io.sprintf` の書式に `%c` を書き、対応する値が `char` のとき, the program shall その文字をUTF-8で表したバイト列を書く。`'\0'` は1バイトの0として書く。
4. When `%c` にフラグ `-` や幅を付けたとき, the program shall `%s` と同じくバイト数を単位として空白で埋める。文字のバイト数が幅より大きい場合（`%2c` に `'あ'`）は切り詰めずに全バイトを書く。
5. If `%c` に `-` 以外のフラグや精度を付けた場合、または `%c` に `char` 以外の型の値を対応させた場合, then the compiler shall 書式の該当箇所か実引数の位置を示してコンパイルエラーにする。`%s` などほかの変換に `char` を対応させた場合も同様とする。
6. Where freestanding 出力を選んだ場合, the compiler shall 既存の規則どおり同梱の `io` を提供しない。

### 要件8 既存のプログラムと文書

**目的**　利用者が既存のプログラムをそのまま使い続けられ、新しい型の規則を文書で確かめられるようにする。

#### 受け入れ条件

1. When `char` も文字リテラルも `\u{...}` も `%c` も使わないプログラムをコンパイルしたとき, the compiler shall 本仕様の導入前と同じ生成Cを出力する。名前に `char` を使っていたプログラムは要件1.5のとおりエラーになる。
2. The documentation shall 言語仕様書に、`char` 型、文字リテラルとエスケープ、比較、pattern、変換、出力の規則を、実行できる例とともに記載する。
3. The documentation shall 文字列リテラルの節に `\u{...}` を、書式付き出力の節に `%c` を加え、`%c` を拒否する記述を除く。
4. The documentation shall 標準ライブラリの文書に要件6.6の関数を、トレイトの文書に `char` が `Copy`・`Eq`・`Ord`・`io.Print` を満たすことを加える。
