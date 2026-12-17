# io-input の調査記録

## 範囲と分類

既存の同梱 `io` への拡張（Extension）。軽い探索（design-discovery-light）を行い、外部の新しい依存はない。調査は 2026-12-17、`spec/io-input`（`510218f`）で行った。

## 既存の構成

| 項目 | 所在 | 設計への影響 |
|---|---|---|
| 同梱 `io` の宣言 | `src/stdlib/io.cyt`。出力関数は常に `Err` を返す代役本体を持ち、C 生成が置き換える | 入力も同じ「代役本体＋葉関数」の形にする |
| 葉関数の照合 | `src/semantic/io.rs` の `IoBindings::resolve`。`io.Error` は `InvalidUtf8`・`Write`・`Flush` の3つを厳密に要求し、葉は固定長配列 `[(FunctionId, IoLeaf); 9]` | 入力の葉は存在するときだけ照合する別の欄にする |
| 条件付きの宣言追加 | `src/io_format.rs` の `add_sprintf_error`。`program_needs_sprintf_error`（`src/modules/references.rs`）が参照を網羅的に走査し、参照があるときだけ `SprintfError` を io モジュールへ追加する | 入力の宣言も同じ方式で追加し、非利用プログラムの生成 C を変えない |
| C の断片 | `src/codegen/io_runtime.c` の `cytlus-io:begin/end <name>` 区画を必要な分だけ埋め込み、識別子は `src/cnames/io.rs` が割り当てる | 入力の区画を追加する |
| 結果の組み立て | `src/codegen/io.rs` の `io_result`。`Err` の payload は列挙型だけを想定 | 入力のエラーも payload なしの列挙型にする |
| 出力の flush | `cytlus_io_write_bytes` は POSIX では書き込み後、Windows では書き込み前に `fflush` し、成功を返す時点で出力先へ渡し終えている | 要件1.8は既存の出力で満たされる。入力側の処理は不要 |
| Windows の改行変換 | 出力は `stdout` を `_dup` し、複製側だけ `_setmode(_O_BINARY)` にする。元のストリームの設定は変えない | 入力も同じく複製した記述子を binary にして読む |
| `?` の型規則 | `docs/LANGUAGE_SPEC.md:272-276`。エラー型は完全一致が必要で、暗黙変換はない | 入力と出力のエラー型は混ぜられない。利用者は `match` で変換する |
| 入れ子の汎用型 | `std.Result<std.Option<i32>, i32>` の例が `docs/LANGUAGE_SPEC.md:249` にある | EOF を `Ok(None)` で表せる |
| 標準入力の既存の扱い | `src/` に標準入力を読むコードはない。`docs/LANGUAGE_SPEC.md:4599` は「標準入力は扱いません」と書く | 言語仕様の該当文を書き換える |

## 設計判断

### EOF を `Ok(None)` で表す

- 候補：(a) `Result<Option<i64>, ReadError>` で EOF を `Ok(None)`、(b) `ReadError::Eof` を失敗の1種にする。
- (b) では `?` が EOF を失敗として呼び出し元へ伝播し、`errdefer` が走る。EOF は正常な終わりなので (a) を選ぶ。`let ... else` と組み合わせると `let std.Option::Some(n) = io.read(&mut buf)? else { break; };` と書ける。

### 整数変換は型ごとの8関数

- 候補：(a) `parse_i8` 〜 `parse_u64` の8関数、(b) 戻り型で型を決める汎用関数 `parse<T>`。
- (b) は戻り型からの型引数の推論が成り立つか確認できておらず、明示の型引数でも trait の追加と照合が要る。(a) は既存の `Print` の impl と同じく型ごとに書き下すだけで済む。(a) を選ぶ。

### 読み込みの実装

- POSIX は `getc`・`ungetc` で `stdin` を読む。POSIX 専用の `read` は C99 の厳格モードで宣言されないため使わない。
- Windows は `stdin` が text モードで、CRLF を LF に変え、`0x1A` を終端として扱う（要件2.2に反する）。`_dup(_fileno(stdin))` で複製した記述子だけを `_O_BINARY` にし、`_read` で読む。`_read` は `stdin` の `FILE` の内部バッファを経由しないので、先読みした分は runtime の静的バッファに持つ。
- バイト読み込みは、容量を満たすか、LF を読むか、EOF に達するまで続ける。端末では1行ずつ返り、パイプでも容量まで読める。
- EOF を一度返したら runtime の静的な状態に記録し、以後は読まずに EOF を返す（要件1.3）。glibc の EOF の固着に頼らない。

### Windows のコンソールでの Ctrl+Z（タスク 2.1、2026-12-18 に利用者が確認）

`_dup(_fileno(stdin))` の複製を `_O_BINARY` にして `_read` で読むプログラムを、利用者が Windows Terminal で動かした。`_isatty` は非0だった。

| 入力 | `_read` の結果 |
|---|---|
| `abc` と Enter | 5バイト `61 62 63 0D 0A` |
| 行頭の Ctrl+Z と Enter | 0バイト（EOF） |
| `ab`・Ctrl+Z・`c` と Enter | 6バイト `61 62 1A 63 0D 0A` |

コンソールは binary の記述子でも、行頭の Ctrl+Z を0バイトの EOF として返し、行の途中の Ctrl+Z は `0x1A` として渡す。要件2.5はこの挙動だけで満たせるので、`_isatty` の分岐は入れない。runtime は0バイトを通常の EOF として扱い、`_isatty` を衝突回避の対象にも加えない。

## 合成の結果

- 汎化：バイト読み込みと行読み込みは、1バイトの取得と1バイトの先読みだけを共通の土台にする。取得の実装だけが OS で分かれる。
- 採用と自作：入力の書式解析に `strtol` 系は使わない。`strtoll` は先頭の空白の定義がロケールに依存し、`0x` の受理や範囲外での飽和があり、要件4の規則と合わない。数字列の解析は自作する。
- 単純化：範囲の判定は C 側で最小値と最大値を受け取る2つの runtime 区画（符号付きと符号なし）にまとめる。公開の8関数をそれぞれ葉にし、C 生成が型ごとの境界を渡して結果を目的の型に変換する。2つの非公開の葉の上に `as` で変換する薄い関数を重ねる案もあるが、葉の照合と宣言が増えるだけで、範囲の判定はどちらでも C 側で1回になる。

## 危険と対策

| 危険 | 対策 |
|---|---|
| 外部 C が同じプロセスで `stdin` を `FILE` 経由で読むと、Windows では runtime の先読み分と順序が混ざる | 範囲外として言語仕様に書く |
| 入力の宣言を追加したプログラムで、型引数付き enum の具体化番号がずれる | io-printf と同じく、非利用プログラムの生成 C が開始版と一致することを試験する |
| Windows のコンソールでは、binary で読むと Ctrl+Z が `0x1A` のバイトとして届き、EOF を入力する手段がなくなる | 記述子がコンソールのとき（`_isatty`）に限り、行頭の `0x1A` を EOF として扱う。パイプとファイルは要件2.2どおり `0x1A` を保つ。Astra の設計レビューで要件2.2との矛盾を指摘され、例外を要件2.5として明記した |
| 試験の期待値に Python の `int` を使うと、`1_000`・全角数字・`-0`（符号なし）を受理してしまう | 書式は正規表現で独立に判定し、`int` は値の計算だけに使う（Astra の設計レビューで指摘） |
| 端末からの入力で CR の直後の先読みが待ちになる | CRLF の判定に必要な待ちで、行の終わりには LF が続くため実害はない。言語仕様に書く |
