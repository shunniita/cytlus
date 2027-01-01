# Cytlus

[English](README.md)

> Safe C for the Real World

Cytlusは、読みやすい標準Cへ変換する実験的な静的型付け言語です。Cの挙動をそのまま言語仕様にせず、先にCytlusの意味を定め、Cバックエンドが未定義動作へ依存せずに再現します。

Cytlus v0.5.0 では、[Cのコードからバッファと参照を受け取る](docs/LANGUAGE_SPEC.md#cからバッファと参照を受け取る)関数を公開できます。`[0; 64]`のような[同じ値の配列](docs/LANGUAGE_SPEC.md#同じ値の配列を作る)を書けるようになり、列挙型の値を作るときの[型引数も省略](docs/GENERIC_TYPES.md#構築での型引数の省略)できます。変更点は[リリースノート](docs/RELEASE-v0.5.0.md)を参照してください。[整数の合計](examples/sum.cyt)と[UTF-8 のエコー](examples/echo.cyt)も試せます。

タプル値、分割宣言、分割代入、整数の閉区間をローカルで実装・検証しました。これらの仕様の正式承認は保留中です。[検証記録](.kiro/steering/roadmap.md#phase-5-タプルと閉区間)

字句解析、構文解析、意味解析、検証済みプログラム境界、Cコード生成、生成物を実行するE2Eテストまで動きます。長期ロードマップには今後実装する機能も含まれます。

## 現在使える機能

| 項目 | 状態 | 補足 |
|---|---|---|
| 標準入出力 | 実装済み | `import io;` で[入力と数値変換](docs/LANGUAGE_SPEC.md#標準入力)、`print`、`println`、`printf`、`sprintf` を利用できます。 |
| 関数とローカル変数 | 実装済み | 関数呼び出し、再帰、前方定義を含む |
| 固定幅の基本型 | 実装済み | `i8`から`i64`、`u8`から`u64`、`f32`、`f64`、`bool`、`Unit` |
| 型検査と型推論 | 実装済み | 値域検査を伴う明示的な整数castを含む |
| 制御構文 | 実装済み | `if` / `else`、`while`、C形式の3節`for`、`str`のUnicodeスカラー値、固定長配列と整数区間（`lo..hi`、`lo..=hi`）の反復。[for-eachの使い方](docs/LANGUAGE_SPEC.md#範囲と固定長配列のfor-each) |
| 式の評価順序 | 実装済み | 必要な部分式を左から各1回評価し、短絡を維持する |
| 構造体と固定長配列 | 実装済み | 固定長配列は値として扱い、関数へ値として渡し、関数から値として返せる |
| 配列のスライス引数 | ローカル検証済み | 長さの違う配列を同じ関数に渡せる。`&a[start..end]` で範囲を読み取り、`&mut a[start..end]` で元の配列の指定範囲を更新できる。汎用関数では `&[T]`・`&mut [T]` で受け取れ、`for x in xs` で走査できる。[読み取り専用スライス](docs/LANGUAGE_SPEC.md#読み取り専用スライス引数)・[可変スライス](docs/LANGUAGE_SPEC.md#可変スライス引数)・[汎用関数のスライス](docs/LANGUAGE_SPEC.md#要素型によらない関数にスライスを渡す) |
| タプル | ローカル検証済み | 2要素以上の値をまとめ、`p.0` などで読む。`let (a, b) = p;` は新しい不変変数を宣言し、`(a, b) = p;` は異なる既存の可変変数を更新する。[タプルの使い方](docs/LANGUAGE_SPEC.md#タプル値) |
| 束縛と代入 | 実装済み | `let`は不変、`let mut`は可変。field、要素、配列全体の更新はrootの束縛に従う。値の仮引数は不変、`&mut T`による更新には[move型の制限](docs/LANGUAGE_SPEC.md#move型)も適用する |
| 構造化診断 | 実装済み | ソース位置を保持し、診断後のC生成を抑止する |
| 通常の整数演算子 | 実装済み | 実行時の桁あふれ、ゼロ除数、符号付きの `MIN / -1` と `MIN % -1` で停止する。両出力profileで同じ |
| 浮動小数の忠実性 | 実装済み | `f32` / `f64`をIEEE binary32 / binary64として演算ごとに丸め、分母が正負のzeroなら除算前に停止する |
| C識別子の安全化 | 実装済み | ソース名とコンパイラ導入名が、対応するCの予約名と衝突する経路を防ぐ |
| 意味保存E2Eテスト | 実装済み | 生成Cをgccとclangでコンパイルし、実行結果まで照合する |
| 不変の文字列 | 実装済み | `str`のリテラル（`\u{...}`を含む7種のエスケープ）、`s.len`、範囲検査付きのbyte読み出し`s[i]`、`==`/`!=`、UTF-8のbyte辞書順による`<`/`<=`/`>`/`>=`と`Ord`。`for c in s`はUnicodeスカラー値を順に返す。[所有文字列](docs/LANGUAGE_SPEC.md#所有文字列)は明示的に解放する確保領域を使う |
| [借用文字列](docs/LANGUAGE_SPEC.md#借用文字列) | 実装済み | `if let` と `s[a..b]` または `strview::from_utf8(&buf)` で UTF-8 の範囲をコピーせずに読む。`match` の代わりに `==` で比較する。予約名 `strview` を使っていた宣言は `view_text` などに改名する。 |
| 文字 | 実装済み | `char`は1つのUnicodeスカラー値。`'a'`のリテラルと`\u{...}`のエスケープ、比較、`match`の範囲、`u32`・`u8`との`as`変換、`std.char_from_u32`、`%c`での出力を使える。[文字型](docs/LANGUAGE_SPEC.md#文字型-char) |
| 外部C関数の呼び出し | 実装済み | `extern "C" fn`でCの整数型、浮動小数点数、互換な構造体、ハンドル、バッファ、文字列、コールバックを扱える。[C連携](docs/C_INTEROP_ACCEPTANCE.md) |
| Cから呼ぶ関数の公開 | 実装済み | `#[export]`で固定のCシンボルを公開する。`--emit-header <path>`で関数の宣言と必要な型の定義を生成する。 |
| C互換構造体 | 実装済み | `#[repr(C)]`のフィールドには固定幅整数、`bool`、`f32`、`f64`、入れ子の`#[repr(C)]`構造体を使える。 |
| freestanding出力 | 実装済み | `cytlusc --freestanding <source>`は、検査に失敗すると利用者が定義する`cytlus_trap_handler`を呼ぶCを出力する。 |
| モジュール | 実装済み（ローカル検証GO、正式承認は保留） | ファイル先頭の`import`による同ディレクトリ読み込み、`pub fn` / `pub struct` / `pub enum`による公開、`module.item`による修飾参照 |
| 未使用のmoduleコードの除外 | 実装済み（ローカル検証GO、正式承認は保留） | 関数は`#[export]`関数と公開の`main`から到達できるものだけが生成Cに入る（rootかどうか、`import`の有無は問わない）。それ以外の関数は`static`で、使わないものは出力されない。型・`extern "C"`・helperは保持する関数に従う |
| 配列の境界検査 | 実装済み（ローカル検証GO、正式承認は保留） | 定数の範囲外はコンパイル時の誤りとなり、実行時の範囲外は停止の入口で止まる |
| `defer`文 | 実装済み（ローカル検証GO、正式承認は保留） | ブロック脱出時と`return`直前に、逆順でクリーンアップ処理を実行する |
| 関数引数の参照 | 実装済み | 読み取りには`&T`、書き換えには`&mut T`を使う。借用先の重なりはコンパイラが検査する。[参照の使い方とCに渡せる型](docs/LANGUAGE_SPEC.md#関数引数の参照) |
| move型 | 実装・ローカル検証済み（正式承認は保留） | `#[move]` structとそれを含むstructの値渡し、移動後使用の拒否、借用、deferによる消費。自動解放は行わない。[利用手順](docs/LANGUAGE_SPEC.md#move型) |
| バイト列検索 | 実装・ローカル検証済み | `import bytes;` で [`bytes.find`](docs/LANGUAGE_SPEC.md#バイト列の検索) を使い、最初に一致した位置を `std.Option<i64>` で取得 |
| バイト列の初期化 | 実装・ローカル検証済み | `import bytes;` で [`bytes.fill`](docs/LANGUAGE_SPEC.md#バイト列の初期化) を使い、可変バイトスライス `&mut [u8]` を指定した `u8` 値で埋める（hosted・freestanding 両対応） |
| メモリの確保 | 実装済み | `import alloc;` で、固定領域（hosted・freestanding）かヒープ（hosted）からバイト列を確保する。確保元は引数で渡し、解放は明示する。[使い方](docs/STD.md#メモリの確保) |
| [所有文字列](docs/STD.md#所有文字列) | 実装済み | `string.String` の作成・容量確保・文字列追加・文字追加・消去・解放。通常の CLI・ライブラリで `import string;` から使える。解放は明示する。 |
| [所有配列](docs/STD.md#所有配列) | 実装済み | `import array;` で使える `array.Array<T>`。コピーできる要素を後から追加でき、固定領域（hosted・freestanding）かヒープ（hosted）に置く。添字、スライス、`for` で読み書きし、解放は明示する。 |
| `Option` / `Result` | 実装済み | [`std.Option<T>`と`std.Result<T, E>`](docs/LANGUAGE_SPEC.md#標準optionとresult)を`import std;`なしで使用 |
| 飽和加減算 | ローカル検証済み | `saturating_add(250u8, 10)` の結果は `255u8`。固定幅整数8型の加減算に使え、定数式と実行時で同じ結果を返す。[上下限で止める飽和加減算](docs/LANGUAGE_SPEC.md#上下限で止める飽和加減算) |
| `checked_add`、`checked_sub`、`checked_neg`、`checked_mul`、`checked_div`、`checked_rem` | 実装済み（正式承認は保留） | `import std;` なしで[加算](docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う加算)、[減算と符号付き整数の符号反転](docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う減算と符号反転)、[乗算](docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う乗算)、[除算](docs/LANGUAGE_SPEC.md#検査付き除算)、[剰余](docs/LANGUAGE_SPEC.md#検査付き剰余)の結果を `Some(value)` または `None()` で受け取る |
| タグ付きunionと網羅的match | ローカル統合検証済み・正式承認は保留 | 具体的なpayload、式/文match、所有と観察、module、defer。専用の実生成C32構成とWindowsでの統合検証に成功。[利用方法と制限](docs/TAGGED_UNIONS.md) |
| 型引数付きstruct/enum | 実装済み、専用matrix検証済み | 明示型引数、enumの構築での型引数の省略、具体化ごとのcopy/move、module・match・defer。専用32構成の832観測が成功。[利用方法と制限](docs/GENERIC_TYPES.md)と[統合検証・審査状態](.kiro/specs/generic-named-types/verification/task-9.md)を参照。正式承認は保留 |
| 汎用関数 | ローカル検証済み・正式承認は保留 | `first(40, 99)` のように実引数から型を推論させるか、`first::<i32>(40, 99)` のように全型引数を指定する。[利用方法と制限](docs/GENERIC_FUNCTIONS.md) |
| matchのpattern | 実装・ローカル検証済み（正式承認は保留） | 入れ子のvariant、タプル、整数とboolのliteral、`_`、名前束縛、`\|` による候補。網羅していない値は反例で示す。[利用方法と制限](docs/TAGGED_UNIONS.md#matchのpattern) |
| トレイト | 実装済み | 汎用関数に境界を付け、`Score::<T>::score(value)` で具体型の実装を呼び出す。[利用方法と制限](docs/TRAITS.md) |

固定長配列は、入れ子の全次元を含めて値としてコピーします。配列型の式は、localの初期値、別の配列リテラルの要素、structのfieldに書けます。それぞれの格納先は独立したコピーを持ち、コピー元の式は1回だけ評価されます。固定長配列は、関数へ値として渡し、関数から値として返せます。配列全体の代入は、代入先のrootが`let mut`で宣言されていれば使えます。配列型のfieldと多次元配列の行も同じ規則に従います。配列の添字は0以上かつ長さ未満でなければなりません。整数定数式の範囲外はコンパイル時に拒否され、実行時に範囲外となる添字は要素の読み書き前に共通の停止の入口で止まります。詳細は[配列アクセス](docs/LANGUAGE_SPEC.md#配列アクセス)を参照してください。

Cytlusは、必要な部分式を左から右へ各1回評価します。実引数と配列リテラルの要素はソース順、structリテラルのfield値は型宣言の順ではなくリテラルに書いた順です。添字アクセスは配列を表す式を先に、添字を後に評価し、入れ子でも同じ規則を使います。すべての代入は、代入先の場所→右辺の値の完成→格納の順です。scalar、struct、配列に共通で、配列の自己代入と要素入替えも維持します。

初期値、実引数、戻り値、条件式、式文にも同じ規則を適用します。`&&`と`||`は短絡し、選ばれない分岐は評価せず、loop条件は各判定時に評価します。再帰呼出しの一時値は呼出しごとに保持します。部分式が停止したり戻らなかったりすれば、後続の評価と外側の演算・呼出し・格納へ進みません。[値を返す `if`](docs/LANGUAGE_SPEC.md#値を返す-if) では、たとえば `if rush { 120 } else { 80 }` のように、選ばれた枝の値を使えます。配列同士の比較は未対応です。詳細は[評価順序](docs/LANGUAGE_SPEC.md#評価順序)を参照してください。

詳しいロードマップと承認状態は、[`.kiro/steering/roadmap.md`](.kiro/steering/roadmap.md)と[`.kiro/specs/`](.kiro/specs/)にあります。

## 現在のC出力profile

ここでは現在の実装範囲を示します。最終的な移植性の保証ではありません。

- **言語規格:** 標準C99以降を対象とし、コンパイラ固有拡張は使わない方針です。
- **実行環境:** 既定はhosted Cが前提です。`--freestanding`を指定しない生成Cは`<stdint.h>`、`<stdio.h>`、`<stdbool.h>`、`<stdlib.h>`を常に取り込みます。
- **ランタイム:** VM、GC、別途リンクするCytlusランタイムはありません。ただし、安全性検査のヘルパ関数を生成し、失敗時に`abort()`を呼ぶため、「ランタイムオーバーヘッドゼロ」は現在の保証ではありません。
- **検証構成:** CIはUbuntu 24.04のGCC 14とClang 18を選び、全E2Eと評価順序harnessをそれぞれC99/C11/C17/C23×`-O0`/`-O2`の16構成、算術harnessをC11/C23×`-O0`/`-O2`の8構成で実行する設定です。C23未対応は失敗とし、失敗時もログを保存します。これは設定の説明であり、この版のCI成功を示すものではありません。浮動小数点には別途、[候補検証とリリース受入検査](tests/float/README.md)があります。v0.5.0の配布版の認定結果はリリースページに掲載しています。
- `cytlusc --freestanding`で生成したCは`<stdint.h>`と`<stdbool.h>`を取り込みます。使う機能に応じて`<stddef.h>`、`<limits.h>`、`<float.h>`も取り込みます。トラップハンドラー、起動処理、`memcpy`・`memset`などのコンパイラ補助関数は対象環境が提供します。[freestanding向けの出力](docs/LANGUAGE_SPEC.md#freestanding向けの出力)
- **未保証:** 独自の組み込みCコンパイラ。これはPhase 3のportable profileで扱います。

## ビルドして動かす

Visual Studio Codeで `.cyt` ファイルを色分けするには、[Cytlus拡張](editors/vscode/README.md)をインストールしてください。

[v0.5.0のリリースページ](https://github.com/shunniita/cytlus/releases/tag/v0.5.0)からWindows x64のZIPまたはLinux x64のtar.gzを取得できます。両方にクイックスタートとC連携の実行例を同梱しています。

### Windows x64 版 ZIP で試す

ZIP を空のフォルダーに展開し、そのフォルダーで PowerShell を開きます。`gcc` が `PATH` にある環境で、同梱の `bytes` を使って3バイトのデータから改行を探す例です。

```powershell
@'
import bytes;
fn main() -> i32 {
    let data: [u8; 3] = [65, 10, 66];
    let std.Option::Some(i) = bytes.find(&data, 10) else { return 1; };
    return if i == 1 { 0 } else { 2 };
}
'@ | Set-Content -Encoding ascii main.cyt

cmd.exe /d /c ".\cytlusc.exe main.cyt > main.c"
if ($LASTEXITCODE -ne 0) { throw "cytlusc failed" }
gcc -std=c11 main.c -o main.exe
if ($LASTEXITCODE -ne 0) { throw "gcc failed" }
.\main.exe
$LASTEXITCODE
```

改行が添字1で見つかると、最後の行に `0` が表示されます。生成Cの保存に `cmd.exe` を使うことで、Windows PowerShell と PowerShell 7 のどちらでも出力のバイト列を保てます。

### 前提

Cytlusのビルドには、Cargoを含むRustの最新安定版を使います。以下の例では、生成したCのコンパイルにGCCも使います。

### 名称

Cytlusは **C**-based **Y**et **T**houghtful **L**anguage for **U**niversal **S**ystems の略です。

| 項目 | 名前 |
| --- | --- |
| ソースファイル | `.cyt` |
| コンパイラ | `cytlusc` |
| 予約のみ（未実装） | `.cytl`（ライブラリ等のため）、`cytlus` コマンド |

### コンパイラをビルドする

```bash
cargo build --release
```

### CytlusをCへ変換する

```bash
# 生成Cを標準出力へ表示
cargo run --quiet --release --bin cytlusc -- examples/hello.cyt

# 生成Cをファイルへ保存
cargo run --quiet --release --bin cytlusc -- examples/hello.cyt > output.c
```

### 生成Cをコンパイルする

```bash
gcc -std=c11 output.c -o program
./program
echo $?
```

この例は同梱モジュール `io` で `Hello, world!` と環境標準の改行を標準出力に書きます。直後の `echo $?` で終了値の `0` を確認できます。書き込みに失敗すると終了値は `1` です。[標準出力と標準エラーへの出力](docs/LANGUAGE_SPEC.md#標準出力と標準エラーへの出力)

### 標準入力から整数を読み込む

```bash
./target/release/cytlusc examples/sum.cyt > sum.c
gcc -std=c11 sum.c -o sum
printf '40\n-5\n7' | ./sum
```

合計は `42` です。各行は符号を含めて最大8バイトです。改行はこの長さに含めません。最後の行には改行がなくても構いません。


外部C関数を使うには、Cytlusの宣言と同じABIでC実装を別の翻訳単位としてコンパイルし、生成したCとリンクします。外部名には、コンパイラのC識別子検査を通る31文字以内のASCII名を使います。C側でも、浮動小数点環境を含むCytlusの実行条件を守ってください。[宣言・対応するABI型・リンク手順](docs/LANGUAGE_SPEC.md#外部c関数の呼び出し)

たとえば、初期化済みの`i32`変数`n`を`&n`で渡すと、C関数は`const int32_t *`で値を読めます。`&mut n`で渡すと、C関数は`int32_t *`で同じ変数に結果を書き戻せます。C側でポインターを使えるのは呼び出し中だけです。Cytlus側では、参照の保存と返却をコンパイラが拒否します。[CとCytlusの実行例](docs/LANGUAGE_SPEC.md#整数を参照で渡す)

CアプリケーションからCytlusを呼ぶには、トップレベルの関数に`#[export]`を付けます。`cytlusc source.cyt --emit-header cytlus_exports.h`を実行すると、指定したファイルにヘッダーを、標準出力に生成Cを書き出します。Cアプリケーションでヘッダーを取り込み、2つの翻訳単位をリンクします。起動関数`main`はC側に置けます。公開する関数は、バッファと長さの組や、Cの変数への参照も受け取れます。バッファの要素には、固定幅整数、`c_char`、`#[repr(C)]`構造体を使えます。Cが保持する[構造体の配列](docs/LANGUAGE_SPEC.md#構造体の配列をcと受け渡す)を、呼び出しのたびに貸せます。参照や、長さが0でないバッファに`NULL`を渡したときと、長さが不正なときは、関数の本体に入る前に停止します。長さが0なら、`NULL`でも空のスライスとして受け取ります。詳しくは[Cからバッファと参照を受け取る](docs/LANGUAGE_SPEC.md#cからバッファと参照を受け取る)と[ビルドとリンクの例](docs/LANGUAGE_SPEC.md#cヘッダーを生成して別翻訳単位から呼ぶ)を参照してください。

構造体を値で受け渡すには、トップレベルの定義に`#[repr(C)]`を付け、`extern "C"`や`#[export]`の宣言で使います。フィールドには固定幅整数、`bool`、`f32`、`f64`、別の`#[repr(C)]`構造体を使えます。生成ヘッダーには公開関数が必要とする構造体の定義が入ります。C側で構造体を別に定義する場合はタグ名、メンバー名と順序、型、対象ABIをそろえ、`bool`フィールドには有効な値を入れてください。[C互換構造体とC側の条件](docs/LANGUAGE_SPEC.md#reprc構造体)

ファイルの先頭に`import <name>;`を書くと、rootと同じディレクトリの`<name>.cyt`を読み込みます。公開する宣言は`pub fn`、`pub struct`、`pub enum`で書きます。利用側からは`geometry.area(...)`や`geometry.Point { ... }`のように修飾付きの名前で参照します。同梱の`std`は`import std;`なしで使えます。`std`は予約されたmodule名で、ローカルの`std.cyt`はエラーになります。`cytlusc main.cyt`でrootをコンパイルすると、rootの宣言とimport先の使われるコードを1つの標準C translation unitへまとめます。[モジュール](docs/LANGUAGE_SPEC.md#モジュール)

## リポジトリを検証する

compact runnerはRustテスト、スナップショット、生成Cのテスト、浮動小数点の認定、C連携の受入試験を順に実行します。WindowsでMSVCが使える場合はMSVCの検証も実行します。標準出力と標準エラーの全文は`target/test-logs/`に残ります。[評価順序の実行手順](tests/evaluation_order/README.md)と[コンパイル時関数の実行手順](tests/compile_time_functions/README.md)

```powershell
pwsh -NoProfile -File tests/run_compact.ps1
```

浮動小数点の認定に必要な環境と実行コマンドは、WindowsとLinuxそれぞれの結果とともにまとめています。[浮動小数点の検証](tests/float/README.md)

CI成果物は全ファイルを検証済みの重複排除tar.gzで保存します。Linux・Windowsでの復元は[利用手順](docs/test-evidence.md)を参照してください。

## コンパイラの構成

```text
Lexer -> Parser -> 意味検証 -> ValidatedProgram -> Cコード生成
```

- `src/lexer.rs`: 字句解析
- `src/parser.rs`: 構文解析とAST構築
- `src/semantic.rs`、`src/semantic/`: 名前解決と型検査
- `src/validated.rs`: コード生成へ渡せる検証済み境界
- `src/codegen.rs`、`src/codegen/`: Cコード生成
- `tests/`: 診断、snapshot、算術検査、実行E2E

## 詳細資料

- [製品方針と言語の方向性](.kiro/steering/product.md)
- [技術方針と検証command](.kiro/steering/tech.md)
- [仕様ロードマップ](.kiro/steering/roadmap.md)
- [機能別spec](.kiro/specs/)

## ライセンス

このプロジェクトのライセンスは[MIT](LICENSE)です。

## 所有文字列

次の例は、通常の CLI・ライブラリから同梱 `string` を使います。出力はなく、終了コードは0です。`str` とリテラルは元の変数を借用せず `strview` 仮引数へ直接渡せます。所有文字列の `&s` は呼び出し終了まで借用します。容量内の追加や予約（空追加・増分0を含む）でも、確保元の照合のため同長の `resize` を1回呼びます。ローカルの `alloc.cyt` の型・trait は `string` が使う同梱版とは別です。消去・解放はゼロ消去を保証せず、秘密が残る場合があります。[6操作と出力例](docs/STD.md#所有文字列)、[後始末と失敗回復の例](docs/LANGUAGE_SPEC.md#所有文字列)を参照してください。

<!-- owned-string-example: readme-ja -->
```cytlus
import alloc;
import string;

fn assemble(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
    let mut s = string.create(&mut a, 0)?;
    defer string.free(&mut a, s);
    string.push(&mut a, &mut s, "Hello")?;
    string.push_char(&mut a, &mut s, '!')?;
    return if s == "Hello!" { std.Result::<Unit, alloc.Error>::Ok(()) }
        else { std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory()) };
}
fn main() -> i32 {
    let mut a = alloc.fixed(16);
    let result = assemble(&mut a);
    alloc.finish(a);
    return if std.is_ok(&result) { 0 } else { 1 };
}
```

<!-- owned-string-result: readme-ja -->
```json
{"profiles": ["hosted", "freestanding"], "exit": 0, "stdout": "", "stderr": ""}
```

## 所有配列

`import array;` で使える `array.Array<T>` は、コピーできる要素を後から追加できる配列です。メモリの確保元は操作ごとに引数で渡すので、同じ関数を固定領域でもヒープでも使えます。次のプログラムの終了コードは30です。

<!-- owned-array-example: readme-ja -->
```cytlus
import alloc;
import array;

fn sum_of_squares(a: &mut array.Source<i32>, n: i32) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 0)?;
    defer array.free(&mut a, xs);
    for i in 0..n { array.push(&mut a, &mut xs, i * i)?; }
    let mut sum = 0;
    for x in xs { sum += x; }
    return std.Result::<i32, alloc.Error>::Ok(sum);
}

fn main() -> i32 {
    let mut a = array.fixed::<i32>(8);
    defer array.finish(a);
    return std.unwrap_or(std.ok(sum_of_squares(&mut a, 5)), -1);
}
```

hosted 出力なら、`array.fixed::<i32>(8)` を `array.heap::<i32>()` に替えるとヒープを使います。要素型は `Copy` を満たす必要があります。走査中の配列は変更できないので、書き換えるときは添字で繰り返します。解放しても内容は消えません。[操作と制限](docs/STD.md#所有配列)と[添字・スライス・走査](docs/LANGUAGE_SPEC.md#所有配列)を参照してください。
