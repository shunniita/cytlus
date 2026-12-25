# 文字列操作の設計

## 概要

[要件](requirements.md)の4操作を、専用の借用文字列型 `strview`、成功と失敗の分岐 `if let`、`str` の走査と順序比較として加える。値は生成 C で既存の `str` と同じ構造体にし、比較・添字・長さ・バイト列の補助関数を共有する。新しい仕組みは、成功ブロックの間だけ借用元の変更を禁止する検査に限る。調査の詳細は[調査記録](research.md)に示す。

```cytlus
fn vowels(word: strview) -> i32 {
    let mut n = 0;
    for c in word { if c == 'a' || c == 'あ' { n += 1; } }
    return n;
}

fn main() -> i32 {
    let mut buf: [u8; 5] = [65, 0xE3, 0x81, 0x82, 66];
    let mut found = 0;
    if let text = strview::from_utf8(&buf[0..5]) {
        if let middle = text[1..4] {
            found = vowels(middle);
        } else reason {
            found = match (reason) {
                std.SubstrError::OutOfRange() => -1,
                std.SubstrError::NotBoundary() => -2,
            };
        }
    } else {
        return 1;
    }
    buf[0] = 66;
    return if found == 1 { 0 } else { 2 };
}
```

### Goals

- 検査に成功した範囲だけを、その場で名前を付けて読めるようにする。
- 借用の終わりを `defer` の実行後に固定し、`return`・`?`・`break`・`continue` のどの抜け方でも同じ規則にする。
- 4操作を使わない既存プログラムの生成 C を変えない。

### Non-Goals

- `strview` の `match`、汎用の借用検査、`if let` による一般の pattern 照合、所有する文字列、値を返す `if let`。

## Boundary Commitments

### This Spec Owns

- 型名 `strview` の予約と解決、`ResolvedType::StrView`、書ける位置と使える位置の制限。
- 文 `if let 名前 = 元 { ... } else [名前] { ... }` の構文・型検査・評価順・生成。
- `std.SubstrError` と、参照されないときにそれを省くこと。
- 成功ブロックの間の借用の保護（以下「貸出」）と、その診断。
- `str`・`strview` の `for` による走査、6種の比較、`strview` の `len`・添字・`&t.bytes`。
- `str` が組み込み境界 `Ord` を満たすこと。
- v0.3 では `str`・`strview` の1バイト添字のうち、整数リテラル、単項の `-`、括弧だけで負と分かる添字をコンパイル時に拒否する（8.4）。

### Out of Boundary

- `&[T]`・`&mut [T]`・`&T` の規則、完全式の競合規則、`match` のガードの保護規則。いずれも変えない。
- `io` の関数と書式。`strview` の出力には `io.print_bytes(&t.bytes)` を使う。
- 定数評価での `strview`・`if let`・`str` の順序比較。既存の未対応の診断にする。
- 所有する文字列を借用元に加えること（`owned-string`）。
- 今回の添字の変更では、所有文字列の仕様、定数評価の対象、部分文字列・バイト列の範囲規則、C の実行時検査を変えない。

### Allowed Dependencies

- 場所の重なり判定 `ReferencePlacePath::overlaps` と、`moves/flow.rs` の書き込み検査・後始末の巻き戻し。
- `&[u8]` の実引数の型検査と評価計画（配列、スライスの転送、範囲、`&s.bytes`）。
- `io_runtime.c` の `validate_utf8` セクション。
- 停止の入口（`t[i]` の範囲外だけで使う）。新しいヘッダー、外部ライブラリ、ヒープは使わない。
- 1バイト添字の判定では型検査の既存の `eval_integer_const` と `string.String` の診断を使う。

### Revalidation Triggers

- 場所の重なり、後始末の順序、`frames` の構造、書き込みを表す新しい式や文を変えたら、要件4の試験を再実行する。新しい書き込みの式は `check_protected_write` を必ず通す。
- `str` の C での表現を変えたら、`strview` の全操作と C 連携を再検証する。
- `owned-string` が借用元を増やすときは、貸出の場所を求める関数と、解放を移動として扱うかを見直す。
- std に具体的な（型引数のない）enum や struct を足すときは、参照されないときに省く処理の対象にする。省かないと利用者の汎用 enum の C 名の番号がずれる（調査記録に実測）。
- 整数の定数判定や添字の型検査を変えたら、3種類の文字列の静的拒否と動的停止、配列・スライス・ブロックの添字、部分文字列とバイト列の範囲を再確認する。

## 言語の形

| 書き方 | 意味 | 要件 |
|---|---|---|
| `strview` | 借用文字列の型。通常の関数・汎用関数・メソッドの仮引数の型としてだけ書ける | 5.1、5.8 |
| `if let t = s[a..b] { } else e { }` | `s` は `str` を保持する場所か、借用文字列の名前。失敗理由 `e` は `std.SubstrError` | 1.x、2.x |
| `if let t = strview::from_utf8(X) { } else { }` | `X` は `&[u8]` の実引数に書ける式（`&buf[0..n]`、`&xs`、`&s.bytes` など） | 1.x、3.x |
| `f(t)` | `strview` 仮引数へ渡す。`&` は付けない | 5.1、5.7 |
| `for c in s` / `for c in t` | `char` を順に取り出す | 6.x |

- `else` は必須。`else` の後の名前は、部分文字列では省略でき、`from_utf8` では書けない（失敗理由が1つのため）。`from_utf8` に名前を書いた場合は専用の診断にする。`else if` は受け付けず、`else { if ... }` と書く。
- `=` の右は `if` の条件と同じ設定（構造体リテラルを始めない）で解析する。`if let t = foo { ... }` の `{` を構造体リテラルとして読まないため。
- `if let` は今の構文では必ず誤りになるため、既存の有効なプログラムと衝突しない。値の位置の `if` と `else if let` には加えない。
- 開始・終了は `i64` で検査し、範囲の定数検査は行わない。`s[2..1]` も実行時に失敗側へ進む（2.2）。両端の省略は受け付けない。
- `strview` は `str`・`char` と同じ扱いで予約し、関数・型・仮引数・局所変数の名前に使えなくする。この名前を使う既存プログラムは改名が要るため、移行の説明に書く。
- 失敗理由は `pub enum SubstrError { OutOfRange, NotBoundary }`。

## Architecture

新しい段は作らない。文を1種類加え、既存の各段で処理する。

```mermaid
flowchart LR
  P[構文解析 if let] --> T[型検査 元と束縛と使える位置]
  T --> R[完全式の競合 ヘッダ全体]
  R --> F[flow 貸出と後始末]
  F --> E[評価計画 一時変数]
  E --> C[C 生成 検査と分岐]
  T --> S[std の省略 SubstrError]
```

### 貸出の検査（1.6、4.1〜4.6）

`moves/flow.rs` の後始末のスタックに貸出を載せる。独立した表にしないのは、後始末の実行と借用の終わりの順序をスタックの構造で保証するためである。

```rust
struct Loan { path: ReferencePlacePath, name: Span }

#[derive(Default)]
struct Frame<'a> { deferred: Vec<Deferred<'a>>, loan: Option<Loan> }
// MoveFlow::frames: Vec<Vec<Deferred>> を Vec<Frame> に変える
```

`if let` の検査の順序:

0. `frames` を保存する。
1. 基底の場所を `check_expression(基底, PlaceRead)` で検査する。移動済みの値からの借用と、場所に含まれる添字（`rows[i]` の `i`）の式がここで調べられる。`from_utf8(&buf[a..b])` では基底 `buf` と端点 `a`・`b` を分ける。
2. 貸出だけを持つ frame を積む。場所は、範囲を切り出す前の基底の `ReferencePlacePath` とする。
3. 開始・終了の式を検査する。`from_utf8(&buf[a..b])` の `a`・`b` もここで検査する。
4. frame を積んだまま成功ブロックを `check_block` で検査する。`check_block` は自分の frame を別に積む。
5. 所有の状態は3の直後へ、`frames` は0で保存したものへ戻し、失敗ブロックを検査する。終わったら `frames` をもう一度0のものへ戻し、両者の出口を `if` と同じく合流する。成功ブロックが `return` で終わると外側の貸出まで外れているため、この復元を省くと外側の借用元を書き換えられる。

この形で得られる性質:

| 抜け方 | 動き |
|---|---|
| 正常終了 | `check_block` が内側の `defer` を貸出の下で検査し、戻った後に貸出を外す |
| `return`・`?` | `unwind(0)` が内側の `defer`、貸出の frame、外側の `defer` の順に外す。`?` は `observed_guards` を消すが、貸出は `frames` にあるので残る |
| `break`・`continue` | ループの深さまで同じ順に外す。ループの外側にある貸出は残る |
| 入れ子 | 内側の frame だけが外れ、外側の貸出は残る |

- 書き込みの検査: `check_guard_write` を `check_protected_write` に変え、ガードの観察対象に続けて全 frame の貸出を調べる。呼び出し元は現在の7か所（代入、複合代入、組の代入、`&mut` の実引数、可変のレシーバ、イテレータの反復元、所有値の移動）で、どれも場所の重なりを使う。`observed_guards.is_empty()` で検査を飛ばす箇所は、貸出がある場合も検査する条件に変える。
- `for` の更新式: `continue` の後に更新式を検査するときは、ループ入口の frame を復元してから行う。今は本体の別経路の `return` が外側の frame まで外した状態のまま検査するため、そのまま載せると更新式で借用元を書き換えられる。
- 共有の読み取りと共有借用はこの検査を通らないので許される（4.2）。元が `strview` の場合の貸出は、変更できない名前に付くので無害で、特別扱いしない。元の借用は外側の貸出が保護する。
- 検査できないときに受理しない: 今の flow は、情報の不足で途中終了すると診断を出さずに結果を捨てる。`if let` を含む本体で、ほかの診断がないのに一度も検査が完了しなかった場合は、コンパイラの内部エラーとして停止する。無名関数は、本体に汎用関数の呼び出しがあると1回目の検査が完了せず、具体化の後の検査で完了する。そのため判定は、すべての具体化が終わった時点で本体（通常の関数・汎用関数の具体化・無名関数）ごとに行う。型引数を省略した汎用呼び出し（`std.min(s, "z")`）も、宣言の検査では未解決のまま診断なしで終わるため、宣言の検査では判定しない。一度も具体化されない汎用関数は出力されないので判定の対象外とし、違反の診断は既存の移動検査と同じ範囲にとどまる。
- 前提の修正: 今の flow は、名前付き定数を使う本体の検査を黙って飛ばす（調査記録）。場所を持たない解決済みの定数を、事前検査と本検査の両方でスカラー値として扱うように直す（別の PR `fix/move-check-named-constants` で先に入れる）。`s[0..END]` を受理しつつ保護を効かせるために必須で、既存の移動検査の不具合の修正でもある。
- `return` より後の到達しない文は、既存の移動検査と同じく検査しない。実行されないため借用を破れない。
- 診断: ``cannot change, mutably borrow or move this place while `t` borrows it``。位置は書き込む側の式。

別名について。`strview` は保存できず、参照も引数の間しか存在しない。無名関数は値をコピーして捕捉し、可変の大域変数はない。したがって関数内で同じ記憶域へ届く道は、同じ root の場所か、仮引数どうしの重なりだけで、後者は既存の「同じ呼び出しで重なる可変参照の禁止」が呼び出し元で防ぐ。`f(t, &mut buf)` は貸出の検査で拒否される。

### 完全式の競合

`if let` のヘッダ（元、開始、終了）を1つの完全式として扱う。今の `check_full_expression` は1つの `Expression` を前提とするので、変更と使用の収集を複数の式について行う入口を加える。`from_utf8` の実引数は、既存の実引数と同じく実引数自身の位置を参照の記録の鍵にする。`from_utf8` の実引数の参照は既存の実引数と同じ表に記録する。型検査か競合の誤りがあれば flow の診断は出ない（既存の規則）ので、二重に報告しない。

## File Structure Plan

パスはリポジトリのルートから示す。新規と記したもの以外は変更。

### 構文と型

| ファイル | 担当 |
|---|---|
| `src/ast.rs` | `Statement::BorrowText { token, name, source: TextSource, success, failure_name, failure }`、`TextSource::{ Substring { place, start, end }, Utf8 { argument } }` |
| `src/parser.rs`、`src/parser/borrow_text.rs`（新規） | `if` の次が `let` なら専用の解析へ進む。`defer if let` も同じ入口を通す |
| `src/types.rs` | `ResolvedType::StrView`、`contains_str`、`ForEachSourcePlan::Text`、一時変数の役割 `TextInput`・`TextStart`・`TextEnd`・`TextStatus` |
| `src/semantic.rs` | 型名の解決と予約、`TypePosition` による位置の制限、大きさの下限（`str` と同じ）、文の走査 |
| `src/stdlib/std.cyt` | `SubstrError` |
| `src/modules.rs` | `SubstrError` を、`else` に名前を持つ `if let` も `std.SubstrError` への言及もないときに省く。`strview` をモジュール名に使うことも拒否する |

### 意味解析

| ファイル | 担当 |
|---|---|
| `src/semantic/borrow_text.rs`（新規） | 元・端点・束縛・失敗理由の型検査、貸出の場所の記録、各位置で借用文字列の名前を受け取る関数 `text_operand` |
| `src/semantic/typing.rs`、`src/semantic/typing/call_inference.rs` | 値の位置の `strview` の拒否、比較の組み合わせ、`Ordering` に `Str`、実引数、`len`・添字・`.bytes`、代入と参照の拒否 |
| `src/semantic/moves/flow.rs` | 名前付き定数の扱い、更新式の前の frame の復元、`Frame`・`Loan`、`check_protected_write`、`if let` の検査、内部エラー |
| `src/semantic/references.rs`、`src/semantic/returns.rs` | ヘッダの完全式の検査、両分岐が抜ける文の判定 |
| `src/semantic/range_foreach.rs` | `str`・`strview` の反復元 |
| `src/semantic/generic_types.rs`、`src/semantic/tagged_unions.rs` | 汎用の宣言での位置の制限、`if let` の外の `strview::from_utf8` の診断 |
| `src/semantic/closure_typing.rs` | 捕捉できる型から `StrView` を除く（今の判定は未知の型を許すため明示が必要） |
| `src/semantic/evaluation.rs` | `if let` と走査の評価計画 |
| `src/semantic/bodies.rs`、`patterns.rs`、`const_eval/`、`generic_types/uses.rs`、`src/trait_paths.rs`、`src/modules/references.rs` | 文の走査に `BorrowText` を加える。定数評価では拒否する |

### 生成

| ファイル | 担当 |
|---|---|
| `src/cnames.rs` | 比較・切り出し・復号の補助関数名（使うときだけ割り当てる）、文の走査 |
| `src/reachability.rs` | `strview` を `str` の需要に数える。`validate_utf8` の需要 |
| `src/codegen/strings.rs` | 補助関数 `compare`・`substring`・`next_char` |
| `src/codegen/borrow_text.rs`（新規） | `if let` の生成 |
| `src/codegen.rs`、`src/codegen/range_foreach.rs`、`src/codegen/subslices.rs`、`src/codegen/io.rs` | C 型、順序比較、走査、`strview` のバイト列、`validate_utf8` の共有 |

### 試験と文書

| ファイル | 担当 |
|---|---|
| `tests/str_operations.rs` | 受理・拒否・診断の位置・生成 C、v0.3 の負の添字の診断 |
| `tests/e2e/cases/NN_str_*.cyt`（新規）、`tests/snapshot/expected/`、`tests/freestanding/` | 実行結果、停止、生成 C の固定 |
| `tests/str_operations/compat.py`（新規） | 変更前との比較 |
| `docs/LANGUAGE_SPEC.md`、`docs/STD.md`、`README.md`、`README.ja.md` | 規則、実行できる例、移行 |
| `src/codegen/borrow_text_tests.rs` | 負の値を持つ変数など、動的な範囲外の添字での停止 |
| `tests/str_operations/index_compat.py`（新規）、`tests/str_operations/README.md` | 統一前後の固定比較と再現手順 |
| `docs/RELEASE-v0.3.0.md`（新規） | v0.2 からの非互換を示す未公開の変更履歴 |

## Components and Interfaces

### 1. 型 `strview` と使える位置（5.1〜5.9、9.x）

- `primitive_type("strview")` が `StrView` を返す。`TypePosition` が通常の関数の仮引数のときだけ通し、それ以外は ``` `strview` is only allowed as a function parameter type``` と診断する。戻り値、変数の注釈、field、要素、型引数、参照先、スライスの要素、無名関数、外部関数、`#[export]`、定数が対象になる。宣言の解決時に行うので、未使用の関数でも拒否する（5.8）。判定は `TypePosition::allows_strview` に置き、通常の型の解決（`semantic.rs`）と、汎用の宣言の型の解決（`generic_types.rs`。独自に `primitive_type` を呼ぶ）の両方から使う。
- 仮引数は値渡し（`ParameterPassing::Value`）で、束縛は不変とする。`mut t: strview` は拒否する。
- 値としての使用は既定で拒否する。名前の型付けの入口（`type_expression` の識別子の分岐。スライスの仮引数を拒否している箇所）で `StrView` を見つけたら ``a borrowed string cannot be stored or used as a value`` と診断し、次の位置だけが先に `text_operand` を呼んで許可する。

| 許す位置 | 結果の型 |
|---|---|
| `strview` 仮引数への実引数 | — |
| 比較の左右 | `bool` |
| `for` の反復元、`if let` の `t[a..b]` の元 | — |
| `t.len`、`t[i]` | `i64`、`u8` |
| `&t.bytes`、`&t.bytes[a..b]` | `&[u8]` |

- 汎用関数の型引数の推論（`call_inference.rs`）は `resolve_value` を通らず `type_expression` を直接呼ぶので、拒否はこの入口に置く。`text_operand` は、名前の使用・捕捉・`defer` からの参照を通常の識別子と同じく記録する。
- この形により、`let`・代入・戻り値・複合値・汎用関数の推論・`match`・`as` は、個別の検査を足さなくても拒否される（5.2、5.3、5.9）。無名関数の捕捉だけは別の判定なので明示的に除く。
- `t.len`・`t[i]` は `str` と同じ計画と補助関数を使う。代入と `&t[i]`・`&t.len` は、`str` の判定（`contains_str_projection` と代入先の検査）に `StrView` を加えて拒否する（9.5、9.6）。`&t`・`&mut t` は専用の診断にする（5.7）。

### 2. `if let` の型検査（1.1、1.5、2.1、2.5、3.1）

- 元が `X[a..b]` の形: `X` が `strview` の名前か、`str` を保持する場所（`&s.bytes` と同じ判定）。リテラル・呼び出しは拒否する。
- 元が `strview::from_utf8(引数)` の形: 引数を `&[u8]` の仮引数への実引数として、既存の関数で検査する。この名前を他の位置で使うと ``the result of `strview::from_utf8` must be handled by `if let` `` と診断する。
- 成功側の名前は成功ブロックの scope に不変で宣言し、失敗側の名前は失敗ブロックの scope に `std.SubstrError` で宣言する。

### 3. 生成と実行時の判定（1.2〜1.4、2.x、3.x、4.6、8.1）

元、開始、終了の順に一時変数へ退避してから判定する。成功側の名前は記憶域を指す構造体の値なので、後で `i` を変えても参照先は変わらない（4.6）。

```c
input = s; start = a; end = b;
status = cytlus_str_sub(input, start, end, &view);   /* 0 成功, 1 範囲外, 2 境界違反 */
if (status == 0) { const cytlus_str t = view; (void)t; /* 成功 */ }
else { /* e を status から作る */ /* 失敗 */ }
```

| 補助関数 | 契約 |
|---|---|
| `substring(value, start, end, out)` | `0 <= start && start <= end && end <= len` を先に調べ、次に長さより小さい各端のバイトが `10xxxxxx` でないことを調べる。成功時だけ `out` に書く。停止しない |
| `validate_utf8` | 既存のセクションを使う。hosted で `io` も使う場合は1つを共有する。freestanding では `size_t` を既存の `u64` に置き換えて出し、ヘッダーを増やさない |
| `next_char(value, index)` | `index` の位置から1文字を復号して進める。値が妥当な UTF-8 であることを前提に、検査しない |
| `compare(left, right)` | `unsigned char` として比べ、負・0・正を返す。`memcmp` は使わない |

- `from_utf8` は `&[u8]` の記述子を評価し、`{data, (i64)len}` を `view` として `validate_utf8` の結果で分岐する。

### 4. 走査（6.x）

`ForEachSourcePlan::Text` を加える。反復元を1回評価して一時変数に写し、`while (index < len)` で `next_char` を呼び、束縛に入れて本体を実行する。`break`・`continue` と後始末は配列の `for` と同じ経路を使う。`str` ではリテラルや呼び出しの結果も反復元にできる。束縛は配列の `for` と同じく1つの名前とする。

### 5. 比較と `Ord`（7.x）

- `BinaryKind::Ordering` が `Str` を受け付ける。組み込み境界 `Ord` は同じ判定を使うので同時に満たされる。`Ordering` と `Equality` は `StrView` も受け付ける（型の一致検査より前にこの判定で両辺を調べるため）。型引数には位置の制限でなれないので、境界の判定から `StrView` が見えることはない。
- 左右の型の一致検査で、`Str` と `StrView` の組み合わせを許す。
- 比較の記録に、等値か順序かと、左右のどちらかが文字列型であること（今は左が `str` の場合だけ記録する）を加え、名前の割り当て・到達性・生成が同じ記録を使う。使わない側の補助関数は出さない。生成は `==`・`!=` では既存の `eq`、順序では `compare(l, r) < 0` の形にする。今の生成は `==`・`!=` 以外で panic するため、型検査の変更と同じタスクで入れる。左右の退避は `==` と同じ計画に従う。

### 6. 既存出力の維持（8.2、8.3、8.4）

- 補助関数と名前は使うときだけ割り当てる。`strings.rs` の既存の補助関数の本文と順序は変えない。
- `else` に名前を持つ `if let` は、`import std;` がなくても std を読み込む条件に加える（`Search::Std`）。
- `SubstrError` を残すかの判定は、宣言・型・pattern・式をすべて走査する既存の `program_mentions` を使う（`SprintfError` と同じ方式）。関数の本体だけを見る `omit_unused_functions` の走査では、`fn f(e: std.SubstrError)` を見落とす。
- 補助関数の仮引数の名前は既存の `cytlus_str_left`・`right`・`value`・`index` を使い回し、足りない名前は補助関数を出すときだけ割り当てる。

#### v0.3 の1バイト添字（8.2〜8.4、9.2〜9.4）

`src/semantic/typing.rs` の `type_index_access` で、基底の型と添字の整数型を確認した後、`str`・`strview`・同梱の `string.String` に同じ判定を適用する。既存の `eval_integer_const` が負値を返すときは、添字式の `span` に `` string index `-1` cannot be negative ``（例は値が `-1` の場合）を報告し、`StringIndexPlan` の登録前に `TypeResult::Poisoned` を返す。型のエラーや所有文字列の一時値に対する診断の順序は維持する。

受理する添字では符号情報を含む従来の計画を残す。基底、添字をこの順で各1回評価し、長さと照合してから読む。0以上の定数も検査する。二項演算や変数を新たに定数扱いしない。部分文字列の失敗分岐、バイト列の範囲検査、配列・スライス・ブロックの計画には手を加えない。

## Requirements Traceability

| 要件 | 構成要素 | 検証 |
|---|---|---|
| 1.1 | 構文、2 | `else` の欠落、値としての `from_utf8`・`s[a..b]` |
| 1.2 | 評価計画、3 | 副作用の順序、端点の `?` |
| 1.3、1.4 | 3 | 各側が1回だけ動くこと、失敗側での書き換え |
| 1.5 | 2 の scope | 失敗側と分岐の後の参照 |
| 1.6 | 貸出の手順3、完全式 | 端点での `&mut buf`、`&mut rows[0]` |
| 2.1〜2.4 | `substring` | 要件の例、i64 の最小・最大、空、NUL、定数の逆順 |
| 2.5 | 2 | リテラル・呼び出しの拒否、束縛後の受理 |
| 3.1〜3.3 | `validate_utf8` | 境界値（U+007F〜U+10FFFF の各長さの端、過長、サロゲート、途切れ）、範囲外に不正なバイトがある入力 |
| 4.1、4.2 | `check_protected_write` | 書き込み7種ごとの拒否と、重ならない場所の受理 |
| 4.3〜4.5 | frame の巻き戻し | 抜け方5種と `defer` の組、外側の `defer` での変更、次の反復 |
| 4.6 | 3 | `rows[i]` を借りて `i` を変える |
| 5.1 | 1 | 転送と再転送 |
| 5.2、5.3、5.9 | 1 の既定の拒否、捕捉 | 位置ごとの拒否 |
| 5.4 | 1 | `char`・長さ・バイト・比較結果の返却 |
| 5.5 | `&t.bytes` | 配列関数、外部 C への長さ付きの受け渡し |
| 5.6 | `TypePosition` | 外部関数、`#[export]` |
| 5.7、5.8 | 1 | `mut`、再代入、`&t`、未使用関数の `&strview` |
| 6.1〜6.3 | 4 | 1〜4バイト、NUL、結合文字、空、`break`・`continue` と `defer` |
| 7.1〜7.3 | 5 | 6演算子×4組の型、接頭部分、NUL、0x7F と 0x80 |
| 7.4 | 5 | `std.min::<str>`、推論、`T: Ord` |
| 8.1 | 3、5 | hosted と freestanding の同じ入力 |
| 8.2 | 6 | 変更前との比較 |
| 8.3 | 既存の範囲検査 | `from_utf8(&buf[0..9])` は長さ5の固定長配列でコンパイル時拒否、実際の長さが5のスライスで実行時停止、`xs[i][0..1]` の添字の停止 |
| 8.4 | 6 の1バイト添字 | 3型・両出力の拒否位置と受理例、統一前後の固定比較 |
| 9.1〜9.4 | 1 | `len`、継続バイト、範囲外の停止、負の添字 |
| 9.5、9.6 | 1 | 代入と `&t[i]`・`&t.len` の拒否 |

## Error Handling

検査の失敗は失敗側の分岐、要件8.4の負の添字はコンパイル時の診断、実行時に判明する範囲外の添字と `&[u8]` の範囲違反は既存の停止、それ以外はコンパイル時の診断で表す。実行時の新しい停止はない。

## Testing Strategy

1. `tests/c_internal_linkage/compat/after.json.gz` の2,382件を変更前の基準にする。差は、`str` の順序比較と `std.min::<str>` の拒否が受理に変わる入力（`max`・`clamp`・利用者の `T: Ord` を含む）だけであることを、入力ごとに確かめる。この基準に `strview` という名前を使う入力はないので、予約は別の試験で確かめる。`str` の走査を拒否する既存の試験（`range_foreach.rs`）は受理に変える。
2. 名前付き定数を使う関数・無名関数・汎用関数で、移動済みの値の使用と貸出の違反を拒否することを確かめる。`continue` と別経路の `return` を持つ `for` の更新式で借用元を書き換える例も拒否する。入れ子の内側の成功ブロックが `return` した後の失敗側と後続の文で、外側の借用元の変更を拒否すること、移動済みの値からの借用を拒否することも確かめる。
   貸出は flow の単体試験で、書き込み7種×抜け方5種を表にして確かめる。書き込みの種類を1つ検査から外すと試験が失敗することも確かめる。
3. 拒否の試験は診断文と位置まで固定する。値の位置の拒否は、式と文の種類を列挙して既定の拒否が効くことを確かめる。
4. E2E は、ASan・UBSan を使える構成で、借用範囲の直後に不正なバイトを置いた入力を含めて実行する。`next_char` と `validate_utf8` は、全スカラー値と、先頭・2バイト目の全組み合わせで参照実装と照合する。
5. 標準検証（`tests/run_compact.ps1`）、`tests/freestanding/run_matrix.ps1`、文書検査を、Windows と WSL で実行する。

### v0.3 の添字の差分検証

- CLI とライブラリで両出力・3型の `-1`、`-(1)`、`(-1)`、符号付き接尾辞、多重の負号を比較する。診断の文言・位置・件数・順序、終了値、生成 C・ヘッダーの有無を確認する。二重の負号や `-0` は受理する。
- 旧 `t[-1]` の実行試験では負値を変数から渡す。`0 - 1`、長さ以上、空、符号なし最大値の停止と、部分文字列の負の端点の失敗分岐、バイト列範囲の負の端点の診断を区別する。
- 両 OS で `owned-string` の `--through 6.2` に成功した統一前の3群の観測をハッシュで固定する。既存の固定入力と実行器を再利用し、統一後の14,578観測を比較する。`allocator` の `embedded/b8737da87c674c93/main.cyt` の両出力だけが受理から拒否に変わる。ここでも独立に定めた診断全文、終了1、標準出力なし、ヘッダーなしを照合する。残り14,576件は全バイト一致とし、欠落・追加・診断の改変を検出する。元の固定物と許容差は変更しない。

## 実装の順序

0. flow の名前付き定数の不具合と、`for` の更新式での frame の復元（この仕様に依存しない修正）。
1. `str` の順序比較と `Ord`、`str` の走査（借用を使わない）。順序比較だけを使うプログラムを警告厳格でビルドし、未使用の補助関数が出ないことを確かめる。
2. `strview` の型、位置の制限、`Frame` と貸出の検査。`if let` は構文・型検査・flow まで通し、生成は有効にしない。
3. `if let` の生成、`substring`、`validate_utf8` の共有、`SubstrError`。
4. `strview` の各操作の生成、文書、全体の検証。

2で貸出の検査が既存の flow に収まらないと分かった場合は、1だけを残して借用を別仕様に分ける案（C案）を利用者に確認する。
