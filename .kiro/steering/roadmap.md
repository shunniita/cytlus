# Roadmap

承認状況の更新（2026-12-06 JST）。`offline-package-resolution` を除く全仕様の要件・設計・タスクをshunniitaが承認した。各機能の説明（できるようになったこと・例・設計判断・制限）とサンプル実行に基づく承認で、逐語レビューではない。廃止した `float-literal-patterns` は対象外。日付と根拠は各 `spec.json` の承認記録を参照する。

統合状況の更新（2026-12-03 JST）。`main` の `374efc0d` までに、標準ライブラリの暗黙読み込み、浮動小数点の近似比較、`std.abs`、コンパイラ内部の整理、利用ガイドの一括検証を取り込んだ。旧PR #115 の最終HEAD `1c400f0c` では、GitHub Actionsの3ジョブが成功した。各機能の承認範囲は、該当する `spec.json` の承認記録を参照する。

実装工程の記録を、完了済みのタスクと実装時の検証記録に合わせた。今回照合した20件では、記録の対象コミットが `main` の履歴に含まれ、要件・設計・タスク本文が対象版と一致した。各機能の検証結果は、下記の仕様一覧にある検証記録を参照する。

公開状況の更新: 2026-11-23 JST。generic-functionsはPR #79・#83でmainへ統合済み。C相互運用、module、境界検査、defer、関数引数の参照、move型はmain `8143dad`までに統合済み。tagged-unions、generic-named-types、standard-option-result、checked-addition〜checked-remainderはPR #67・#76で、target-array-length-limitsはPR #77でmain `9cac731`までに統合済み。以下の各featureに残るmerge保留の記述は当時の検証記録であり、現在の公開状態にはこの更新を適用する。正式な仕様承認とreleaseの状態は各specを参照する。

更新: 2026-11-07。PR #40（文字列）とPR #41（外部C関数・C export・Cytlusへの改名）は2026-11-03にmerge済み。同日、利用者がextern-c-functionsとc-export-functionsの要件を説明に基づき承認した（逐語レビューではない）。両specの設計・task・実装結果の人間承認とreleaseは保留。2026-11-17。tagged-unionsの全task完了と技術的GOをspec・Windows証拠に合わせて同期。委任に基づく仮決定で、正式承認は保留。

v0.1.0 より前の PR 番号（旧PR #N を含む）・コミット・CI の記録は、非公開の旧開発リポジトリのもの。公開リポジトリの履歴は v0.1.0 の初期コミット `b1ad578` から始まる。

## v0.6 構造体スライスのC連携と生成Cの警告修正

2027-01-01にshunniitaが次の範囲を決定した。個別の仕様や実装結果の承認は各工程で扱う。

1. `#[repr(C)]` 構造体のスライスを `#[export]` 関数でCから受け取り、`extern "C"` 関数でCへ渡せるようにする。読み取り専用と可変の両方を扱う。[要件](../specs/repr-c-struct-slices/requirements.md)・[設計](../specs/repr-c-struct-slices/design.md)・[タスク](../specs/repr-c-struct-slices/tasks.md)・[検証記録](../specs/repr-c-struct-slices/verification.md)
2. [v0.5の試作](#v05-試作で見つかった不便の解消)で見つかった生成Cの警告2件を直す。`c_int` から固定幅整数への変換で出る `-Wtype-limits` と、`?` を含む配列リテラルを実引数に直接書いたときの `-Wunused-variable` が対象。警告をエラーとして扱うビルドでも使えるようにする。調べた結果、`-Wtype-limits` は固定幅整数からCの整数型への変換と、Cの整数型どうしの変換でも同じ原因で出るので、対象に加えた。[要件](../specs/generated-c-warnings/requirements.md)・[設計](../specs/generated-c-warnings/design.md)・[タスク](../specs/generated-c-warnings/tasks.md)・[検証記録](../specs/generated-c-warnings/verification.md)

1は2027-01-02にPR #35、2は2027-01-03にPR #36で `main` へ統合した。

センサーの試作では、Cからフレームごとに関数を呼び、8台分の受信履歴を引き継ぐ。v0.5.0では、C側に状態の読み書き用の関数を用意する方法と、各ノードの3項目を整数24個に詰めて渡す方法を試した。受信ループをCytlusに移し、関数のローカル変数として配列を持つ方法では、関数を呼び直すと履歴が消える。そこで、C側で初期化して保持する配列を、呼び出し中だけ `&mut [NodeState]` として借りられるようにする。この形に書き直した試作は、元の形と同じ試験がすべて通った。[測定結果](../specs/repr-c-struct-slices/verification.md#センサーの試作)

`#[repr(C)]` 構造体のフィールドに固定長配列を使えるようにする変更は見送る。`extern "C"` 関数の宣言をヘッダーに出力する機能も今回の対象外とする。既存のCヘッダーと定義が重複しないよう、出力対象の選び方を別途検討する。静的な変数と `volatile` も[別々に検討する](#deferred-decisions)。

## v0.5 試作で見つかった不便の解消

2026-12-31にshunniitaが決定した。v0.5では、公開版のv0.4.0で小さな実用プログラムを2本書き、実際に詰まった箇所から次の3つを直す。

| 順 | 仕様 | 範囲 |
|---|---|---|
| 1 | `array-repeat-literals` | `[値; 長さ]` で同じ値の配列を作る。配列リテラルの末尾のカンマも受理する。[要件](../specs/array-repeat-literals/requirements.md)・[設計](../specs/array-repeat-literals/design.md)・[タスク](../specs/array-repeat-literals/tasks.md)・[検証記録](../specs/array-repeat-literals/verification.md) |
| 2 | `enum-constructor-inference` | 期待型が決まっている位置で、型引数付き列挙型の構築子の型引数を省略できるようにする。[要件](../specs/enum-constructor-inference/requirements.md)・[設計](../specs/enum-constructor-inference/design.md)・[タスク](../specs/enum-constructor-inference/tasks.md)・[検証記録](../specs/enum-constructor-inference/verification.md) |
| 3 | `export-slices-and-references` | `#[export]` 関数がCからスライスと参照を受け取れるようにする。[要件](../specs/export-slices-and-references/requirements.md)・[設計](../specs/export-slices-and-references/design.md)・[タスク](../specs/export-slices-and-references/tasks.md)・[検証記録](../specs/export-slices-and-references/verification.md) |

3つは2026-12-31にPR #30・#31・#32で `main` へ統合した。同日、試作の2本を新しい書き方に直し、元の試験がすべて通ることと、次の効果を確かめた。

| 試作 | 構築子の型引数 | 並べて書いた `0` | 受信データ |
|---|---|---|---|
| 受信データの解析 | 13か所 → 0 | 39個 → 0 | C関数を呼んで取りに行く → Cが受信バッファを渡す |
| SQLiteの集計 | 8か所 → 0 | 96個 → 0 | — |

コードの行数の差は小さい（148 → 142行、134 → 131行）。Cortex-M4向けの `-Os` の実行コードは1,998 → 2,038バイトで、ほぼ変わらない。

| 試作 | 内容 | v0.4.0での不便 |
|---|---|---|
| 受信データの解析 | freestanding、ヒープなし。CRC検査・温度換算・中央値・異常検知を行い、結果をCへ返す | Cからバッファを渡せない。型引数の明示が13か所。`0` を39個並べる |
| SQLiteの集計 | hosted。標準入力の行をSQLiteに保存し、名前ごとに件数・平均・中央値を出す | 型引数の明示が8か所。`0` を96個並べる |

試作で優先度が変わったもの:

- 値を返す `match` は実装済みだった
- 配列の定数は急がない。関数の中に書いた256要素の表は、最適化したGCC（x64）とClang（Cortex-M4）の出力でスタックに載らなかった
- 仮引数の `mut`、型の別名、構造体の `==`、ループのラベルは、2本とも必要にならなかった
- 静的な変数と `volatile` は、当初v0.6の候補に挙がったが、引き続き保留する。試作ではノードごとの状態とレジスターの読み取りをC側に置いた

v0.6で直した警告（どちらも生成CにCコンパイラの警告が出るだけで、実行結果には影響しない）:

- `c_int` から固定幅整数への変換で、GCCの `-Wextra` が `-Wtype-limits` の警告を出す（SQLiteの試作で3件）
- `take([f()?, 2])` のように `?` を含む配列リテラルを実引数に直接書くと、使われない一時変数が残り、`-Wunused-variable` の警告が出る

## v0.4 可変長の所有配列

2026-12-26にshunniitaが決定した。v0.4ではコピー可能で型引数に使える要素型を持つ可変長の所有配列を導入する。

同日に決めた方針:

- 初版の要素型は、現行の型引数として有効で `Copy` を満たす型に限定する。move型の要素は要素ごとの解放規則が、タプルとCの整数型の要素は型引数の制限の拡張が要るため後続に回す
- 確保はC99の実効型規則と既存のスライス契約を満たすため、型付きの専用領域を使う。v0.3の `alloc.Allocator` の契約は変更しない
- 固定領域とヒープは型付きの確保元を表す1つの型にまとめ、操作ごとに引数で渡す。同じ関数を固定領域でもヒープでも使えるようにする
- v0.3の `alloc.Allocator` ラッパーの流用は初版の対象外とする
- 固定領域の容量は要素数で指定し、1つの固定領域で同時に生存できる配列は1本とする。解放すれば同じ確保元で再び作成できる
- 所有配列の `for` 走査中は、その配列の要素の書き換えも拒否する。固定長配列のように開始時に全体を保存すると、隠れた確保が必要になるため
- freestanding出力と、hosted出力で所有配列に固定領域だけを使うプログラムには、所有配列に由来するヒープ確保の補助関数を出力しない
- ジェネリックなスライス引数とスライスの `for` 走査は、`owned-array` とは別の仕様にする。所有配列自体は型仮引数 `T` を持つ汎用関数からも添字・長さ・`for` 走査を扱えるようにする

| 順 | 仕様 | 範囲 |
|---|---|---|
| 1 | `owned-array` | コピー可能で型引数に使える要素型を持つ可変長の所有配列の作成・追加・取り出し・容量拡張・読み書き・スライス借用・`for` 走査・解放。[PR #27](https://github.com/shunniita/cytlus/pull/27) で統合。[要件](../specs/owned-array/requirements.md)・[設計](../specs/owned-array/design.md)・[検証記録](../specs/owned-array/verification.md) |
| 2 | `generic-slices` | 型仮引数に依存する `&[T]`・`&mut [T]` とスライスの `for` 直接走査。[PR #28](https://github.com/shunniita/cytlus/pull/28) で統合。[要件](../specs/generic-slices/requirements.md)・[設計](../specs/generic-slices/design.md)・[タスク](../specs/generic-slices/tasks.md)・[検証記録](../specs/generic-slices/verification.md) |

2026-12-29にshunniitaが、v0.4はジェネリックなスライス引数まで入れてから公開すると決めた。所有配列だけを先に出すと、利用者が所有配列専用の関数を書き、後で書き直すことになりやすいためである。

## v0.3 文字と所有する文字列

2026-12-19にshunniitaが決定した。v0.3 では文字型と `str` の操作を加え、そのうえで実行時に長さが決まる文字列を扱えるようにする。

同日に決めた方針:

- 文字型 `char` は Unicode スカラー値（U+0000〜U+10FFFF、サロゲートを除く）を表す。Cの `char` は従来どおり `c_char`・`u8`・`b'A'` で扱う
- ヒープを確保する関数は allocator を引数で受け取る。暗黙に `malloc` を呼ぶ型は作らない。確保の失敗は `Result` で返す
- hosted出力には `malloc`・`free` を使う allocator を同梱する。freestanding出力には同梱せず、利用者が固定領域などから allocator を作って渡せるようにする
- ヒープを使わない部分（`char` と `str` の操作）を先に仕上げる。前半だけでも単独で使える

| 順 | 仕様 | 範囲 |
|---|---|---|
| 1 | `char-type` | `char` 型と文字リテラル `'a'`、エスケープ、比較、`match` の pattern、`u32` との相互変換（範囲外は失敗）、`io` での出力。[PR #13](https://github.com/shunniita/cytlus/pull/13) で統合 |
| 1.5 | `c-internal-linkage` | 公開の `main` と `#[export]` 以外の定義済み関数を内部リンケージで出力し、到達しない関数は root module からも除く。2026-12-22 に [PR #14](https://github.com/shunniita/cytlus/pull/14) で main に統合。[要件](../specs/c-internal-linkage/requirements.md)・[検証記録](../specs/c-internal-linkage/verification.md) |
| 2 | `str-operations` | 文字境界を検査した部分文字列と UTF-8 検査済みの `&[u8]` を成功分岐で借用文字列として扱う。文字単位の走査と辞書順比較も含む。[要件](../specs/str-operations/requirements.md)。2026-12-22に文字単位の走査と辞書順比較を[PR #16](https://github.com/shunniita/cytlus/pull/16)で部分統合。部分文字列と UTF-8 検査は2026-12-23に[PR #18](https://github.com/shunniita/cytlus/pull/18)で統合。[検証記録](../specs/str-operations/verification.md) |
| 3 | `allocator` | allocator の型と確保・解放の契約、hosted用の同梱 allocator、固定領域から確保する allocator。[PR #21](https://github.com/shunniita/cytlus/pull/21) で統合。[要件](../specs/allocator/requirements.md)・[設計](../specs/allocator/design.md)・[検証記録](../specs/allocator/verification.md) |
| 4 | `owned-string` | `string.String` を作成し、文字や文字列を追加して、借用・解放できる。[PR #23](https://github.com/shunniita/cytlus/pull/23) で統合（`4e860f8`）。[検証記録](../specs/owned-string/verification.md) |
| 5 | 文字列の負の添字を統一 | `str`・`strview`・`string.String` の1バイト添字の判定を [PR #24](https://github.com/shunniita/cytlus/pull/24) で統一（`c22461b`）。[検証記録](../specs/str-operations/verification.md) |

所有文字列の追加と添字の変更は別々に検証した。Windows と WSL Ubuntu で各14,578件を比較し、添字の変更による差は `t[-1]` の hosted・freestanding の2件だけだった。3型とも `s[-1]` と `s[-(1)]` はコンパイル時に拒否し、`s[0 - 1]` と変数による負の添字は実行時に停止する。[v0.2 からの移行](../../docs/RELEASE-v0.3.0.md)

`char-type` は 2026-12-21 に全タスクの実装とローカル検証を終えた。Windows と WSL Ubuntu の標準検証・文書検査が同じ版で成功し、開始版との生成 C の比較（2,348件）に差分はない。作業の中で、参照されない std の関数を意味解析の前に関数単位で省く仕組みを入れた（std に関数を足しても、それを参照しないプログラムの生成 C は変わらない）。[検証記録](../specs/char-type/verification.md)

所有文字列からはコピー可能な `str` を取り出せない。読み出しには `strview` や `&[u8]` を使い、借用中は元の値の変更・移動を禁止する。所有文字列は自動では解放されない。作成時と同じ確保元に `string.free` で返す。[後始末と失敗時の回復例](../../docs/LANGUAGE_SPEC.md#所有文字列)

### 技術的負債（2026-12-21 棚卸し）

`char-type` までに見つかった7件。非公開関数の外部リンケージは先に解消することに決めた。残りは`str-operations` に関わる条件と、別に扱う改善に分けて記録する。

`str-operations` の要件・設計で扱う条件:

| 件 | 現状 | 扱い |
|---|---|---|
| `impl` メソッドの C 名 | `cytlus_impl_fn_N` の番号は std の全 `impl` メソッドの宣言順で決まり、`docs/TRAITS.md` の診断例は `io.cyt` の行番号を引用する | std に `impl` を足すときは既存ファイルの末尾に置く。並べ替えるなら生成 C の比較と `tests/run_docs.py` を再実行する（[char-type 設計](../specs/char-type/design.md)） |
| 非公開関数の外部リンケージ | 旧版では `std.char_from_u32` や利用者の非公開関数が別の C ファイルの同名関数と衝突した。 | `c-internal-linkage` で解消。2026-12-22 に双方の関数を呼び分けられることを[確認](../specs/c-internal-linkage/verification.md)。C から名前で呼ぶ関数には `#[export]` が必要。 |
| std の閉包のたどり方 | `BundledStd::omit_unused_functions` は修飾なしの呼び出しだけをたどる。仮引数は除外するが、std の関数と同名の局所変数や無名関数の仮引数を呼ぶと、不要な関数を残す | std ではその書き方をしない。std の中で修飾付きの呼び出し・メソッド・合成する補助関数からの参照を入れるなら、たどり方を見直す（[char-type 設計](../specs/char-type/design.md)） |

別に扱う改善:

| 件 | 現状 | 当面の運用 |
|---|---|---|
| 停止先の実行確認 | `tests/freestanding/run_matrix.ps1` は標準検証にも CI にも入っていない | 停止処理を変えたら手動で実行する。CI への追加を検討する |
| 浮動小数の書式の試験 | `tests/io_print/test_suite_float.py` は Linux CI だけで実行され、標準検証に入っていない | 文書の例を変えたら `python3 -B tests/io_print/test_suite_float.py` も実行する |
| `unit_type_arguments` の断続的な失敗 | Windows で os error 5 になったとの報告がある。原因は未確定 | 再発したら失敗ログ・パス・同時に動いていた処理を残し、ファイルロックと出力先の競合を切り分ける |
| io-input の locale 群 | WSL Ubuntu に C・C.utf8・POSIX しかなく、16構成とも未実行 | 実行するときは専用ディレクトリを `LOCPATH` に指定して `localedef --no-archive -i de_DE -f UTF-8` で作り、小数点がカンマになることを確かめる。`str` の比較をバイト単位にするなら `str-operations` には関わらない |

## v0.2 標準入出力

2026-12-12にshunniitaが決定した。v0.2 では、Cのラッパーなしで標準入力・標準出力・標準エラーを使えるようにする。ヒープを使わず、読み込みは呼び出し側のバッファへ書き込む。

同日に決めた方針:

- 入出力の失敗は `Result` で返す。副作用を値として扱い、`?` と `errdefer` で処理する
- 同梱モジュール `io` に置き、`import io;` で使う
- 書式付きの出力は `printf` と `sprintf` の再現に限る。それとは別に、変換せずに値を渡せる簡単な出力関数を用意する。整数・`bool` などは関数側が受け取って文字に変換する
- freestanding 出力には `io` を含めない。使うと「存在しないモジュール・関数」のエラーにする。必要なら利用者が自分で実装する

2026-12-12に追加で決めた方針（`io-print` の要件の準備で、今の言語では `io.print(42)` と `Result<Unit, E>` が書けないと分かったため）:

- generic 関数の型引数を実引数の型から推論する。決まらない場合は従来どおり明示を求める。すべての generic 関数に効く
- `Unit` を型引数に許し、値 `()` を導入する。`io.print(x)?;` のように成功時の値を持たない `Result` を扱える
- 出力する値は1回の呼び出しで1つ。複数を並べるときは `printf` を使う
- 出力用の trait を用意し、利用者の struct・enum もそれを実装すれば出力関数に渡せる
- trap で停止するときも、成功を返した出力は失わない
- 浮動小数点は、読み戻すと同じ値になる最短の10進表記で出す。別の仕様に分ける

| 順 | 仕様 | 範囲 |
|---|---|---|
| 1 | `generic-type-argument-inference` | generic 関数の呼び出しで、型引数を実引数の型から推論する |
| 2 | `unit-type-arguments` | `Unit` を型引数に許し、値 `()` を導入する |
| 3 | `io-print` | 標準出力と標準エラーへ `str`・`&[u8]`・整数・`bool`・出力用 trait を実装した型の値をそのまま渡して書き出す。改行とflushを含む |
| 4 | `io-print-float` | `f32`・`f64` を最短の10進表記で出力する |
| 5 | `io-printf` | `printf` と `sprintf` を再現する。書式文字列と引数の型の対応はコンパイル時に検査する。`sprintf` は呼び出し側のバッファへ書き、収まらなければ `Result` の失敗を返す |
| 6 | `io-input` | 標準入力から呼び出し側の `&mut [u8]` へ読み込む。読んだ長さ、行単位の読み込み、EOF、バイト列から整数への変換を含む |

合格条件は、hello world、入力をそのまま返す echo、整数を読んで合計を出すプログラムをCytlusだけで書けること。

`io-printf` は可変個の引数を受け取る。v0.1 で扱わないと決めた「Cの可変長引数」とは別の論点で、Cytlusの関数としての可変長引数の形は `io-printf` の要件で決める。

## v0.1 リリース計画

2026-12-05にshunniitaが決定した。C連携を仕上げてから v0.1.0 を出す。ほかの言語機能は v0.1 の後に追加する。

### 承認

1. 済: `checked-shifts` を再レビューし、2026-12-05に承認した。
2. 済: 既存の仕様を機能のまとまりごとに一括承認した（2026-12-03〜06）。まとまりごとに、できるようになったこと・短いコード例・主な設計判断・既知の制限を説明し、shunniita の承認を得た。逐語レビューではない。
3. 2026-12-09にshunniitaが、修正版`05863e8d`を対象にC連携7仕様を正式承認した。`c-interop-acceptance`、`c-scalar-types`、`c-float-boundary`はタスクを承認した。`opaque-handles`、`c-buffers-and-strings`、`c-callbacks`、`export-headers`は要件・設計・タスクを承認した。対象コミットと文書のハッシュは各`spec.json`に記録した。

### C連携の仕様

合格条件は、テスト用に自作したCライブラリをC側のラッパーなしで呼べることと、そのライブラリからCytlusの公開関数を呼べることとする。ライブラリには、バッファと長さ、ハンドルの生成と破棄、エラーコード、`double`、コールバックを使うAPIを含める。

| 順 | 仕様 | 範囲 |
|---|---|---|
| 1 | `c-interop-acceptance` | 合格条件のCライブラリとシナリオを先に用意し、各仕様の完了ごとに通る範囲を広げる |
| 2 | `c-scalar-types` | `size_t` と `char`・`short`・`int`・`long`・`long long`（各 `unsigned` を含む）を、`extern` と `#[export]` の宣言だけで使える型にする。計算には固定幅整数へ変換させ、値が収まらない変換はtrapする。汎用の `usize` は導入しない |
| 3 | `c-float-boundary` | `f32`・`f64` を C の `float`・`double` として引数・戻り値・`#[repr(C)]` のmemberで受け渡す。使っている型ごとに、生成Cへ形式のコンパイル時検査（`FLT_RADIX`・`FLT_MANT_DIG`・`DBL_MANT_DIG` など）を入れる。検査で止まった場合の案内として `-mdouble=64` などの設定を文書に載せる |
| 4 | `opaque-handles` | `extern "C" type File;` のように中身のない型を宣言し、Cではポインターとして扱う。値渡しは所有の移動、`&`・`&mut` は借用、NULLを返し得る戻り値は `Option` で受け取る。ポインター演算は入れない |
| 5 | `c-buffers-and-strings` | スライス引数と長さの引数を宣言で結び付け、呼び出し側は長さを書かない。`str` を読み取り専用の `&[u8]` として見る操作、`str` を `const char*` として渡す変換（途中の0バイトはtrap）、バイトリテラル `b'A'`、C側が `char*` のバッファを表す要素型 `c_char` |
| 6 | `c-callbacks` | トップレベルの `fn` をCの関数ポインターとして渡す。呼び出し中にだけ呼ばれるコールバックに限り、`user_data` を `&mut T` で渡せる。後から呼ばれるコールバックは状態を持たない関数に限る |
| 7 | `export-headers` | `#[export]` 関数のCヘッダーを生成する |

`c-float-boundary` の実装と検証を完了した。`double_scale` はC連携の必須シナリオになった。旧PR #134・[検証記録](../specs/c-float-boundary/verification.md)

`opaque-handles` の実装と検証を完了した。ハンドルの生成・破棄と生成失敗（NULL）の2シナリオがC連携の必須になった。[検証記録](../specs/opaque-handles/verification.md)

2 は 5 の前提で、3 と 4 は 2 の後に並行して進められる。関数ポインターの受け渡しは、2026-08-22に承認した「ジェネリクスに関数ポインターによる動的dispatchを採らない」とは別の論点で、矛盾しない。

v0.1 に入れないもの: Cの可変長引数、Cのグローバル変数、マクロ・定数の取り込み、`void*`、Cから返る `const char*` の受け取り、文字型、所有する文字列型、Cの整数型（`c_int` など）を `#[repr(C)]` のmemberに使うこと。必要な場合はC側に小さな関数を書いて包む。最後の項目は、使いたいCライブラリが出てきたら、後続の仕様（候補名 `c-scalar-struct-fields`）で扱う（2026-12-06決定）。

### 並行する作業

済: `linux-float-qualification` で、浮動小数点の認定にELFとglibcのランタイム識別を加えた。2026-12-06に旧PR #129でmainへ統合した（`b3db5454`）。WSL2のUbuntuで16構成と校正2件の候補が通り、標準検証も全段成功した。Ubuntu CIには `float`・`float-release` を実行する `float-linux` ジョブを加えた。認定記録の掲載は v0.1.0 のリリース作業で、Windowsの記録とOSごとに分けて行う。[検証記録](../specs/linux-float-qualification/verification/linux.md)

### 対象環境と配布

- 保証する環境: Windows x64（gcc、clang、MSVC）と Linux x64（gcc、clang）
- macOS は未検証と明記する。対応は v0.1 の後に別の仕様で検討する
- 配布: GitHub Releases に Windows x64 と Linux x64 向けの `cytlusc` と文書を置く
- v0.1 の後に検討すること: パッケージマネージャーやWindows Storeでの配布、バージョンと環境の管理

## Overview

この節は型・意味解析導入前の計画を残したもの。現在の実装状況と残検証は下のSpecs節を参照する。

Cytlusコンパイラに型の内部表現と意味解析フェーズを導入する。現在ASTの型はすべて
`String` で、`codegen` が `"[i32; 3]"` を文字列として再パースしている。意味解析パスは
存在せず、未定義変数・引数個数の不一致・型注釈なし配列・値としてのif式・Cの予約語との
衝突がいずれも診断なしでCへ流れる。

この土台は配列引数・Option/Result・境界チェック・ジェネリクスすべての前提になるため、
機能追加より先に確定させる。範囲が大きいので複数のspecへ分割し、各specが独立して
承認・検証できる境界を持つようにする。分割は進行中に見直すため、依存は spec 名で書く。

## Approach Decision

- **Chosen**: 分割して積む。型表現と名前解決を先に据え、型検査、可変性、配列引数の意味、
  Cターゲットの安全性と忠実性をその上に積む。現在の一覧は下の Specs 節が持つ。
- **Why**: 一枚岩で進めると境界の曖昧さ起因の反例が実装後に大量発生する。
  `structured-error-reporting` の初回レビューで実証済み。承認ゲートを増やして
  1specあたりの検証面積を小さく保つ。
- **Rejected alternatives**:
  - 単一spec: 受入基準が数十項目になり、レビューで境界の曖昧さを切り分けられない。
  - 型表現だけを切り出して意味解析を後回し: 型表現の妥当性は名前解決の要求から
    決まるため、単独では設計判断の根拠が足りない。

## Scope

- **In**: 型の内部表現、型注釈構文の一本化、スコープと名前解決、型検査と推論、
  束縛の可変性、固定長配列引数の意味、Cターゲット固有の忠実性
- **Out**: if式の値としてのサポート、参照・alias、mutable parameter構文、
  ジェネリクス、Option/Result、境界チェック

## Constraints

- 外部crateを追加しない（steering `tech.md`）
- 診断の値表現・位置情報・表示・回復は `structured-error-reporting` が提供済み。
  書式と `Span` の形は変更しない
- 型注釈は文字列から型IDへ変わるため、`numeric-literal-and-terminal-fidelity` の
  Revalidation Trigger に該当する。同specの受入基準を同じoracleで再確認する
- ジェネリクスは単相化で実装する（steering `tech.md`）。ジェネリクス自体は本ロードマップの
  範囲外だが、型表現の選択はこの前提に縛られる。`type-system-and-semantic-analysis` の
  designは「型を構造として保持し、
  将来 type parameter を substitute できる形か」を選定基準に含める。この選択は片方向に
  可逆で、後から function pointer による動的dispatchを足しても単相化済みコードは壊れない。
  逆向き（動的dispatch前提で組んでから単相化へ寄せる）は生成Cの形が変わるため高くつく

## Boundary Strategy

- **Why this split**: 依存が一方向に流れる。型表現が無いと型検査は書けず、
  型検査が無いと `f32` サフィックスの型が決まらない。可変性は型検査の完了後に
  着手でき、配列値の意味はその後、配列引数の意味はさらにその後になる（seam 5、解消済み）。名前の安全性は算術検査の前提になる。
  算術検査が導入する識別子の命名を、名前側が所有するためである。

- **Shared seams to watch**:

  1. **`type-system-and-semantic-analysis` ↔ `array-parameter-semantics`（配列型引数、解消済み）**:
     前者の共通型注釈構文は文法として4箇所すべてで配列型を受理する。
     前者が置いた「semaが未対応の明示診断で拒否する」期限付きguardは撤去した。
     `array-parameter-semantics`は配列parameterと配列returnを値コピーで受理し、
     `array-value-semantics`の表現でCへ変換する。

  2. **`core-type-checking-and-inference` ↔ `numeric-literal-and-terminal-fidelity`（暫定境界の撤去）**: 後者の
     Temporary Path Contract は `src/numeric_context.rs` の撤去条件を
     「Semantic Analyzerが各integer literalへ解決済み型を付与し、R2 testsを同じoracleで
     通す」と定めている。整数リテラルへの型付与は推論・型検査なので、引き継ぎ先は
     `core-type-checking-and-inference`。同specの要件に「R2テストを同じoracleで通したまま
     `numeric_context` を撤去する」を明記する。落とすと暫定境界が永住する。

  3. **`core-type-checking-and-inference` → `c-target-fidelity`（`f32` リテラル）**:
     `3.14` に `f` サフィックスを付けるにはその式の型が `f32` だと分かっている必要がある。
     括弧整理は `type-system-and-semantic-analysis` 完了後すぐ着手できるが、
     `f32` の項目だけは型検査に依存する。

  4. **`binding-mutability-and-assignment` の snapshot churn**: 非mut変数への `const` 付与と
     fixtureの `let mut` 移行はどちらも全corpusを書き換える。`const` の出力方法を
     `c-target-fidelity` へ回すと同じcorpusを二度目視レビューすることになるので、
     同specのdesignで決めて同じ波で更新する。

  5. **`binding-mutability-and-assignment` → `array-value-semantics`（配列値のコピー、解消済み）**:
     `array-value-semantics`は配列値をstruct wrapperで表し、値のコピー、配列型の初期値、
     配列リテラルの要素、structリテラルのfieldと配列全体の代入を標準Cで生成する。
     実装と個別検証で、要件3.8の暫定拒否を撤去し、不変localの`const`とコピーを両立できることを
     確認した。この記録は共有境界の技術的な解消を示し、feature検証GOやrelease承認を示さない。

## Name Resolution Policy

`type-system-and-semantic-analysis` が実装する方針。designフェーズではなく要件レベルで
固定する。

- **`let` の宣言名は、initializerを解析する前に現在のscopeへ登録する**。initializer内で
  その名前を参照した場合、外側の同名束縛へfallbackせず、参照位置へ「初期化前使用」の
  診断を1件出す。
  - **Why**: Cは宣言子の時点で新しい束縛のscopeが始まる。外側へ解決する規則にすると
    `let x = 1; { let x = x + 1; }` はCytlusでは2を意味する一方、生成Cは自分自身の
    未初期化値を読む。実測ではgccが `'x' is used uninitialized` を出し、終了コードは
    2ではなく121になった。
  - Rejected: initializerを外側の束縛へ解決する（Rust方式）-- 意味を保つにはcodegenで
    alpha-renamingが要る。原則6「Readable Generated Code」を損ない、shadowingを含む
    全ソースの文字単位互換も壊す。
  - Rejected: shadowing自体を禁止 -- 被shadow名を参照しない正当なshadowingまで巻き添えにする。

- 同一スコープの再宣言は禁止、内側スコープでのshadowingは許可する。
  **initializerが被shadow名を参照しないshadowingに限り**、Cのブロックスコープへ
  そのまま写像でき、codegenの追加コストは無い。

- **`Unit` はすべての宣言名で予約する**（関数名、parameter名、local binding名、struct名）。
  `Unit`はCytlusの組み込み型であり、既存の名前解決と診断の契約を維持するため、生成Cから
  `typedef void Unit;`を削除した後も宣言名には使わせない。型名と値名の同名宣言も拒否する。

- **明示 `-> Unit` と戻り値省略は同じ `Unit` 型へ正規化し、Cは常に `void` を出す**。
  表記由来をsemanticへ持ち込まない。現corpusは全34関数が明示戻り値を持ち、戻り値省略も
  `-> Unit` も `-> void` も0件のため、正規化で失う文字単位互換は無い。
  `typedef void Unit;`は`c-target-fidelity`で削除する。これは生成C snapshotを更新する意図的な
  出力変更であり、Cytlusの型検査、名前予約、診断、関数呼び出し規則は変更しない。
  - Rejected: 表記由来を解決済み型へ持たせる -- 守る対象がcorpusに存在しない。

## Mutability Policy

`binding-mutability-and-assignment` が実装する方針。designフェーズではなく要件レベルで
固定する。

- `let x` はimmutable、`let mut x` のみ更新可能
- `x = ...` に加えて `x.field = ...` と `x[index] = ...` もrootの `x` に `mut` を要求する
  （root-binding方式）
- 値のparameterはimmutable。`&mut T`のparameterは参照先だけを更新できる。parameter名の前に `mut` を書いた場合は汎用パースエラーに
  落とさず、「parameterのmutは未対応」の専用診断で拒否する
- `mut p: T`構文は対象外。参照越しの更新は`second-class-references`が扱う
- 再宣言とshadowingは名前解決の規則なので、下の Name Resolution Policy が持つ。
  実装は `type-system-and-semantic-analysis`
- 要件はCytlus上のimmutabilityを規定する。Cの `const` 出力方法は同specのdesignで決める

## Numeric Semantics Policy

`core-type-checking-and-inference` が実装する方針。designフェーズではなく要件レベルで
固定する。規則そのものは
steering `tech.md` の「数値意味論」が正本で、ここには選択の理由だけを残す。

- **bareな整数演算は常にtrapし、wrapは明示的な`wrapping_*`演算に限る**。Cytlus上で常に
  定義済みとし、Cのsigned overflow UBを持ち込まない。bare演算が「Safety by Default」を、
  意図してwrapするhot pathの`wrapping_*`が原則2「Zero-cost Abstractions」を担う。
  - Rejected: debug=trap / release=wrap -- 同じソースの結果がprofileで変わり、portableな
    release loweringとprofile別の検証行列も必要になる。
  - Rejected: Cのsigned overflow UBをそのまま採用 -- Portability Firstを直接損なう。

- **暗黙変換は一律禁止**。拡大変換も符号混在も例外にしない。原則1に忠実で、規則が1行で済む。
  - Rejected: 無損失な拡大だけ許す -- `u32 + i64` のようにどちらへも無損失に収まらない
    組み合わせのために追加規則が要り、判断基準「初心者が1週間で理解できるか」を割る。

- **リテラルは文脈で型付け、文脈が無ければ `i32`、収まらなければ診断**。
  `numeric-literal-and-terminal-fidelity` R2.4「整数リテラルの値を黙って変更しない」の
  素直な帰結であり、現行codegenの「型注釈なしは `i32`」フォールバックとも一致する。
  - Rejected: 値が入る最小型へ自動拡大 -- `let x = 3000000000` と
    `let y = 3000000000 - 1` で型が変わりうるなど、規則が非自明になる。

- **`int` / `uint` は導入しない**。既定の整数幅を変えるフラグも設けない。
  - Rejected: `--default-int=i64` -- ソースの意味がコンパイルフラグに依存し、事前
    コンパイルしたライブラリと利用者コードで整数幅が食い違う。Portability Firstに反する。

- **サフィックス付きリテラルはサフィックスの型を持つ**。「型を持たない」の対象はサフィックス
  無しのリテラルに限る。値がその型に収まらない場合と、文脈の型注釈と矛盾する場合はいずれも
  診断とする。現状は `let x: i32 = 1u64;` が `i32 x = 1;` を、`300i8` が `i32 x = 300;` を
  診断なしに生成しており、サフィックスは字面から捨てられている。`core-type-checking-and-inference` でこれを閉じる。
  - `isize` / `usize` はCytlusの型として導入しない。サフィックスとしても拒否する。

- **回帰面**: 型注釈のない整数リテラルで `i32` に収まらない値（`i32::MAX` 超〜`i64::MAX`）は、
  現在 `let x = 9223372036854775807;` が `i32 x = 9223372036854775807;` として診断なしに
  通っている。上の決定どおりなら `core-type-checking-and-inference` でこれが診断へ変わる。
  `numeric-literal-and-terminal-fidelity` R2.4/R2.5 は値の保持を定めており受理までは
  定めていないため矛盾はしないが、受理・拒否の変更ではある。
  `core-type-checking-and-inference` の要件にこの変更を明示し、同specのRevalidationを
  同じoracleで通すこと。落とすと「従来と同じ推定結果」を掲げた
  `type-system-and-semantic-analysis` の R5.4 と衝突したまま実装へ進む。

## Existing Spec Updates

- [x] type-system-and-semantic-analysis -- 型の内部表現、型注釈構文の一本化、
  スコープと名前解決、未定義変数・関数・型・フィールド、関数シグネチャと引数個数、
  診断時のCodegen抑止。当初のProject Descriptionが抱えていた型検査・可変性・
  配列引数の意味・Cターゲット忠実性は下の4specへ分配する。Dependencies: none

## Superseded Ownership

分割前に書かれた委譲記述が、承認済みspecへ残っている。承認記録を保つため原文は
書き換えず、読み替えをここで固定する。

| 原文の所在 | 原文の委譲先 | 現在の所有 |
|---|---|---|
| `core-type-checking-and-inference` の Adjacent expectations（整数の実行時検査、明示演算） | `c-target-fidelity` / 将来仕様 | bare演算のtrapは`checked-integer-arithmetic`、明示的wrapは`explicit-wrapping-operations`（6演算実装済み、最終検証は下記Specs節） |
| `type-system-and-semantic-analysis` の Adjacent expectations（Cの予約語との衝突） | `c-target-fidelity` | `c-target-name-safety` |
| `checked-integer-arithmetic` Requirements 4.6、同注記、Design Out of Scope（旧debug/release規則） | release wrap、profile flag、明示演算を後続へ委譲 | bare演算のtrapは`checked-integer-arithmetic`、明示的wrapは`explicit-wrapping-operations`（6演算実装済み）、方針はsteering |
| `integer-shift-semantics` の `wrapping_shl` / `wrapping_shr` の委譲 | `explicit-wrapping-operations` | 本仕様の対象外。shift量の剰余化などは別の判断で、送り先の仕様は未定 |
| `checked-integer-arithmetic`、`c-target-name-safety`、`type-system-and-semantic-analysis`の配列長上限に関する委譲記述 | `c-target-fidelity` | [`target-array-length-limits`](../specs/target-array-length-limits/requirements.md)（main統合済み） |
| `c-target-fidelity` requirements の Out of scope / design Non-Goals（float加減乗算のoperand順序） | 新設しない | `EO-POLICY`を適用する`expression-evaluation-order` Requirements 1.1。既存floatの丸め・除算検査は維持 |
| `binding-mutability-and-assignment` design Non-Goals / Out of Boundary（代入・添字の順序と未順序C生成） | `expression-evaluation-order` | 非配列型にもRequirements 2.1–2.2の場所→RHS完成→storeを実装。可変性・代入先の受理は元specが所有 |
| `array-value-semantics` requirements Out of scope / 6.4、design Out of Boundary（literal、非配列代入、read添字の順序） | `expression-evaluation-order` | Requirements 1.3–1.4、2.1–2.2へ適用済み。元specの配列型代入・値コピー契約は維持 |
| `array-parameter-semantics` requirements Out of scope / 5.4、design Non-Goals（実引数どうしの順序） | `expression-evaluation-order` | Requirements 1.2の記述順をscalar/struct/arrayの実引数へ適用済み。値渡し・戻り値ABIは元specが所有 |
| `binding-mutability-and-assignment` Boundary Contextの暫定拒否とRequirements 2.1、3.1、3.2、3.8 | `array-value-semantics`の完了時に撤去・読み替え | Requirements 3.8の配列型代入の暫定拒否は撤去済み。配列型の代入先については`array-value-semantics` Requirement 3がRequirements 2.1、3.1、3.2の「配列型でない」という限定を置き換え、配列型でない代入先は引き続き`binding-mutability-and-assignment`が所有する |
| `array-value-semantics` Requirements 6.3（配列parameter、配列returnの既存の診断を変更しない）と Boundary Context の配列return担当未決定、`type-system-and-semantic-analysis`の配列parameter・配列returnの期限付きguard | 既存の拒否を維持 | 配列parameterと配列returnは`array-parameter-semantics`が値コピーで受理する。配列を選ぶ値ifは[value-if-expressions](../specs/value-if-expressions/requirements.md)が扱う。配列同士の比較は引き続き診断する。 |
| `standard-option-result`、`checked-addition`、`checked-subtraction-negation`、`checked-multiplication`、`checked-division`、`checked-remainder`、`checked-shifts`、`postfix-propagation`、`postfix-option-propagation`、`result-errdefer`、`module-imports`、`bundled-byte-search`、`iterator-for`、`std-core-functions` のローカル `std.cyt` 優先と `import std;` 必須の記述 | 各specの解決規則 | [`std-prelude`](../specs/std-prelude/requirements.md)。`std` は import なしで使え、`import std;` は互換用の無操作。ローカル `std.cyt` と対象宣言位置の名前 `std` は予約エラー |
| `float-literal-patterns` の受理規則、`match-patterns`・`let-patterns` の浮動小数点リテラルの記述 | 浮動小数点リテラルパターンの受理・照合・網羅性 | [`float-pattern-approx`](../specs/float-pattern-approx/requirements.md)。浮動小数点リテラルパターンは拒否し、ガードで `std.approx_eq` または `==` を使う |

これらは新specによる所有境界の読み替えであり、旧spec本文や承認記録を変更せず、人間が旧個別specを再承認したとは扱わない。2026-09-15の`evaluation-order-review.md`にある未実装の記述も当時の観測として読む。

## Specs (dependency order)

- [x] core-type-checking-and-inference -- `let` の型推論、演算・引数・戻り値・代入の
  型整合、配列・構造体の型検査、値としての `if` の暫定拒否、`numeric_context` の撤去。
  上の Numeric Semantics Policy のうち、型に関わる規則（暗黙変換の禁止、リテラルの型付け、
  明示変換）と整数定数式から判定できる誤りを実装する。実行時の意味は後続 spec が担う。
  bareな整数オーバーフローのtrap、実行時のゼロ除算とゼロ剰余のtrap、`MIN / -1` と
  `MIN % -1` は `checked-integer-arithmetic`。浮動小数のゼロ除算と、値域内の浮動小数リテラルを
  `f32` / `f64` へ丸める規則は `c-target-fidelity`。それまで生成Cは、これらについてCの
  未定義動作へ依存するか、Cytlusの規則を満たさないままである。いずれも Policy に対する
  一時的な不適合であり、上の 2 spec の完了をもって解消する。
  接尾辞は型付けへ移した。Numeric Semantics Policy の「接尾辞付きリテラルは自らの型を
  名乗る」を満たしている。16進の桁と接尾辞の境界も決めた。`f` は16進の桁なので、
  `0xFFf32` に `f32` 接尾辞を書いたつもりでも、字句全体が `0xFFF32` (1048370) という
  整数として読まれる。
  Dependencies: type-system-and-semantic-analysis
- [x] binding-mutability-and-assignment（feature検証GO） -- `let mut`、再代入・フィールド更新・配列要素更新、
  非mutへの `const` 付与、既存fixtureとexamplesの移行。
  Dependencies: core-type-checking-and-inference
- [x] array-value-semantics（feature検証GO） -- 配列を値としてコピーする意味とそのC表現。
  2026-09-28にfmt・不正入力のpanicを修正して再検証済み。対象コミットと検証範囲は[統合検証記録](../specs/array-value-semantics/implementation-validation.md)を参照。
  代入、初期値、配列リテラルの要素、structリテラルのfieldに配列型の値を書く形を、
  標準Cとしてコンパイルできるようにする。`binding-mutability-and-assignment`が置く
  配列型代入の暫定拒否は撤去済み。配列parameterと配列returnは`array-parameter-semantics`が値コピーで受理する。
  配列returnは2026-09-29に`array-parameter-semantics`の担当と決まった。feature検証GOは実装・要件coverage・設計・統合・境界の検証結果であり、
  requirements・design・tasksの承認やrelease承認とは別に扱う。
  Dependencies: binding-mutability-and-assignment
- [x] array-parameter-semantics（feature検証GO） -- 固定長配列引数の意味、Cで配列引数がポインタへ
  変換される問題への対処。2026-09-29に、parameterを値コピーとし、配列returnも本specに含めると決定した。
  どちらも`array-value-semantics`の表現を使う。明示的な参照渡しは`second-class-references`が扱う。
  Dependencies: core-type-checking-and-inference, array-value-semantics
- [x] c-target-name-safety -- Cytlusの識別子がそのままCの識別子になることで生成Cが壊れる経路を
  塞ぐ。名前の衝突は 2 群へ分ける。Cのキーワード・取り込むヘッダのマクロ・prelude の型名は
  診断で拒否し、対応規格 C99・C11・C17・C23 のいずれかが予約する標準ライブラリの外部名・
  ヘッダ由来のファイルスコープ名
  （`size_t`、`FILE` など）・予約アンダースコア名は Cytlus では受理して生成C側の名前だけを
  変える（後者を拒否すると `remove` や `time` が関数名に使えなくなる）。
  生成Cに現れる識別子の命名を1つのレジストリが所有し、コンパイラ導入識別子もそこから配る。
  予約規則とpreludeの内容は1つのmanifestを正本にする。
  Dependencies: core-type-checking-and-inference
- [x] checked-integer-arithmetic -- 整数演算がCの未定義動作へ落ちる経路を塞ぐ。
  オーバーフロー（`+`、`-`、`*`。符号付きと符号なしの両方。単項 `-` は符号付きのみ）、
  ゼロ除算とゼロ剰余、`MIN / -1` と `MIN % -1`。検査に失敗した実行経路を停止させ、
  停止の入口を1点へ集約する。検査を挟んでも各オペランドを左から右へちょうど1回だけ評価する
  （Cは実引数の評価順序を順序付けないため、コンマ演算子の順序点で固定する）。
  ビルドprofileのフラグは未実装なので debug 相当（trap）として振る舞う。
  Dependencies: c-target-name-safety
- [x] codegen-modularization -- `CodeGenerator::new(&ValidatedProgram).generate()` と生成Cを
  変えずに、`src/codegen.rs` の責務を段階的に分ける。最初に同居するunit testを
  `codegen/tests.rs` へ移し、次に純粋な生成処理であるcast helper、checked arithmetic helper、
  hosted trap entryを子moduleへ切り出す。declarator・式・文の分割はこのspecで先取りせず、
  最初の分割後に結合度を再計測して判断する。
  Dependencies: c-target-name-safety, checked-integer-arithmetic
- [x] c-target-fidelity -- 生成Cは通るが、Cytlusの規則やCの慣行に対して忠実でない点。
  値域内の浮動小数リテラルを `f32` / `f64` へ丸める規則、`f32` リテラルのC表現、
  浮動小数のゼロ除算、Codegen固有の可読性と移植性（`if` 条件の余分な括弧が誘発する
  clang `-Wparentheses-equality` を含む）、prelude の `typedef void Unit;` の削除。
  [`c-target-fidelity/boundary-review.md`](../specs/c-target-fidelity/boundary-review.md)の
  `BR-SPLIT`承認により、配列長上限は後続specへ分離した。
  Dependencies: checked-integer-arithmetic, codegen-modularization
- [x] integer-shift-semantics（feature検証GO） -- `<<` と `>>` を新規導入する。shift量が負または型幅以上の場合、
  符号付き左shiftの負値とoverflow、負の符号付き整数の右shiftをCytlus上で定義する。意味解析が型と演算計画を決め、
  CodegenはCの未定義動作・処理系定義動作へ依存せず、左右を1回ずつ左から右へ評価する。
  Dependencies: checked-integer-arithmetic, codegen-modularization
- [x] bitwise-logic-operators（feature検証GO） -- `&`、`|`、`^`、`~` を導入する。
  `SHIFT-SCOPE`の承認により`integer-shift-semantics`の直後に行う。shiftと同じく、既存経路の修復では
  なく演算子4個の新規導入である。
  比較との結合の強さは2026-09-19の`BITWISE-PRECEDENCE`で決定した。Cとは異なり、
  `x & 1 == 0` は `(x & 1) == 0` と読む。
  幅はCytlusの型の幅とし、Cの整数拡張後の幅に依存させない。`~`だけがこの差を値として露出する。
  Dependencies: integer-shift-semantics
- [x] expression-evaluation-order（feature検証GO） -- `EO-POLICY`と
  `EO-ASSIGN-ORDER`をfloat加減乗算、比較、実引数、配列・struct literal、read添字、全代入へ適用。
  必要なcaptureと場所anchor、名前付きaggregate backing、非literal while保護により、
  左から各1回・場所→RHS完成→store・短絡/分岐/反復/再帰を維持する。
  2026-10-03にWindows X64で標準検証14/14段（float・float-releaseを含む）が成功し、
  [再判定](../specs/expression-evaluation-order/validation.md)でGOとした。Linuxのfloat 2段は既存の環境制約で失敗したままで、
  Linuxの正式認定は`c-target-fidelity`の判断に残る。feature検証GOはrelease承認や人間のレビューとは別に扱う。
  2026-10-02の要件承認と[工程進行の委任](../specs/expression-evaluation-order/workflow-delegation.md)に基づき進行し、
  design/tasksの進行許可と個別の人間レビューを区別する。
  Dependencies: c-target-fidelity, codegen-modularization, array-value-semantics, array-parameter-semantics

- [x] explicit-wrapping-operations（2026-10-12 ローカルfeature検証GO） --
  add/sub/mul/neg/div/remの6演算を実装。negは符号付き4型、div/remのゼロ除数は停止を維持する。
  [構成別検証](../specs/explicit-wrapping-operations/verification/matrix-2026-10-12.md)は全16構成成功。
  [最終検証](../specs/explicit-wrapping-operations/implementation-validation.md)は標準14段・要件43件・独立レビューを確認。
  人間レビューは仮承認により後回しとし、release承認と区別する。
  Dependencies: checked-integer-arithmetic, expression-evaluation-order, c-target-name-safety

- [x] for-statements（2026-10-28 利用者承認済み、ローカルfeature検証GO） --
  `for (初期化; 条件; 更新) { ... }`と各節の省略、header/bodyのscope分離を実装。
  for E2E 5ケース×16構成、評価順序61ケース×2モード×16構成を実測。
  標準14段の初回runは新snapshotの改行重複でRust段が失敗し、修正後のRust953件とsnapshot100件を
  再実行して、他13段の完全ログと合わせて確認した。単一runのexit 0とは区別する。
  [検証記録](../specs/for-statements/implementation-validation.md)と[委任](../specs/for-statements/workflow-delegation.md)を参照。
  利用者の承認は一覧と経緯の説明に基づく（逐語レビューではない）。for-each・区間はPhase 5に残す。
  Dependencies: expression-evaluation-order, binding-mutability-and-assignment, c-target-name-safety

- [x] range-foreach — 整数の半開区間を正負の刻み幅で反復し、固定長配列を開始時の値で反復できる。旧PR #84 でmainに統合した（`d9fa6b2`）。PR先端 `12fe762` のCIは3件成功。2026-12-03に正式承認した。[検証記録](../specs/range-foreach/verification/task-6.md)

- [x] string-literals（2026-10-29 利用者承認済み、ローカルfeature検証GO） --
  不変のUTF-8テキスト型`str`、文字列リテラル（6種のエスケープ）、`s.len`（`i64`）、範囲外で停止する
  `s[i]`（`u8`）、`==`/`!=`を実装。範囲は2026-10-29の利用者回答で仮決定した。
  連結・変更・ヒープ確保・出力・文字リテラルは含めない。
  [検証記録](../specs/string-literals/implementation-validation.md)と[委任](../specs/string-literals/workflow-delegation.md)を参照。
  利用者の承認は主な判断4点の説明に基づく（逐語レビューではない）。
  Dependencies: expression-evaluation-order, c-target-name-safety

Phase 2の言語機能はfor文と文字列型で実装済み。for文はPR #39で2026-10-29にmerge済み。string-literalsはPR #40で2026-11-03にmerge済み。

## Phase 3: C interoperability

- [x] extern-c-functions（2026-11-01 ローカルFEATURE_GO） -- 外部C関数の宣言とscalarの値渡し。実生成Cと外部実装を別translation unitとしてbuild/link/runする最初の単位。
  [brief](../specs/extern-c-functions/brief.md)と[工程進行の委任](../specs/extern-c-functions/workflow-delegation.md)を起票した。
  要件26基準・設計・4leaf taskの実装と検証を完了した。Task1.2/2.1の初回inline fallback後、新規Codex CLIによる独立統合レビューもAPPROVED。標準14段、外部Cの16構成112実行、評価順序16構成2,208観測、非終了原例16件と対照16件は成功。[検証記録](../specs/extern-c-functions/implementation-validation.md)と[公開HEADのCI](../specs/extern-c-functions/verification/publication-20261101.md)を参照。構文・型範囲・名前の制約を含む要件は2026-11-03に利用者が説明に基づき承認した。PR #41で2026-11-03にmerge済み。2026-12-03に正式承認した。
  Dependencies: core-type-checking-and-inference, c-target-name-safety, expression-evaluation-order

- [x] c-export-functions（2026-11-01 ローカルFEATURE_GO） -- `#[export]`で固定名とscalar ABIを検証し、別TUのC mainからCytlus関数を呼ぶ。
  [要件40基準](../specs/c-export-functions/requirements.md)・[設計](../specs/c-export-functions/design.md)・[task](../specs/c-export-functions/tasks.md)を委任の下で独立レビューし、構文・公開契約・名前割当て・統合・実行を完了した。全16構成80実行と非復帰の原本/有限対照32実行は成功。利用文書・標準14検査（最後の1段は上流修正後に再実行）・評価順序全16構成と独立統合レビューも完了。[実装・検証記録](../specs/c-export-functions/implementation-validation.md)を参照。最終reviewerはホスト制約により既存native contextを再利用した。要件は2026-11-03に利用者が説明に基づき承認した。PR #41で2026-11-03にmerge済み。2026-12-03に正式承認した。
  Dependencies: extern-c-functions, c-target-name-safety, expression-evaluation-order

- [x] repr-c-structs（2026-11-05 ローカルFEATURE_GO） -- 構造体への`#[repr(C)]`で固定名・宣言順のC互換structを生成し、`extern "C"`と`#[export]`で値渡しする。
  [brief](../specs/repr-c-structs/brief.md)・[要件](../specs/repr-c-structs/requirements.md)・[設計](../specs/repr-c-structs/design.md)・[task](../specs/repr-c-structs/tasks.md)を[工程進行の委任](../specs/repr-c-structs/workflow-delegation.md)の下で作成した。全task（1.1〜2.4）を完了し、16構成の往復・layout計測（52観測）と標準検証を確認した。独立統合レビューはGO。[実装検証](../specs/repr-c-structs/implementation-validation.md)を参照。2026-12-03に正式承認した。
  Dependencies: extern-c-functions, c-export-functions, c-target-name-safety

- [x] freestanding-profile（2026-11-05 ローカルFEATURE_GO） -- `cytlusc --freestanding`で`<stdint.h>`と`<stdbool.h>`だけをincludeするCを出力し、検査の失敗時に利用者定義の`cytlus_trap_handler`を呼ぶ。
  [brief](../specs/freestanding-profile/brief.md)・[要件](../specs/freestanding-profile/requirements.md)・[設計](../specs/freestanding-profile/design.md)・[task](../specs/freestanding-profile/tasks.md)を[工程進行の委任](../specs/freestanding-profile/workflow-delegation.md)の下で作成した。全task（1.1〜2.3）を完了し、全E2E入力のfreestanding出力の構文検査（960回）とhandlerの実行・非復帰の16構成、標準検証を確認した。独立統合レビューはGO。[実装検証](../specs/freestanding-profile/implementation-validation.md)を参照。[利用手順](../../docs/LANGUAGE_SPEC.md#freestanding向けの出力)を参照。2026-12-03に正式承認した。
  Dependencies: c-target-name-safety, repr-c-structs

- [x] module-imports（2026-11-07 ローカルFEATURE_GO） -- 1ファイル1モジュールとし、`import 名前;`による同一ディレクトリ探索、`pub fn` / `pub struct`による公開、修飾付き参照`名前.項目`、複数モジュールの1つの標準C translation unitへの統合（C名衝突回避）を実装する。
  [brief](../specs/module-imports/brief.md)・[要件](../specs/module-imports/requirements.md)・[設計](../specs/module-imports/design.md)・[task](../specs/module-imports/tasks.md)を[工程進行の委任](../specs/module-imports/workflow-delegation.md)の下で作成した。全task（1.1〜3.4）を完了し、9 case×16構成の実行一致と標準検証を確認した。統合レビュー（Codex）の初回NO-GO（rootの`main`の改名、rootの大小文字の扱いなど）を修正し、再レビューはGO。[実装検証](../specs/module-imports/implementation-validation.md)を参照。2026-12-03に正式承認した。
  Dependencies: freestanding-profile, repr-c-structs

- [x] module-reachability（2026-11-07 ローカルFEATURE_GO） -- rootの全宣言と`#[export]`関数を起点とし、到達可能な非rootの関数・使用される型・外部関数・helper・停止の入口だけを生成Cへ出力する。使われない非rootの外部関数はlink時のC実装を不要にする。
  [brief](../specs/module-reachability/brief.md)・[要件](../specs/module-reachability/requirements.md)・[設計](../specs/module-reachability/design.md)・[task](../specs/module-reachability/tasks.md)を[工程進行の委任](../specs/module-reachability/workflow-delegation.md)の下で作成・進行した。全task（1.1〜3.4）を完了し、11 case×16構成のflat版・基準版との実行一致と標準検証を確認した。統合レビュー（Codex）の初回NO-GOを修正し、再レビューはGO。[実装検証](../specs/module-reachability/implementation-validation.md)を参照。2026-12-03に正式承認した。
  Dependencies: module-imports

- [x] array-bounds-checks（2026-11-09 ローカルFEATURE_GO） -- 固定長配列の添字の境界検査。Phase 4のうち所有権の設計に依存しない部分を先に行った。整数定数式の範囲外の添字をコンパイル時に拒否し、実行時に範囲外になる添字は要素の読み書き前に共通の停止の入口で停止させる。
  [brief](../specs/array-bounds-checks/brief.md)・[要件](../specs/array-bounds-checks/requirements.md)・[設計](../specs/array-bounds-checks/design.md)・[task](../specs/array-bounds-checks/tasks.md)を[工程進行の委任](../specs/array-bounds-checks/workflow-delegation.md)の下で作成・進行した。全task（1.1〜3.3）を完了し、134 case×16構成の境界値・評価順序・freestandingの実行、E2E 120 caseの変更前binaryとの一致、標準検証を確認した。統合レビュー（Codex）はGO。[実装検証](../specs/array-bounds-checks/implementation-validation.md)を参照。2026-12-03に正式承認した。
  Dependencies: core-type-checking-and-inference, expression-evaluation-order, freestanding-profile, module-reachability

- [x] defer-statements（2026-11-09 ローカルFEATURE_GO） -- ブロック脱出時と`return`直前に逆順で実行されるクリーンアップ構文。所有権の審議メモ（`ownership-review.md`）の実装順序の1番目として、move型に依存しない部分を先行実装した。
  [brief](../specs/defer-statements/brief.md)・[要件](../specs/defer-statements/requirements.md)・[設計](../specs/defer-statements/design.md)・[task](../specs/defer-statements/tasks.md)を[工程進行の委任](../specs/defer-statements/workflow-delegation.md)の下で作成・進行した。全task（1.1〜2.3）を完了し、44 case×16構成の実行順序・停止の確認、E2E 120 caseの変更前binaryとの一致、標準検証を確認した。統合レビュー（Codex）の初回と2回目のNO-GO（検証と文書の不足）を修正し、3回目はGO。[実装検証](../specs/defer-statements/implementation-validation.md)を参照。2026-12-03に正式承認した。
  Dependencies: expression-evaluation-order, checked-integer-arithmetic, freestanding-profile, module-reachability

- [x] second-class-references（ローカルFEATURE_GO、2026-12-03に正式承認） -- 通常の関数の引数に限る`&T`・`&mut T`。参照の場所・権限・重なりを検査し、呼び出し元の値を読み書きする。
  [要件](../specs/second-class-references/requirements.md)・[設計](../specs/second-class-references/design.md)・[task](../specs/second-class-references/tasks.md)は[工程進行の委任](../specs/second-class-references/workflow-delegation.md)の下の仮決定。全taskと全46 ACの独立確認を完了し、2026-11-10の[最新検証](../specs/second-class-references/verification/claude-review-fixes-20261110.md)では66 case×16構成×両profileの2,112実行、既存E2E比較244行、標準14段が成功した。[利用手順](../../docs/LANGUAGE_SPEC.md#関数引数の参照)と[実装検証](../specs/second-class-references/implementation-validation.md)を参照。外部C関数の8整数型の参照引数はextern-scalar-referencesで実装済み。[利用例とC側の契約](../../docs/LANGUAGE_SPEC.md#整数を参照で渡す)を参照。NULLとexportの参照引数は対象外。外部Cへの整数参照は[全16要件の独立検証](../specs/extern-scalar-references/verification.md)でローカルFEATURE_GO。2026-12-03に正式承認した。
  Dependencies: expression-evaluation-order, binding-mutability-and-assignment, array-bounds-checks, defer-statements, module-reachability

- [x] move-types（2026-11-11 ローカルFEATURE_GO、2026-12-03に正式承認） -- `#[move]`とmove型fieldによる所有型、移動後使用の検査、参照との競合、分岐・loop・deferの消費を実装した。既存のcopy型の意味を維持し、自動解放は行わない。
  [工程進行の委任](../specs/move-types/workflow-delegation.md)に基づく仮決定。全10 taskと[44 AC](../specs/move-types/acceptance-coverage.md)の検証を完了し、標準14段（Rust1,375件）、move matrix896実行、開始版との生成244比較・E2E244比較/488実行、関連8系統343変換の照合、fmt/clippy/ccccが成功した。自己代入のC警告を補修し、利用例16実行・16拒否検査と負対照も成功。各担当の自作範囲を除外したnative相互レビューと独立証拠監査がAPPROVED。host上限によりcontextを再利用した制約、既存警告、再利用条件は[全体検証](../specs/move-types/implementation-validation.md)と[task 6記録](../specs/move-types/verification/task-6.md)を参照。[利用手順](../../docs/LANGUAGE_SPEC.md#move型)。2026-12-03に正式承認した。
  Dependencies: second-class-references, defer-statements, binding-mutability-and-assignment, expression-evaluation-order, module-imports, module-reachability

- [x] tagged-unions（2026-11-16 ローカルの技術的GO、2026-12-03に正式承認） -- 具体的なpayload型を持つタグ付きunion、値を返す式matchと文match、所有を移す取得と参照越しの観察を実装した。Option/Resultの前提を先に揃えるため、Phase 5のこの部分を前倒しした。genericsと組込Option/Resultは別の後続工程に残す。
  [10要件・58基準](../specs/tagged-unions/requirements.md)・[設計](../specs/tagged-unions/design.md)・[全task](../specs/tagged-unions/tasks.md)は[工程進行の委任](../specs/tagged-unions/workflow-delegation.md)の下で実装・独立レビューを完了した。[Task 8の検証記録](../specs/tagged-unions/verification/task-8.md)には、Windowsの標準14段、専用32構成1,408観測、関連4系統の回帰、元Windows証拠との40観測比較の成功を記録した。Linuxの独立レビュー・回帰と合わせて`feature_go=true`とした。[利用例](../../docs/TAGGED_UNIONS.md)と[58基準対応](../specs/tagged-unions/acceptance-tests.md)を参照。2026-12-03に正式承認した。
  Dependencies: core-type-checking-and-inference, binding-mutability-and-assignment, expression-evaluation-order, module-imports, module-reachability, second-class-references, defer-statements, move-types

- extern-repr-c-references（実装・ローカル検証済み、2026-12-06に正式承認） -- 外部C関数に`#[repr(C)]` structの`&S`・`&mut S`を渡す。[要件](../specs/extern-repr-c-references/requirements.md)・[別翻訳単位でのビルド手順とC側の借用契約](../../docs/LANGUAGE_SPEC.md#構造体を参照で渡す)を参照。

外部C境界の生ポインター、8整数型・`#[repr(C)]` struct以外の参照とビルドprofileの追加フラグは別の後続specに分ける。
既存のPhase 2検証と、C ABIの新しい契約の検証を区別する。

## GenericsとOption/Resultへの順序

- [x] [result-errdefer](../specs/result-errdefer/implementation-validation.md) — 同梱の標準 Result を返す関数で、失敗時だけ資源を閉じ、成功時には直接 `Ok(h)` で所有権を渡せる。2026-11-28に全20要件と標準14群の確認、独立統合レビューを完了し、ローカルで技術的GOとした。2026-12-03に正式承認した。[利用例](../../docs/LANGUAGE_SPEC.md#errdefer文)。依存は standard-option-result、move-types、defer-statements。

2026-11-17。朝までの継続作業として、型引数を持つ名前付き型を次の単位に仮選定した。既存の単相化方針を使い、利用者定義のMaybe/Outcome相当を先に成立させる。汎用関数・標準Option/Result・checked演算は別specに分け、各工程を独立にレビューする。

- [x] generic-functions — 型仮引数付き関数と明示的な直接呼び出しを実装した。2026-11-23に標準14段と専用32構成224観測を確認し、ローカルの技術的GOを記録した。[利用例](../../docs/GENERIC_FUNCTIONS.md)・[統合検証](../specs/generic-functions/verification/task-9.md)・[42基準対応](../specs/generic-functions/acceptance-tests.md)。PR #79〜#82で審査し、PR #79・#83でmainへ統合した。2026-12-06に正式承認した。

- [x] generic-named-types -- struct/enumの型仮引数と明示的な型引数、具体化ごとの型同一性・copy/move分類、module・構築・match・参照・defer・C出力。[8要件・42基準](../specs/generic-named-types/requirements.md)、[設計](../specs/generic-named-types/design.md)、[9大項目・16実行単位](../specs/generic-named-types/tasks.md)を審査した。要件の初回はfresh nativeレビュー、設計と計画はhost上限により保持contextの別担当確認とinline gateを併用した。[委任](../specs/generic-named-types/workflow-delegation.md)による仮の進行許可で、[Task 1の開始版保存と自己比較](../specs/generic-named-types/verification/task-1.md)と[Task 2.1の型引数parser](../specs/generic-named-types/verification/task-2.1.md)を完了。標準14段と既存636観測は一致。[Task 2.2の構築syntax](../specs/generic-named-types/verification/task-2.2.md)も完了し、全Rust 1,479成功/1 ignoredと旧636観測一致。[Task 3.1の宣言束縛](../specs/generic-named-types/verification/task-3.1.md)を完了し、全Rust 1,485成功/1 ignoredと旧636観測一致。[Task 3.2の展開停止条件](../specs/generic-named-types/verification/task-3.2.md)も完了し、全Rust 1,489成功/1 ignoredと旧636観測一致。[Task 4.1の全使用収集と具体schema](../specs/generic-named-types/verification/task-4.1.md)を完了し、全Rust 1,498成功/1 ignoredと旧636観測一致。[Task 4.2の制約検査と凍結](../specs/generic-named-types/verification/task-4.2.md)も完了し、全Rust 1,507成功/1 ignoredと旧636観測一致。[Task 4.3のglobal/公開型/ABI接続](../specs/generic-named-types/verification/task-4.3.md)も完了し、全Rust 1,518成功/1 ignoredと旧636観測一致。[Task 5.1の構築・match・型表示](../specs/generic-named-types/verification/task-5.1.md)も完了し、全Rust 1,525成功/1 ignoredと旧636観測一致。[Task 5.2の所有flow・参照・defer](../specs/generic-named-types/verification/task-5.2.md)も完了し、全Rust 1,528成功/1 ignoredと旧636観測一致。[Task 6.1のC名・型保持](../specs/generic-named-types/verification/task-6.1.md)も完了し、全Rust 1,531成功/1 ignoredと旧636観測一致。[Task 6.2の公開compileと実生成C](../specs/generic-named-types/verification/task-6.2.md)も完了し、全Rust 1,534成功/0 ignored、旧636観測一致、一構成の実Cで固定値/traceを確認した。[Task 7.1の固定oracleとrunner](../specs/generic-named-types/verification/task-7.1.md)と[Task 7.2の全32構成](../specs/generic-named-types/verification/task-7.2.md)も完了し、832観測が固定値と一致した。[利用文書と実行例](../../docs/GENERIC_TYPES.md)をTask 8で同期した。2026-11-19に[Task 9の最終統合審査](../specs/generic-named-types/verification/task-9.md)を完了し、全42基準について技術的GOを記録した。2026-12-03に正式承認した。
  Dependencies: core-type-checking-and-inference, module-imports, module-reachability, array-value-semantics, second-class-references, move-types, defer-statements, tagged-unions

- [x] standard-option-result -- 同梱の標準enumを`import std;`で利用できる。ローカルに完全一致する`std.cyt`が無い場合の解決規則は、`module-imports`の要件1.1と1.5に対する追加規則。2026-11-21に標準14段と専用32構成を確認し、ローカルの技術的GOを記録した。2026-12-03に正式承認した。[統合検証](../specs/standard-option-result/verification/task-3.3.md)・[利用方法](../../docs/LANGUAGE_SPEC.md#標準optionとresult)
  Dependencies: module-imports, module-reachability, tagged-unions, generic-named-types

- [x] checked-addition -- 同梱 `std` を直接importしたファイルで、整数の和を `Some(sum)` または `None()` として扱う。`explicit-wrapping-operations` の要件1.12は `checked_add` に限り置き換える。2026-11-21に標準14段と専用32構成の480観測を確認し、ローカルの技術的GOを記録した。2026-12-03に正式承認した。[統合検証](../specs/checked-addition/verification/task-3.3.md)・[利用方法](../../docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う加算)
  Dependencies: standard-option-result, checked-integer-arithmetic, explicit-wrapping-operations, expression-evaluation-order

- [x] checked-subtraction-negation -- 同梱 `std` を直接importしたファイルで、減算と符号付き整数の符号反転を `Some(value)` または `None()` として扱う。従来の未定義扱いは `checked_sub`、`checked_neg` の2名に限り置き換える。2026-11-21に標準14段と専用32構成768観測を確認し、ローカルの技術的GOを記録した。2026-12-03に正式承認した。[統合検証](../specs/checked-subtraction-negation/verification/task-3.3.md)・[利用方法](../../docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う減算と符号反転)
  Dependencies: checked-addition, standard-option-result, explicit-wrapping-operations

- [x] checked-multiplication -- 同梱 `std` を直接importしたファイルで、整数の積を `Some(product)` または `None()` として扱う。従来の未定義扱いは `checked_mul` に限り置き換える。2026-11-21に標準14段、専用32構成512観測、64ビット追加1,325件を確認し、ローカルの技術的GOを記録した。2026-12-03に正式承認した。[統合検証](../specs/checked-multiplication/verification/task-3.3.md)・[利用方法](../../docs/LANGUAGE_SPEC.md#オーバーフローを値で扱う乗算)
  Dependencies: checked-subtraction-negation, standard-option-result, explicit-wrapping-operations

- [x] checked-division -- 同梱 `std` を直接importしたファイルで、0方向へ丸めた商を `Some(quotient)` として扱う。除数0または符号付き最小値÷−1は `None()`。2026-11-21に標準14段、専用32構成544観測、64ビット追加1,424件を確認し、ローカルの技術的GOを記録した。2026-12-03に正式承認した。[統合検証](../specs/checked-division/verification/task-3.3.md)・[利用方法](../../docs/LANGUAGE_SPEC.md#検査付き除算)
  Dependencies: checked-multiplication, standard-option-result, explicit-wrapping-operations

- [x] checked-remainder -- 同梱 `std` を直接importしたファイルで、整数の剰余を `Some(value)` として扱う。除数0または符号付き最小値÷−1は `None()`。2026-11-21に標準14段、専用32構成544観測、64ビット追加1,424件を確認し、ローカルの技術的GOを記録した。2026-12-03に正式承認した。[統合検証](../specs/checked-remainder/verification/task-3.3.md)・[利用方法](../../docs/LANGUAGE_SPEC.md#検査付き剰余)
  Dependencies: checked-division, standard-option-result, explicit-wrapping-operations

- [x] target-array-length-limits -- 配列・struct・enumのうち、パディングを除いた下限サイズが2^63−1バイトを確実に超えるものを診断する。ジェネリックは具体化ごとに検査する。2026-11-22に要件・設計をshunniitaが承認し、全Rust 1,586件、標準14段、既存生成C 122件の一致を確認してPR #77でmainへ統合した。[要件](../specs/target-array-length-limits/requirements.md)・[設計](../specs/target-array-length-limits/design.md)・[検証](../specs/target-array-length-limits/verification/task-2.2.md)
  Dependencies: c-target-fidelity, generic-named-types

- [x] [std-core-functions](../specs/std-core-functions/validation.md) -- 同梱 `std` に `min`・`max`・`clamp`・`swap`、`Option`・`Result` の判定と変換の11関数を追加した。呼び出しは `std.min::<i32>(a, b)` のように型引数を明示する。同梱関数を参照しない `import std;` だけのプログラムは、開始版と同じ生成C・診断を保つ。2026-12-02に標準検証、互換比較750件、`import std;` を足した既存入力のスイープ3,744比較、32構成の実行行列を確認した。範囲はClaudeの推奨案で、2026-12-02に正式承認した。[利用ガイド](../../docs/STD.md)
- [x] [std-prelude](../specs/std-prelude/requirements.md) -- 同梱 `std` を `import std;` なしで全ファイルから使えるようにした。`import std;` は互換用の無操作。ローカルの `std.cyt` と、宣言位置の名前 `std` は予約エラー。2026-12-03に標準検証（compact 16段）、開始版 `37c76e20` との差分比較（4.1が748件・4.2が176件）、std-core・checked-shiftsの32構成行列、文書検査4種を確認した。2026-12-06に正式承認した。
- [x] [float-pattern-approx](../specs/float-pattern-approx/requirements.md) -- `match`・`let` の浮動小数点リテラルパターンを拒否し、同梱 `std` に許容誤差を渡す `approx_eq::<T>` と組込み境界 `Float` を追加した。2026-12-03の利用者決定（[brief](../specs/float-pattern-approx/brief.md)）に基づく。同日、開始版との差分比較（1,410組）、標準検証16段（`0d0478c7`）、std-coreの32構成行列を確認し、Codexの独立レビューの指摘8件に対処した。2026-12-06に正式承認した。[利用例](../../docs/STD.md#浮動小数点の近似比較)
- [x] [std-abs](../specs/std-abs/requirements.md) -- 同梱 `std` に絶対値 `abs::<T>` を追加し、相対誤差での `approx_eq` の使い方を文書に載せた。2026-12-03に統合ブランチ `0d0478c7` で標準検証16段とstd-coreの32構成行列を確認し、Codexの独立レビューの指摘4件に対処した。範囲は Claude の推奨案で、2026-12-06に正式承認した。[利用例](../../docs/STD.md#絶対値)
  Dependencies: standard-option-result, generic-functions, builtin-bounds, iterator-for

## Phase 5: タプルと閉区間

次の5仕様は2026-11-25にmainへ統合した。閉区間は旧PR #85（`3c95c1a`）、タプル4仕様とCLI・検証スクリプトの修正は旧PR #86（`ec19b01`）。PR先端 `04d3eb6` のCIは6件成功し、Linuxの `cargo test --all-targets` も1,759件合格した。2026-12-03に正式承認した。

| 仕様 | 利用できる操作 | 検証記録 |
|---|---|---|
| タプル値 | 2要素以上の型と値を作り、束縛した変数の要素を `p.0` で読む | [tuple-values](../specs/tuple-values/verification/task-4.md) |
| タプルの連続位置読み出し | 束縛したタプルの内側の要素を `p.0.1` で読む | [tuple-position-chain](../specs/tuple-position-chain/verification/task-1.md) |
| 分割宣言 | `let (a, b) = expr;` で新しい不変変数を宣言する | [tuple-let-bindings](../specs/tuple-let-bindings/verification/task-4.md) |
| 分割代入 | 右辺を一度評価し、異なる既存の可変ローカルに書き戻す | [tuple-assignment](../specs/tuple-assignment/verification/task-3.md) |
| 整数の閉区間 | `for i in lo..=hi` で刻みが終了値に届けばその値も処理する | [inclusive-range-foreach](../specs/inclusive-range-foreach/verification/task-2.md) |

2026-11-24に、分割代入のブランチ `eff57d2` と閉区間のブランチ `19fa913` をローカルで合わせた。`9ec1f2b` では[タプル配列から閉区間を作る回帰テスト](../../tests/tuple_assignment.rs)を含む標準14群がすべて成功した（Rust 1,744件、失敗・スキップ0）。各ブランチとのCLI出力比較590件でも差分はなかった。[統合検証の再現手順と結果](../../docs/tuple-range-integration-20261124.md)

### letと仮引数のパターン束縛

2026-11-28、`b4c02c5` で23基準のローカル検証を完了した。入れ子のタプルや構造体を受け取って分解でき、取りこぼす値があるパターンには反例を表示する。2026-12-03に正式承認した。[検証記録](../specs/let-patterns/implementation-validation.md)

### ループの中断と継続

2026-11-28、`break;` と `continue;` を検証用ブランチの `57a721a` でローカルGOとした。脱出するブロックの後始末、所有値の移動、範囲終端を含む26基準を確認し、開始版との400組の互換性試験が成功した。2026-12-03に正式承認した。[統合検証](../specs/loop-control/implementation-validation.md)

### matchのpattern

一般のpatternは実装・ローカル検証済み。enum・タプル・固定幅整数・boolを対象に、入れ子のpattern、literal、`|`による候補を使える。2026-12-03に正式承認した。[要件](../specs/match-patterns/requirements.md)・[利用例](../../docs/TAGGED_UNIONS.md#matchのpattern)

後続のガード、整数の範囲パターン、文字列リテラルパターン、浮動小数点リテラルパターンも実装し、Windows x64のローカル技術検証を完了した。浮動小数点リテラルパターンは2026-12-03に `float-pattern-approx` で廃止した。ガードは2026-12-03、整数範囲と文字列リテラルは2026-12-06に正式承認した。[ガードの検証](../specs/match-guards/validation.md)・[整数範囲の検証](../specs/integer-range-patterns/validation.md)・[文字列リテラルの検証](../specs/string-literal-patterns/validation.md)・[浮動小数点リテラルの検証](../specs/float-literal-patterns/validation.md)

構造体と固定長配列のパターンも実装し、Windows x64のローカル技術検証を完了した。2026-12-03に正式承認した。[構造体パターンの検証](../specs/struct-patterns/validation.md)・[固定長配列パターンの検証](../specs/array-patterns/validation.md)

構造体パターンでは、末尾の `..` で残りのフィールドを省略できる。Windows x64のローカル技術検証を完了し、2026-12-03に正式承認した。[構造体の省略パターンの検証](../specs/struct-rest-patterns/validation.md)

タプルパターンの `..` は先頭・中間・末尾の位置を省略できる。Windows x64のローカル技術検証を完了し、2026-12-03に正式承認した。[タプルの省略パターンの検証](../specs/tuple-rest-patterns/validation.md)

固定長配列パターンの `..` も先頭・中間・末尾の位置を省略できる。Windows x64のローカル技術検証を完了し、最大合法長はCLI出力まで確認した。2026-12-03に正式承認した。[配列の省略パターンの検証](../specs/array-rest-patterns/validation.md)

enumの位置指定variantパターンでは、`..` でペイロードの先頭・中間・末尾を省略できる。Windows x64のローカル技術検証を完了した。2026-12-03に正式承認した。[enumペイロードの省略パターンの検証](../specs/variant-rest-patterns/validation.md)

### 複合代入

2026-11-28、`e9ba351` の複合代入について36基準のローカル検証を完了した。添字は各1回評価し、右辺または演算で停止した時点での代入先の値と後始末の記録を確認した。2026-12-03に正式承認した。[検証記録](../specs/compound-assignment/implementation-validation.md)

## Near-term Backend / Numeric Order

backendと数値意味論の作業は、次の順に進める。可変性と配列引数は別の責務なので、
この列とは独立して進められる。1〜5は実装済み。5は`SHIFT-SCOPE`の承認により4の直後に行い、
6はその後、配列値・配列引数の既存計画と統合し、2026-10-03にfeature検証GOとなった。

1. `codegen-modularization`で、挙動を変えずに変更単位を小さくする
2. bareな整数演算は常時trap、wrapは明示的な`wrapping_*`とする。2026-09-10承認済み
3. `c-target-fidelity`で、浮動小数、prelude、括弧のtarget忠実性を閉じる
4. `integer-shift-semantics`で`<<`と`>>`を新規導入し、Cの未定義動作と処理系定義動作へ依存しない意味を定める
5. `bitwise-logic-operators`で`&`、`|`、`^`、`~`を導入する
6. `expression-evaluation-order`で、残る式の評価順序を`EO-POLICY`へ揃える

## Approval Record

公開契約に影響する判断のうち、gap analysisから自動的には導けないもの。承認者 `shunniita`、
2026-08-22。追加承認は日付を併記する。

- 競技プログラミングをライブラリtierとして対象へ加える。`core` は組み込み最優先のまま据え置き、
  用途特化構文は言語coreへ入れない。区間・tuple・分割代入は競技以外でも自然に読めるため採用する
- ジェネリクスを単相化で実装する。function pointerによる動的dispatchは採らない
- `int` / `uint` を導入せず、既定の整数幅を変えるフラグも設けない
- 2026-09-10: `SG-OVERFLOW`はBを承認。bareな整数演算は常にtrapし、wrapは明示的な
  `wrapping_*`演算に限る
- 2026-09-10: `c-target-fidelity`の`BR-SPLIT`を承認。target依存の配列長上限だけを
  後続specへ分離する
- 2026-09-10: `c-target-fidelity`の`FLOAT-MODEL`を承認。`f32`と`f64`はIEEE binary32と
  binary64を保証する。FPUは要求せず、当面はCの`float`と`double`で契約を満たせるtargetを
  対象とする。満たせないtarget向けの専用runtimeは将来追加できる
- 2026-09-10: `c-target-fidelity`の`FLOAT-EDGE`を承認。既定は最近接・偶数丸めとし、
  動的な丸めモード変更は当面対象外。負のzeroとsubnormalを保持し、対応するコンパイル設定と
  実行環境をtarget適合条件に含める。各演算後の中間丸め、contraction・余分な精度の抑制、
  演算結果のzero符号はこの承認に含めない
- 2026-09-10: `c-target-fidelity`の`FLOAT-DIV`を承認。左右を左から右へ各1回評価し、
  分母が正または負のzeroなら除算前に停止する。overflowの旧条件は「値域を超えた」。
- 2026-09-12: `c-target-fidelity`の`FLOAT-EVALUATION-FIDELITY`を承認。各演算後の丸め、
  contraction・余分な精度の抑制、演算結果のzero符号、単項マイナス、無限大の通常算術と比較を保証する
- 2026-09-12: `c-target-fidelity`の`FLOAT-OVERFLOW-REVISION`を承認。正しく丸めた結果が有限でない場合に限り無限大とする
- 2026-09-12: `c-target-fidelity`の`FLOAT-QUALIFICATION`を承認。CytlusのC出力成功とtarget適合認定を分離し、対応構成と再現手順をrepository内へ公開する
- 2026-09-12: 上記3ゲートを含む`c-target-fidelity` requirements全体を承認。
  詳細は[`boundary-review.md`](../specs/c-target-fidelity/boundary-review.md)を参照する。
- 2026-09-12: `c-target-fidelity`のdesign（`7a8a8ef`）を承認し、task生成と実装開始を許可。
  [`implementation-approval.md`](../specs/c-target-fidelity/implementation-approval.md)に記録した
- 2026-09-15: `EO-POLICY`はAを承認。式全体を書かれた順に左から右へ各1回評価する。
  `EO-ASSIGN-ORDER`は、添字を含む左辺の場所を右辺より先に評価する案を承認。
  比較は[`evaluation-order-review.md`](evaluation-order-review.md)を参照する
- 2026-09-19: `bitwise-logic-operators`の`BITWISE-PRECEDENCE`を承認。`&`、`^`、`|`を
  比較・等値比較より強くし、shiftより弱くする。相対順は `&` > `^` > `|`。Rustと一致し、
  Cとは異なる。`x & 1 == 0` は `(x & 1) == 0` と読む。生成Cの括弧は選択理由にならない
  （どちらの案でもgccとclangの括弧警告を避けるため同じ括弧が要ることを実測で確認した）。
  承認は結合の強さ1点のみで、同specのrequirements全体はこの時点では未承認であった。
  詳細は[`requirements-review.md`](../specs/bitwise-logic-operators/requirements-review.md)を参照する
- 2026-09-20: `bitwise-logic-operators`のrequirements全体（R1〜R6、受入基準59件）を承認。
  bool へのビット演算の拒否、`~`が停止しないこと、定数畳み込みを広げないこと、
  生成Cの括弧の検証場所をdesignへ委ねること、および生成CをC処理系の符号表現に
  依存させないことを含む。最後の項目は対象C処理系への制限ではなく、
  `integer-shift-semantics`が達成済みの水準を4演算子へ広げるものである。
  design・tasks・実装の承認状態は変更していない
- 2026-09-23: `bitwise-logic-operators`のdesignを承認。helperは全演算をu64の符号なし値で行い、
  `~`をCの`~`ではなく全ビット1とのXorで表すことで、C処理系の符号表現に依存しない。
  その保証は値テストでは観測できないため、helper本文の完全一致と構造検査で固定する。
  検証は既存のarith harnessとE2E runnerを再利用し、専用laneは作らない。
  E2Eの全fixtureへ`-Werror=parentheses`を追加する。tasksの生成・承認と実装開始は含まない。
  詳細は[`design-review.md`](../specs/bitwise-logic-operators/design-review.md)を参照する

### 承認ハッシュを照合できる版

2026-12-04に `python tests/check_spec_records.py --strict` が報告した4件をGit履歴と照合した。下表の版から文書を取得し、記載の方法でSHA-256を計算すると、各 `spec.json` の記録値に一致する。現行文書との差分は厳格モードの報告に残る。

| 文書 | 記録値を再現できるコミット | 計算方法とその後の変更 |
|---|---|---|
| [ビット論理演算のタスク](../specs/bitwise-logic-operators/tasks.md) | `47a2e13c1d9743bee9a2fc12d26acbe46345a88a` | LFに揃え、完了印を未完了に戻す。承認記録の `repository_commit` である `1636b54a` には `tasks.md` が含まれていない。以後の差分は完了印と実装メモ。 |
| [明示的な折り返し演算のタスク](../specs/explicit-wrapping-operations/tasks.md) | `25308a179bc9434d3be3e56c1371b7e26b99bf43` | LFに揃える。以後の差分は完了印と実装メモ。 |
| [式の評価順序のタスク](../specs/expression-evaluation-order/tasks.md) | `14e99369f724bb4ccbfe0c7635707827e948e8aa` | LFに揃える。以後にWindowsの標準検証による保留解消、技術判定の更新、完了印を記録した。 |
| [C形式のfor文の要件](../specs/for-statements/requirements.md) | `984423e95094841aa243f7724c9ba2bffe94c8f7` | LFに揃える。以後の差分は承認状態を記した1行。 |

`main` の `374efc0d` を `git archive` で展開した環境では、上の4件に加えて [外部C関数のタスク](../specs/extern-c-functions/tasks.md) が報告された。作業ツリーとGitの文書は改行をLFに揃えると一致する。記録値は、`374efc0d` の文書を3、26、35行目だけLF、ほかの38行をCRLFにしたバイト列から再現できる。作業ツリーの混在改行版も同じ値を持つ。

## Phase 5 呼び出し中に使う無名関数

2026-11-28、`69583dd` で独立検証を通過した。通常のCytlus関数へ無名関数を渡し、呼び出し中に何度でも使える。作成時にコピーできる外側の値を捕捉し、生成Cは無名関数の作成・転送・呼び出しにヒープを使わない。全14タスクと21要件のローカル検証を完了し、2026-12-03に正式承認した。[利用例](../../docs/LANGUAGE_SPEC.md#呼び出し中に使う無名関数)・[検証結果](../specs/nonescaping-closures/validation.md)

## 標準Resultの後置 `?`

失敗しうる呼び出しを `read()?` と書くと、成功時は値を取り出し、失敗時は登録済みの後始末を実行して同じ型のエラーを返す。2026-11-28に実装版 `411dca4` の16要件・13タスクがローカルの独立検証を通った。2026-12-03に正式承認した。[利用例](../../docs/LANGUAGE_SPEC.md#後置によるresultの早期返却)・[検証結果](../specs/postfix-propagation/validation.md)

## 標準Optionの後置 `?`

同梱の `std.Option<T>` に `?` を付けると、`Some(x)` なら `x` を取り出し、`None()` なら現在の関数から `None()` を返す。ResultとOptionを含む初版は `a7b773a` でローカルの独立検証を完了した。2026-12-03に正式承認した。[実行例](../../docs/LANGUAGE_SPEC.md#後置によるoptionの早期返却)・[検証結果](../specs/postfix-option-propagation/verification.md)

## 値を返す `if`

各枝に1つの式を書いて値を選べる。複数の計算は `let 名前 = 初期値 in 式` でつなぎ、選ばれた枝だけを評価する。`796157e` を対象に独立レビューを完了し、ローカルでFEATURE_GO。2026-12-03に正式承認した。[利用例](../../docs/LANGUAGE_SPEC.md#値を返す-if)・[検証結果](../specs/value-if-expressions/validation.md)

## コンパイル時関数評価

固定長配列の長さと名前付き定数を同じ `const fn` で計算できる。通常の式から呼ぶときは実行時の値を渡せる。`0084c32` を対象にWindows x64で全17要件を独立検証し、`115ff1b` に結果を記録した。2026-12-03に正式承認した。[実行例](../../docs/LANGUAGE_SPEC.md#名前付き定数とコンパイル時関数)・[検証記録](../specs/compile-time-functions/verification.md#42-初版の統合検証)

その拡張（`const-bitwise-shifts`）として、`const` 初期化式、`const fn` 本体、および `[T; 式]` 配列長での単項ビット反転 `~` と二項ビット・シフト演算（`&`、`|`、`^`、`<<`、`>>`）を全 8 整数型で実装した。実装版 `877ed624`（仕様 `ee515dca`、本体実装 `d2043f35`、仕様書・32構成Cパリティ/互換比較・CI `d070b970`、テスト修正 `877ed624`）を対象に、32 構成 C パリティ/トラップ/ガイド検証（32/32 PASS・負の対照 5/5 検出）、開始版 `1d2ed3b0` との互換比較（370 件 × 2 プロファイル = 740 比較で差分 0・負の対照 2/2 検出）、`tests/run_compact.ps1` の 13/16 レーン通過およびホスト `abort()` 遅延起因の残り 3 レーン単独補完検証（`hosted-entry` 58/58、`float` 18/18、`float-release` 55/55）、ならびに独立 2 観点統合監査の `GO` を完了した。2026-12-06に正式承認した。[仕様解説](../../docs/LANGUAGE_SPEC.md#名前付き定数とコンパイル時関数)・[検証記録](../specs/const-bitwise-shifts/validation.md)

## 固定長配列の可変スライス引数

長さの異なる固定長配列を一つの関数で更新できる。呼び出し時に `&mut a` を渡すと元の要素を更新し、先にコピーを作って貸せば元の値を保持できる。`d94e692` の全16要件を2026-11-29に独立検証し、ローカルの技術検証を完了した。2026-12-03に正式承認した。[利用例](../../docs/LANGUAGE_SPEC.md#可変スライス引数)・[検証記録](../specs/mutable-array-slices/validation.md)

受信フレームのペイロードだけを既存の更新関数に渡すには `&mut frame[start..end]` を使う。`38a5fce` で実装し、`8408274` のWindows版CLI、境界行列32構成、標準検証16段を確認した。全8要件のローカル技術検証が完了し、2026-12-03に正式承認した。[利用例](../../docs/LANGUAGE_SPEC.md#可変スライス引数)・[検証記録](../specs/mutable-subslice-arguments/verification.md)

## 飽和加減算

`saturating_add`と`saturating_sub`は、8整数型の上下限で値を止める。名前付き定数・`const fn`・配列長と通常の実行時呼び出しで共用できる。照明とセンサーの[掲載例](../../docs/LANGUAGE_SPEC.md#上下限で止める飽和加減算)を[専用行列](../../tests/saturating/README.md)で実行する。全6タスクの実装とローカル検証が完了した。2026-12-03に正式承認した。[統合検証](../specs/saturating-add-sub/validation.md)

## 標準ライブラリと外部パッケージ

2026-11-29、標準ライブラリはCLIに同梱する方針を確認した。最初の [バイト列検索](../specs/bundled-byte-search/requirements.md) は `9d8722d` で実装し、[全8要件と標準検証16段](../specs/bundled-byte-search/validation.md)を確認した。2026-12-03に正式承認した。利用者はソースに `import bytes;` と書いて使う。

同梱モジュールの次の機能として、可変バイトスライスの全要素を指定値で埋める `bytes.fill` を実装した（`8877725`、`2ef42e0`、`4e23c774`）。配列全体・可変部分範囲・空範囲・0〜255 全値・ローカル上書き・開始版 `1d2ed3b` との生成Cバイト一致・32 構成マトリクス・標準検証全 16 段（一括 12/16 段＋単独完走 4 段: `clang-e2e` 127/127、`hosted-entry` `-NonreturnTimeout 5.0` 58/58、`float` 18/18、`float-release` 55/55）を確認し、独立統合検証判定は `GO`（`kiro-verify-completion`: `VERIFIED`）。2026-12-02に正式承認した。[利用例](../../docs/LANGUAGE_SPEC.md#バイト列の初期化)・[検証記録](../specs/bundled-byte-fill/validation.md)

外部ライブラリの配布に向け、パッケージマネージャーを検討する。最初の検討例は、共通のライブラリを二つのプロジェクトから別々の版で使い、別の環境でもそれぞれ同じ版をビルドできること。依存元と版の指定、直接・間接の依存を固定する方法、同名モジュールの区別、取得済み依存でのオフラインビルドを検討事項とする。コマンド名、配布元、公開レジストリの要否は未決定。現行の [モジュール探索](../../docs/LANGUAGE_SPEC.md#モジュールの読み込みと配置) はrootと同じディレクトリを対象にする。

二つのテスト用プロジェクトでこの制約を確認した。同じ名前の `meter.cyt` をそれぞれの `deps/` に置くと両方とも見つからず、各rootの隣にコピーするとそれぞれの版が返す値1・2で動作した。同じパッケージの別の版をプロジェクトごとに使う場合、現在は利用者がソースの選択とコピーを担っている。

一つのプロジェクトでは、二つの依存元がともに `import meter;` と書くと同じ版を参照する。実行例で両者の戻り値を十の位と一の位に記録すると、版1では11、版2では22になった。間接依存が異なる版を要求するとき、競合を診断するか、両方を共存させるかはパッケージ管理の設計で決める。

**依存を固定して別の場所でビルドする実験（2026-11-29）**　同一Windows上の別ディレクトリに、アプリ、固定した依存の一覧、取得済みソースを移した。アプリが直接使う `reader/1` は、内部で `meter` を使う。実験用スクリプトで直接・間接の各ソースの識別子とSHA-256を照合し、確認したソースをrootの隣に配置してからCLIを呼んだ。ネットワーク取得は行っていない。

| 間接依存 | 移設前後の生成CのSHA-256（先頭12桁） | 移設前後の実行値 |
|---|---|---|
| meter/1 | `9d9815112385` | 1、1 |
| meter/2 | `e8aa90ef6c61` | 2、2 |

移設先でmeter/2の中身をmeter/1に入れ替えた場合と、meter/2を欠落させた場合は、どちらも実験用スクリプトがコンパイル前に検出した。初版の受け入れ条件案は「直接・間接の依存を固定し、取得済みの同じ内容から再ビルドできること」「指定した内容がそろわなければ不足・不一致の依存名を示すこと」とする。[初版案と競合時の受け入れ例](../specs/offline-package-resolution/brief.md)を起票した。固定した一覧は実験用に用意した。依存の自動解決、別OSでの再現性、異なる版の同時利用は引き続き検討する。

固定長配列やスライスの一部を `&buffer[start..end]` として既存の読み取り専用スライス引数へ渡せる。受信範囲だけを `bytes.find` で検索する[利用例](../../docs/LANGUAGE_SPEC.md#読み取り専用スライスに範囲を渡す)と[実装版db09ad3の検証記録](../specs/readonly-subslice-arguments/verification.md)を掲載した。2026-12-03に正式承認した。

## Deferred Decisions

2026-11-28、Phase 4 の読み取り専用スライス引数は `5a7842e` でローカルの `FEATURE_GO` を確認した。長さの異なる固定長配列を同じ通常関数に渡し、呼び出し中に長さと要素を読める。2026-12-03に正式承認した。[初版の範囲](../specs/readonly-array-slices/brief.md)と[19項目の検証記録](../specs/readonly-array-slices/validation.md)を参照する。

本ロードマップでは決めない論点と、決定を要する時期。時期より前に着手すると、根拠となる
実装や調査が揃っていない状態で仕様を固めることになる。
[target-array-length-limits](../specs/target-array-length-limits/requirements.md)は2026-11-22にshunniitaが要件方針を承認。[設計](../specs/target-array-length-limits/design.md)は2026-11-22にshunniitaが承認。同日の進行委任に基づき[実装タスク](../specs/target-array-length-limits/tasks.md)を実装し、PR #77でmainへ統合した。

| 項目 | 決定時期 |
|---|---|
| `i128` / `u128` の実装範囲 | Phase 6。コンパイラ拡張に依存しないソフトウェア実装（特に乗除算・剰余）のコストを見積もってから |
| `long double` 相当の型と精度保証 | Phase 6。組み込みターゲットの `long double` 実態調査が先 |
| 所有する文字列型（連結・変更・ヒープ確保） | 決定済み（2026-12-19）: [v0.3](#v03-文字と所有する文字列)で、allocatorを明示で渡す方式で扱う。不変テキスト`str`と任意byte列`[u8; N]`の分離は2026-10-29に`string-literals`で仮決定済み |
| 将来の所有配列から借りるsliceの寿命と、参照元が再確保された場合の扱い | 決定済み（2026-12-26）: [v0.4](#v04-可変長の所有配列)で、呼び出し中だけ借りる既存のスライス規則を適用し、借用中の再確保・移動・解放を禁止する。所有・参照・deferの過去の検討は[ownership-review.md](ownership-review.md)。固定長配列全体を呼び出しの間だけ借りる共有・可変スライス引数は実装済みで、2026-12-03に正式承認した |
| bounds check のrelease時無効化 | 決定済み（2026-12-05）: 無効化しない。最適化はCコンパイラに任せ、Cytlusは安全性を優先する |
| 用途特化ライブラリtierの収録範囲 | Phase 6 |
| const generics と、関数をコンパイル時パラメータへ渡す構文 | Phase 6。単相化前提のみ確定済み |
| ビルドprofileを選ぶコンパイラフラグ | 決定済み（2026-12-05）: 作らない。境界検査を無効化しないと決め、bareな整数演算・ゼロ除算・shift量の検査もprofileに依存しないため、切り替えられる意味論がない |
| hosted / freestanding profile と、恒常的なC99検証lane | freestanding出力は[freestanding-profile](../specs/freestanding-profile/brief.md)で実装・ローカル検証済み（2026-12-03に正式承認）。mainのCIは全corpus E2EをC99/C11/C17/C23×gcc/clang×O0/O2の16構成で検証する。hosted出力は `<stdio.h>` を常に出力する |
| 未使用ライブラリを生成Cへ含めないための到達可能性規則 | Phase 3の[module-reachability](../specs/module-reachability/brief.md)（ローカルFEATURE_GO、2026-12-03に正式承認）。root、export、非rootの到達可能関数・型・外部関数・helperの保持を規定。関数pointer、分割コンパイルは対象外 |
| 配列長のtarget依存上限（`size_t` とobject sizeの表現可能性） | [`target-array-length-limits`](../specs/target-array-length-limits/requirements.md)は、パディングを除いた下限が2^63−1バイトを確実に超えるobjectだけをCytlusで拒否する。それ以下の上限（パディング、処理系の上限、32ビット環境）はCコンパイラに委ねる。32ビット環境への対応、配列の値渡しのメモリ使用量、文字列リテラルの長さ上限は未決定 |
| 標準ライブラリの関数を Cytlus から呼べるようにすること | 標準ライブラリを導入する仕様。名前の衝突自体は `c-target-name-safety` が生成C側の改名で解消するため、残るのは「C で既定で使える関数を Cytlus からも呼べるようにする」という機能側の論点だけである。v0.1 では可変長引数を扱わず、`printf` などはC側で包む（[v0.1 リリース計画](#v01-リリース計画)） |
| Linuxでの浮動小数検証（`float`・`float-release`の2段） | 対応済み（2026-12-06）: `linux-float-qualification`（旧PR #129）で、Linux x86_64・glibcの記録を認定とRelease受入に通せるようにした。WSL2のUbuntuで標準検証が全段成功し、Ubuntu CIの `float-linux` ジョブも成功した（[v0.1 リリース計画](#並行する作業)）。2026-11-04のLinux標準検証で14段中2段が失敗した原因は、浮動小数の結果ではなく、認定のCランタイム識別がWindows PEだけに対応していることだった。[再現記録](../../docs/parentheses-portability-20261104.md) |
| 文字型と文字リテラル（`'a'`） | 決定済み（2026-12-19）: [v0.3](#v03-文字と所有する文字列)で、Unicodeスカラー値を表す `char` を導入する。Cの `char` は1バイトの整数として `c_char`・`c_int`・`&[u8]` で扱い、v0.1 ではバイトリテラル `b'A'` だけを入れる |
| 浮動小数点のソフトウェア実装（`double` が32ビットの環境での `f64`） | v0.1 の後。`FLOAT-MODEL` の「満たせないtarget向けの専用runtime」に当たる |
| 静的な変数 | 初期化の時点、所有の規則、割り込みや再入からの読み書きをどう扱うかを決める。v0.6ではC側で状態を保持する |
| `volatile` | レジスターの読み書きを静的な変数とは別に検討する。v0.6ではC側の関数を使う |
| 外部パッケージ管理（`cytlus-pkg`） | 2026-12-02、shunniitaが構想のみ残して本体の機能を優先すると決定。[要件](../specs/offline-package-resolution/requirements.md)と[設計](../specs/offline-package-resolution/design.md)を構想として保持し、試作実装はブランチ `feat/offline-package-resolution` に置いたままmainへ統合しない。モジュール・import・同梱モジュール・名前解決を変える仕様は、この構想（モジュール名の一意性、絶対パスに依存しない識別、同梱名との衝突検査）と矛盾しないか設計時に照合する |
| 言語名と拡張子の最終決定 | 決定済み: 言語名Cytlus、拡張子 `.cyt`、コンパイラ `cytlusc`。`.cytl` と `cytlus` コマンドは予約のみで未実装 |

## Direct Implementation Candidates

- [x] `wrapping_*` / `checked_*` / `saturating_*` を予約名とする`tech.md`の規則 --
  言語側の共通宣言名検査へ3接頭辞を追加し、関数・構造体・仮引数・local・fieldの
  宣言経路を同じoracleで固定した。仮引数の束縛登録にも予約判定を適用し、式での参照に
  派生診断を重ねない。C規格由来の予約ではないため、`creserved`のC予約規則には混ぜていない。
  演算自体は `explicit-wrapping-operations` と `checked-addition` で個別に導入する
- [x] `struct 1 { x: i32 }` が診断1件ではなく2件を出す問題 -- 宣言の解析が前進せず
  失敗した場合、同期前に1トークン進めるよう修正した。不正な`struct`・`fn`の名前と
  名前欠落・EOFの診断件数と位置、後続宣言の維持、独立した構文・字句エラーの収集を
  回帰テストで固定した。意味解析とは独立したParserの回復修正で、新specは設けていない
- [x] 符号付き64bit最小値のリテラルが移植可能でないC定数になる問題 --
  `IntegerEmission::Int64Minimum`を追加し、`let m: i64 = -9223372036854775808;`を
  `i64 m = INT64_MIN;`として生成する。専用unit test、snapshot、gcc / clangの`-O0` / `-O2`
  E2Eで固定し、両compilerの`-Wall -Wextra -Werror -fsyntax-only`でも警告0を確認した。
  `numeric-literal-and-terminal-fidelity`の16ケースoracleも16/16で再検証した
- [x] snapshot の期待Cの末尾改行を固定するテストが無い問題 -- `tests/snapshot_format.rs`で
  期待C全件の末尾改行を検査する。LF・CRLFは1つなら受理し、改行の欠落・重複・CRだけの
  終端を拒否する。`run_snapshot.ps1`の比較・更新方法や既存の期待Cは変えず、
  `cargo test`と標準検証のRust段で、`TrimEnd()`が隠していた書式の崩れを検出する
- [x] 10進整数リテラルのサフィックスに `e` が含まれると float として誤分類される問題 --
  分類の判断から接尾辞を外し、接尾辞の集合は `src/numeric.rs` の1箇所だけが持つ形にした。
  `42usize` と `42isize` を、`0xFFusize` と同じく整数リテラルとして分類する。
  `usize` と `isize` は型検査で未対応の型名として診断する
- [x] 変数・仮引数・fieldの名前 `errno` や `EDOM` で生成Cがコンパイルできない問題 --
  `c-target-name-safety` は準拠したheaderを前提に、生成Cがincludeしないheaderのマクロ名を
  ファイルスコープでだけ改名していた。実際にはMinGWの `<stdlib.h>` が `<errno.h>` の
  `errno`・`EDOM`・`EINVAL` などを定義し、gccとclangが失敗した。2026-12-05、C標準のマクロ名を
  どの位置でも改名するよう修正した。`<limits.h>` の名前は `hosted-entry-point` の規則に残し、
  対象から外した。単体テストとE2E `leaked_header_macro_names` で固定し、gcc・clang・MSVCで確認した。
  既存のsnapshot 127件の生成Cは変わらない。
  MinGWの `<stdlib.h>` が定義する `<limits.h>` のマクロ名も改名対象に加え、hosted出力の固定名は起動関数にかかわらず検査する
