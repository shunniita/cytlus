# io-print 技術設計

## 概要

[承認済み要件](requirements.md)の32基準を対象に、hosted の同梱モジュール `io` を追加する。呼び出し側は C のラッパーなしで出力でき、書き込みに失敗した呼び出しでエラーを受け取れる。

```cytlus
import io;
fn greet() -> std.Result<Unit, io.Error> {
    io.println("Hello, world!")?;
    return io.print(42);
}
fn main() -> i32 {
    return match (greet()) { std.Result::Ok(_) => 0, std.Result::Err(_) => 1 };
}
```

成功時の標準出力は Hello, world!、環境標準の改行、42 の順で、末尾に改行はない。標準エラーは空となる。

## Boundary Commitments

### This Spec Owns

同梱版の識別、公開関数と trait、空行の署名選択、値の表示、UTF-8 検証、改行、出力完了と失敗の通知、到達した出力処理に限った C 生成を扱う。

### Out of Boundary

一般の多重定義、参照やスライスの型引数化、任意の trait の str 実装、浮動小数点、書式文字列、入力、ユーザー指定ファイル、永続化、端末設定、全体の改行設定は追加しない。呼び出しをまたいだ遅延出力、複数ストリームの全順序、失敗時の巻き戻しは保証しない。

### Allowed Dependencies

既存の import、標準 Result、trait 解決、単相化、借用・評価計画、到達性、C 名管理を使う。hosted の C 標準ライブラリと Windows の CRT に限定する。新たなアロケーター、Rust クレート、リンク対象を要求しない。

### Revalidation Triggers

型の追加時は trait と推論、引数の変更時は空行・所有権・診断、出力先や CRT の変更時は実バイト・外部 C との混在・失敗とトラップを再検証する。ロードや到達性を変えたらローカル優先、freestanding、未使用時の生成 C とヘッダーを再比較する。

## アーキテクチャ

```mermaid
flowchart LR
    Loader --> Library
    Library --> Typing
    Typing --> Validated
    Validated --> Reachability
    Reachability --> Emission
    Emission --> Runtime
```

既存の bytes と同じローカル優先の解決を使い、同梱版にだけ由来情報を付ける。公開関数は Cytlus の通常の関数として検査する。組み込み処理は private な末端関数だけに閉じ込める。C 生成時に利用者の綴りから対象を推定しない。

## File Structure Plan

リポジトリルートからの相対パス。新規と記したファイル以外は既存。

| 境界 | ファイル | 担当 |
|---|---|---|
| Loader | `src/lib.rs` | 各コンパイル入口から対象プロファイルを渡す |
| Loader | `src/iterator_syntax.rs` | 単一入力・モジュール入力の再解析で選択を維持する |
| Loader | `src/modules.rs` | ローカル探索、同梱ソースの登録、由来と ModuleId の保持 |
| Library | `src/stdlib/io.cyt`（新規） | 公開型、trait、各型の実装、値・借用・空行・改行・flush の関数 |
| Typing | `src/semantic.rs`、`src/semantic/io.rs`（後者は新規） | 登録時の由来引き渡しと、同梱宣言の署名照合・ID 対応表 |
| Typing | `src/semantic/traits.rs` | 同梱 Print と str の組に限った実装対象の許可 |
| Typing | `src/semantic/typing.rs` | 修飾呼び出しの空行選択と引数検査への合流 |
| Validated | `src/validated.rs` | 検査済みの末端関数の分類を読み取り専用で公開 |
| Reachability | `src/reachability.rs` | 既存の関数選択から必要な出力機能を集計 |
| Emission | `src/cnames.rs`、`src/codegen.rs` | 補助名の割当、ヘッダー・宣言・本体の出力位置を制御 |
| Emission | `src/codegen/io.rs`（新規） | 検査済みの型と関数 ID を使い末端関数の C 本体を生成 |
| Runtime | `src/codegen/io_runtime.c`（新規） | 必要部分を生成 C に埋め込む。文字変換、検証、書き出しを担当 |
| Verification | `tests/io_print.rs`、`tests/io_print/driver.c`、`tests/io_print/run.py`（新規） | 型・診断、外部 C との混在、実行とバイト比較 |
| Verification | `tests/run_compact.ps1`、`.github/workflows/ci.yml` | 標準検証と両 OS での実行を登録 |
| Verification | `docs/LANGUAGE_SPEC.md`、`docs/TRAITS.md`、`examples/hello.cyt` | 利用例、型の制限、実行結果の更新。既存の例の参照元も照合する |

## 処理の流れ

```mermaid
sequenceDiagram
    participant Caller
    participant Library
    participant Runtime
    Caller->>Library: 評価済みの値と出力先
    Library->>Runtime: 各型の本文を出力
    alt 本文の検証または出力が失敗
        Runtime-->>Library: Err
        Library-->>Caller: Err を伝播
    else 本文が成功
        opt 改行付き
            Library->>Runtime: 選択した改行を出力
        end
        Library-->>Caller: 最後の操作の Result
    end
```

空行は本文を経由しない。trait 実装から複数回出力する場合も、各出力が成功を返す前に書き出す。外側で本文の処理を再試行しない。

## 要件対応表

| 基準 | 担当 | 検証内容 |
|---|---|---|
| 1.1, 1.2, 1.4, 1.5 | Loader, Library, Typing | 整数推論、出力先の分離、式の評価回数、連結順 |
| 1.3, 1.6 | Typing, Library | 空行だけを許す署名選択、過不足の診断 |
| 2.1, 2.2, 2.3 | Library, Runtime | 全端点、真偽値、NUL を含む文字列 |
| 2.4 | Typing | 非対応型の拒否 |
| 3.1, 3.2, 3.3 | Library, Runtime | 範囲限定の全件検証、不正列で出力ゼロ |
| 4.1, 4.2, 4.3, 4.4 | Library, Runtime | 改行なし、環境選択、固定指定、本文の保持 |
| 5.1, 5.2, 5.3 | Library, Typing | 利用者実装の呼び出し回数と失敗時の改行抑止 |
| 5.4, 5.5 | Typing, Validated | trait 境界、共有借用と再利用 |
| 6.1, 6.2, 6.3, 6.4 | Library, Runtime | Result、flush、書き込み失敗、トラップ後の出力 |
| 6.5, 6.6 | Library, Runtime | 後始末とシグナル設定 |
| 7.1, 7.2 | Loader | 対象環境とローカル優先 |
| 7.3 | Reachability, Emission | 未使用時の依存と外部宣言の不変性 |
| 7.4 | Runtime | 成功・失敗後も外部 C の改行設定を維持 |

## コンポーネントとインターフェース

### Loader

`compile_program`、`compile_program_with_header`、`compile_with_profile` から内部ロード処理へ TargetProfile を渡す。既存のプロファイルなしの公開入口は hosted を既定にする。再解析用の provisional loader と単一入力の import 処理も同じ条件にする。

`try_exists_exact` が真ならローカルの io.cyt だけを読む。探索エラー・読込エラー・構文エラーから同梱版へ切り替えない。偽かつ hosted のときだけ ModuleInput に追加した BundledIo を選び、表示パスを `/stdlib/io.cyt` とする。freestanding では通常の未発見経路を使う。由来はロードごとの ID で追跡し、パスを偽装したメモリ入力でも特権を与えない。標準 Result は既存の暗黙 std から解決する。

### Library

`io.Stream` は `Out` と `Err`、`io.Newline` は `Native`、`Lf`、`CrLf`、`io.Error` は `InvalidUtf8`、`Write`、`Flush` を持つ公開 enum とする。以下の出力操作の戻り型はすべて `std.Result<Unit, io.Error>`。表の対は左が標準出力、右が標準エラー。

| 関数 | 引数 | 動作 |
|---|---|---|
| `print` / `eprint` | `x: T` | 値を出力 |
| `println` / `eprintln` | `x: T` または引数なし | 環境標準の改行を追加 |
| `println_with` / `eprintln_with` | `x: T, line: Newline` または `line: Newline` | 指定した改行を追加 |
| `print_ref` / `eprint_ref` | `x: &T` | 共有借用して出力 |
| `println_ref` / `eprintln_ref` | `x: &T, line: Newline` | 共有借用して改行を追加 |
| `print_bytes` / `eprint_bytes` | `data: &[u8]` | 指定範囲を UTF-8 として出力 |
| `println_bytes` / `eprintln_bytes` | `data: &[u8], line: Newline` | 検証成功後に本文と改行を出力 |
| `flush` / `eflush` | なし | 各出力先を明示的に flush |

全ての T に `T: Print` を要求する。値渡しの所有権は既存規則に従い、元の move 値を残すときは `io.print_ref(&item)` を使う。借用・バイト列の改行付き関数では環境標準を `io.Newline::Native()` で渡す。バイト列の直接出力例は `io.print_bytes(&data)`。新しいスライス型引数や暗黙の借用を導入しない。

```cytlus
pub trait Print {
    fn write(value: &Self, dest: Stream) -> std.Result<Unit, Error>;
}
```

固定幅8整数、bool、str の実装は io 内に置く。利用者の実装は対象型の宣言モジュールに置き、渡された dest を使う。例えば `Item` の i32 フィールドは `return io.Print::<i32>::write(&x.n, dest);` で出力できる。テキスト断片には公開の `io.write_str(text: str, dest: Stream)`、スライスには `io.write_bytes(data: &[u8], dest: Stream)` を提供する。利用者が独自に別の出力先へ書く副作用まで差し替えない。

汎用関数内では `Print::<T>::write(&x, dest)` を使う。参照仮引数も明示的に再借用する。別の型で同じ汎用ラッパーへ再入する経路は既存の診断を維持する。改行付き関数は本文の Result を `?` で検査してから改行を出力する。

### Typing と Validated

同梱版だけに `IoBindings` を作り、モジュール、Print の TraitId、空行転送先、末端の FunctionId と署名を解決する。通常の構文で private な固定署名の関数を宣言し、末端だけは生成時に本体を置き換える。代役本体は引数を使用した上で明示的な失敗を返す。登録漏れ・重複・署名違いは内部整合性エラーとして生成を中止し、代役を実行可能な C として出さない。

`resolve_qualified_callee` で import、公開性と同梱 ID を確認し、個数検査の前に println 系の0引数、println_with 系の1引数だけを専用の非汎用空行関数へ転送する。転送先の直接呼び出しは通常の非公開診断とする。空行へ明示型引数を指定した場合は非汎用関数への型引数エラーとする。他の過不足は公開名と許容個数を用いて元の位置で報告する。通常の呼び出しと同じく元の span に転送後の ID を記録し、引数を再評価しない。

`impl_type` で Str を許す条件は同梱 io の実装宣言かつ解決済みの同梱 Print に限定する。孤児規則、重複検査、一般の境界検査、単相化時の型置換、参照の有効期間は既存処理を使う。組み込み境界の列挙には追加しない。型のない代入や非対応型を文字列に変換しない。ValidatedProgram は検査済み ID からのみ末端の種類を返す。

### Reachability と Emission

`KeepSet` の選択後に残った末端だけを走査する。型別の処理、UTF-8 検証、改行、flush、共通書き出しの依存を閉じる。private 関数も既存の直接呼び出し辺で保持し、trait の具体化や空行経由でも漏らさない。import だけなら追加ヘッダー・関数・ライブラリ依存はゼロ。未使用時に予約名を増やさない。

関数の引数・戻り型・前方宣言には既存の生成器を使い、末端の本体だけを差し替える。標準 Result のタグとペイロードは既存の具体化済み列挙子から生成する。C の内部名は CNames で一意にし、追加ヘッダーのマクロ・型名・関数名との衝突も検査する。改名できない外部固定名の衝突は宣言位置で診断する。公開ヘッダーに内部型や補助宣言を出さない。評価順・式の退避・伝播・後始末は既存の計画に従い、出力固有の AST 再走査はしない。

## データモデルと Runtime

末端を Rust の列挙型 `IoLeaf` で区別する。各末端は dest と下表の入力を取り、同じ Result を返す。Stream と Newline の判定には解決済みの列挙子を使う。C 内部では文字列やスライスから読み取り専用の先頭ポインターとバイト長を取り出し、呼び出し後まで保持しない。

| 種類 | 入力 | 処理 |
|---|---|---|
| Signed / Unsigned | i64 / u64 | 各実装で同符号のまま拡幅。最大20桁分と符号の固定長領域に下位桁から詰める。負数の絶対値は符号なし領域で求め、最小値を符号付きで反転しない |
| Bool | bool | ASCII の true または false |
| Text | str | 保証済みの UTF-8 を長さどおりに送る。終端 NUL を含めない |
| Bytes | &[u8] | 指定範囲の検証を完了後、同じ範囲を送る。転送には `&data` を使う |
| Line | Newline | Native は生成 C の対象が Windows なら CRLF、それ以外の対応環境では LF。固定指定は対象に依存しない |
| Flush | なし | 指定先だけを flush する |

UTF-8 は RFC 3629 に従う。ASCII は 00–7F、2バイト列は C2–DF、3バイト列は E0–EF、4バイト列は F0–F4 で始まる。継続バイトは 80–BF に限り、第2バイトは E0 で A0 以上、ED で 9F 以下、F0 で 90 以上、F4 で 8F 以下に絞る。残り長を先に確認し、空範囲の先頭を参照しない。検証と送出はいずれも長さに比例し、追加領域は一定とする。

### 書き出しの完了条件

- 通常の hosted 環境では stdout または stderr にバイト単位で書き込む。要求長、返却長、ストリームのエラーを確認し、短い書き込みやエラーは失敗とする。本文または改行を送ったら返却前に対象の fflush の成否を確認する。明示 flush も同じ検査を行う。
- Windows では選択した C ストリームの保留分を先に fflush する。使用できる記述子を `_fileno` で取得し、負値なら複製せず失敗とする。`_dup` 後、複製側だけに `_setmode(fd, _O_BINARY)` を適用する。`_write` の1回の長さは INT_MAX 以下とし、正の部分書き込みは未送信部分だけを続ける。0または負値は失敗。複製に成功したらどの経路でも複製側だけを1回閉じ、閉じる処理の失敗も成功にしない。元のモードやプロセス既定は変更しない。明示 flush では複製しない。
- 本文中の CR、LF、NUL に変換を施さない。C の標準ストリームを使用可能な状態で呼び出す。永続化の要求、シグナル設定の変更、トラップ処理への flush の追加は行わない。

## エラー処理

| 発生点 | 呼び出し側に見える結果 |
|---|---|
| UTF-8 が不正 | `Err(InvalidUtf8)`。本文・改行とも送出前に戻る |
| 書き込み、記述子の取得・複製・設定・終了が失敗 | `Err(Write)`。送信済みの接頭部分を再送しない |
| 暗黙または明示の flush が失敗 | `Err(Flush)`。後始末の失敗で先行エラーを上書きしない |
| trait 実装が Err を返す | そのエラーを伝播し、改行を省く |
| 閉じたパイプ | SIGPIPE の既存動作を維持する。呼び出しが失敗を報告して戻る場合は発生段階に従う |

正常完了は `Ok(())`。エラーを標準エラーに自動表示しない。呼び出し側の `?` と後始末を通常の Result と同じ経路で処理する。利用者が既に出力した内容を取り消さない。

## テスト戦略

1. **Loader・到達性（7.1–7.3）**　CLI、メモリ入力、ヘッダー付き入口で同じソースを比較する。ローカル優先、同名関数の欠落、探索失敗、反復構文の再解析、同梱版不在、未使用 import を含める。開始版で通る非利用入力の C とヘッダーはバイト一致、未使用 import は同じ版の import なしと出力依存を比較する。
2. **型と評価（1.1–1.6、2.4、5.1–5.5）**　Hello World、0個・1個・2個、明示型引数、組み込み型と利用者の struct・enum を同じ汎用関数に渡す。副作用を記録し、失敗時にも実装は1回、改行は0回とする。move 型を成功後と失敗後に再借用する。非対応型、一般の str 実装、可変借用との衝突、非公開関数への直接呼び出しは診断位置・件数と C 出力なしを照合する。
3. **バイト比較（2.1–2.3、3.1–3.3、4.1–4.4）**　整数8型の最小・最大・ゼロ、両真偽値、日本語、NUL、空列、部分範囲、境界符号位置を試す。不正列は先頭・中間・末尾に置き、妥当な接頭部分も出ないことを確認する。両出力先を別々にバイナリで捕捉し、本文 `61 0A 62`、空行、末尾 CRLF、固定指定の直後の Native を比較する。
4. **失敗・保全（6.1–6.6、7.4）**　試験用 C ドライバーで短い書き込み、進捗ゼロ、flush 失敗、複製後の失敗を注入する。本番用フックは公開しない。明示 flush に追加バイトがないこと、`?` の失敗で後続処理がなく errdefer と defer が既存順で走ることを観測する。改行なし成功後に動的な範囲外添字でトラップさせ、出力全体を照合する。Linux は読取端を事前に閉じたパイプで SIGPIPE の既定と無視の両条件を子プロセスで検査する。Windows は外部 C の改行を前後に書き、成功・失敗ごとに元のテキストとバイナリの両モードを確認する。
5. **構成と互換性**　Linux と Windows の GCC・Clang で C99/C11/C17/C23 × O0/O2、Windows MSVC で C11 × Od/O2 を対象にする。未使用警告を含む既存の厳格設定を維持する。各構成のコマンド、入力、生成物、標準出力・標準エラー、終了状態を保存し、未実行を成功に数えない。既存の C 連携・型推論・Unit・文書検査と標準検証を直列で実行する。

## 導入順と再検証

まず Windows の記述子と外部 C 混在の小規模試験で方式の成立を確かめる。次に Loader の由来情報、型と署名の登録、到達性と末端生成を接続する。空行以外の通常の関数は既存の引数検査を使う。公開有効化は代役が残らず、成功と失敗の両経路が通ってから行う。独立に準備できる範囲は UTF-8 の境界データと外部 C ドライバーで、共通の登録表と生成器への組み込みは直列とする。

[調査記録](research.md)に既存の制約と採用理由を示す。設計の承認後に作業単位を決める。
