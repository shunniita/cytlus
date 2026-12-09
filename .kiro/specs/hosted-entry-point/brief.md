# hostedで起動できるmain関数

## 利用場面と再現

Cytlusで最小の実行プログラムを書く利用者は、`fn main() {}` をCへ変換できても、そのCをGCC・Clangの厳密なhosted C99モードでビルドできない。公開main `4afe3f5273c423cea2320e55651f42321edf42e5` で `cytlusc` が生成する定義は `void main(void)` である。両処理系とも `-std=c99 -pedantic-errors -c` で拒否する。

| rootに書いた関数 | Cytlus | hosted C99（GCC / Clang） | freestanding C99（GCC / Clang） |
|---|---|---|---|
| `fn main() {}` | 受理 | 拒否 / 拒否 | 受理 / 受理 |
| `fn main() -> i32 { return 0; }` | 受理 | 受理 / 受理 | 受理 / 受理 |
| `fn main() -> bool { return true; }` | 受理 | 拒否 / 拒否 | 受理 / 受理 |
| `fn main(x: i32) -> i32 { return x; }` | 受理 | 拒否 / 受理 | 受理 / 受理 |
| `fn main() -> [i32; 2] { return [2, 3]; }` | 受理 | 拒否 / 拒否 | 受理 / 受理 |
| `fn square(x: i32) -> i32 { return x * x; }` のみ | 受理 | 受理 / 受理 | 受理 / 受理 |

freestandingの検査では `-ffreestanding -fno-builtin` を加えた。表はオブジェクトのコンパイル結果を示す。観測した引数・終了値・標準エラーは `target/entry-investigation/public-reproduction.json` にある。

## 仮案

hostedの実行プログラムは、rootに引数なしの `main` を定義して起動する。Cytlusで戻り値を省略するか `Unit` を明記したときは、本体と `defer` を終えて正常終了する。`i32` を返すときは、その値をCの起動元へ渡す。引数付きやその他の戻り型は、Cytlusがソースの該当箇所で診断する。ライブラリには起動関数を要求しない。

Cytlusの関数が `main()` を呼ぶ場合は、宣言した引数型・戻り型と既存の制御フロー規則を使う。freestandingの起動方法・関数の形は、従来どおり対象環境が決める。コマンドライン引数をCytlusへ渡す機能や、Cに公開する関数の署名の拡張は別の課題である。

Cの `int` がすべての `i32` を表現できるとは限らない。Clangのターゲット定義では、x86-64 Linuxの `int` は32ビット、MSP430とAVRの `int` は16ビットで、後者の32ビット符号付き型は `long int` だった。Cの `int` に収まらない戻り値の扱いは要件で定める。Cランタイムへ渡す値と、OSが親プロセスに公開する終了ステータスも区別して検証する。

## 既存仕様との境界

rootと他のモジュールの区別、`#[export]` と型引数付き `main` の既存診断を維持する。無名関数とは別の変更として扱う。既存のfreestanding要件と異なる範囲は、hostedの起動関数に固有の診断、生成、呼び出しに限る。後始末や非復帰処理は通常どおり扱う。[モジュール](../module-imports/requirements.md)・[外部公開](../c-export-functions/requirements.md)・[freestandingの要件](../freestanding-profile/requirements.md)・[配列を返す関数とmainの範囲](../array-parameter-semantics/requirements.md)

C規格の作業文書では、hostedの起動関数と、実装ごとに起動方法を決めるfreestandingを別々に規定している。確認箇所は各文書の5.1.2.1と5.1.2.2.1–3。[WG14 N1256](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1256.pdf)・[WG14 N3096](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3096.pdf)
