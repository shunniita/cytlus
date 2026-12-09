# 調査記録: バッファと文字列のC連携

## 範囲

既存のスライス、`str`、Cの整数型、外部C関数を広げる拡張なので、軽い調査（light discovery）を行った。外部のライブラリは使わない。調べた対象は次のとおり。

- 外部C関数の宣言と呼び出しの生成
- スライスの型付けと生成
- `str` の表現
- 評価順序の計画
- 字句解析と属性の構文
- Cの整数型を書ける位置の規則
- C連携の合格条件の仕組み

行番号は、ブランチ `spec/c-buffers-and-strings` の `2baab998` 時点のもの。

## 調べたこと

### 外部C関数の宣言とシグネチャ

- 仮引数の型は `parameter_type_syntax_with`（`src/semantic.rs:2571`）が位置を決める。ABIを持つ関数でスライスを書くと、`:2601`〜`:2608` で「slice parameters cannot be used at the external C boundary」になる。この拒否は `#[export]` にも同じ文言で効く（`src/semantic/mutable_array_slices.rs:257`、`:261` のテスト）。
- 外部C関数の参照の引数は、整数・Cの整数型・不透明型・`#[repr(C)]` 構造体に限られる（`:2591`〜`:2600`）。`&str` は「references cannot be used at the external C boundary」で拒否される。
- 値の型の検査は `validate_abi_type`（`src/semantic.rs:3174`）にある。受け付けるのは `Int`・`CInt`・`Float`・`Bool`・戻り値の `Unit`・`#[repr(C)]` の構造体と、外部C関数の不透明型。`Str` と `Slice` は既定の文言（`:3220`）で拒否される。
- シグネチャを解決する経路は2つある。通常は `src/semantic.rs:2735` 付近、型引数を持つ宣言があるプログラムでは `src/semantic/generic_types/globals.rs:120`〜`:240` を通る。どちらも `RawSignature.params`（`src/semantic.rs:117`）を1つずつ解決し、`FunctionSignature { params, return_type }`（`:2133`）を作る。
- `RawSignature` は `src/semantic.rs:426` で、AST の仮引数から `collect_params`（`:420`）を通して作られる。どちらの経路もこの一覧を読むので、ここで長さの仮引数を除けば、両経路のシグネチャが同じになる。
- 外部C関数だけが持つ追加の情報には前例がある。`nullable_opaque_returns` は `HashMap<FunctionId, NullableOpaqueReturn>` で、両経路で作られ（`globals.rs:221`）、`SemanticModel`（`src/semantic.rs:613`、`:656`）と `ValidatedProgram::nullable_opaque_return`（`src/validated.rs:690`）を通して生成に渡る。生成側は正規化したIDで引く。
- 同じ名前の外部C関数を別モジュールで宣言すると、`validate_and_merge_fixed_names`（`src/semantic.rs:3339`）が `FunctionSignature` の一致で1つに統合する。長さの仮引数をシグネチャから除くと、長さの型や位置だけが違う宣言も一致してしまう。統合の条件にCの仮引数の並びを加える必要がある。

### 外部C関数の生成

- 生成Cのプロトタイプは `format_signature`（`src/codegen.rs:1031`）が書き、外部C関数には `extern` を付ける（`:827`〜`:830`）。AST の仮引数と `signature.params` を `zip` するので、両者の個数が違うと壊れる。
- 呼び出しの実引数は `src/codegen.rs:2040`〜`:2085` で、`signature.params[index]` を見ながら描く。不透明型の参照の引数だけ `*` を付けて1段読み出す。NULLを返し得る戻り値は `convert_nullable_opaque_result`（`:837`）で包む。
- 関数名は値として使えない。`fn apply(f: fn(i32) -> i32)` に外部C関数 `take` を渡すと「undefined variable `take`」になる（試作で確認。`src/semantic/typing.rs:2044`〜`:2075` は束縛だけを値として解決する）。下ろし方を持つ外部C関数に届く経路は、直接の呼び出しだけである。
- 型の綴りは `c_base_type`（`src/codegen.rs:307`）が書き、浮動小数点の使用を記録する `c_type`（`:431`）を通す。`CInt(Char)` は `char`、`Int{8, unsigned}` はpreludeの `u8`（`uint8_t`）になる。不透明型の `const` は `format_const_declaration`（`:271`）が置き場所を変える。

### スライス

- スライスの記述子は `generate_slice`（`src/codegen.rs:1001`）が `typedef struct { [const] T *data; int64_t len; }` として出す。共有のスライスだけ `const` が付く。
- 実引数のスライスは `type_slice_argument`（`src/semantic/typing.rs:3027`）が型付けし、`ReferenceArgumentKind`（`src/types.rs:128`）の `ArraySlice`・`ForwardedSlice`・`SharedSliceReborrow`・`Subslice` を記録する。部分範囲の元は `SubsliceSource`（`src/types.rs:137`）の `Array` と `Slice`。
- 生成は `render_reference_value`（`src/codegen/sequencing.rs:619`）と `subslice_result`（`src/codegen/subslices.rs:42`）が行う。データのポインターは、配列なら `place.items`、スライスなら `place.data`、部分範囲なら `data + start`（`subslices.rs:64`〜`:71`）。配列の要素数0は拒否される（`src/types.rs` の `ArrayLengthSyntax` の注記）。そのため、配列のmemberはNULLにならない。受け取ったスライスと部分範囲も、元の配列か文字列の非NULLのポインターから計算される。長さ0の部分範囲 `&a[2..2]` は `a.items + 2` を指す。要件1.5に新しい処理は要らない。
- スライスの型は関数の仮引数の参照先でだけ書ける（`src/semantic.rs:3466`）。要素は `TypePosition::ArrayElement` で解決される（`:3475`）。汎用の要素型は拒否される（`fn f<T>(xs: &mut [T])`、`mutable_array_slices.rs` のテスト）。
- スライスの束縛は値として使えず、`for x in xs` もできない（試作で「a slice parameter cannot be used as a value」）。

### `str`

- 表現は `typedef struct cytlus_str { const unsigned char *bytes; i64 len; }`（`src/codegen/strings.rs:30`）。文字列リテラルは `(cytlus_str){ (const unsigned char *)"...", n }`（`:63`〜`:88`）で、Cの文字列リテラルの記憶域を指す。Cの文字列リテラルの配列は末尾にNULを持つので、`bytes[len]` は常に0である。
- 文字列リテラルは `\0` のエスケープを書ける（`src/lexer.rs:292`）。`"a\0b"` は長さ3で、途中に0を含む。要件3.3の停止はこの値で起きる。
- `str` の値を作る式は、文字列リテラルだけである。部分文字列、Cからの受け取り、連結はない。`std` と `bytes` の標準モジュール（`src/stdlib/`）も `str` を作らない。`str` は値のコピーで構造体のフィールド、配列の要素、引数、標準Optionのペイロードへ移るが、記述子をそのまま写すだけである。
- `str` のメンバーは `len` だけで、それ以外は「`str` has no member」（`src/semantic/typing.rs:5300`）。`&` の場所の検査は、文字列のバイトと長さを場所として拒否する（`contains_str_projection`、`:3321`）。
- 文字列の補助関数は `StringHelperNeeds`（`src/codegen/strings.rs:5`、`src/codegen.rs:588`）で必要なものだけを出し、停止の入口の要否（`needs_trap`、`src/codegen.rs:606`）にも足し込む。保持される本体だけを数える `kept_uses` を使う。

### 評価順序

- 呼び出しの実引数は `EvaluationPlan::OrderedValues` で順序を保つ（`src/semantic/evaluation.rs:1147` の `values`）。停止し得る（sensitive）実引数のうち、最後のもの以外を一時変数へ退避する。退避の判定は `ordered_operand_sensitive`（`:324`）。
- 実引数ごとに停止し得るかは、計画の `expression`（`:895`）が返す。多くの式は `intrinsic_sensitive`（`:421`）で種類と計画から決めるが、`ReferenceArgument` は自分の分岐（`:950`）で場所のanchorと部分範囲の計画を作りながら判定し、`intrinsic_sensitive` を通らない。その分岐は部分範囲なら `array`、それ以外は `place` を基底の場所とする。
- 生成側は `render_expression_with`（`src/codegen.rs:1786`）で、まず退避済みの値への置き換えを確かめ（`:1795`〜`:1800`）、次に `OrderedValues` の計画を描く。後置 `?` を含む式は `evaluate_expression`（`src/codegen/propagation.rs:17`）が文として展開し、計画のない部分式は `render_expression_with` に戻す。
- つまり、実引数の式の値の中に検査を含めれば、既存の退避の規則が、後続の実引数より先に検査を行わせる。検査を含む実引数を「停止し得る」と分類するだけでよい。

### Cの整数型の位置

- `TypePosition`（`src/semantic.rs:1941`）の `allows_c_int`（`:1971`）が、`BoundaryParameter`・`BoundaryReturn`・`ExternReferenceTarget`・`LetAnnotation`・`ConversionTarget` でだけ `CInt` を許す。判定は `resolve_named`（`:3643`）にある。汎用の経路は `src/semantic/generic_types.rs:485`・`:639` に同じ判定を持つ。
- 配列の要素は外側の位置によらず `ArrayElement`（`src/semantic.rs:3570`）で解決されるので、`let a: [c_char; 2]` も今は拒否される（試作で確認）。
- 推論で入る経路は値の型で止めている。タプルの要素（`typing.rs:5640`）、型を指定しない配列リテラルの要素（`:5729`）、無名関数の捕捉（`closure_typing.rs:236`）、定数の型（`const_eval.rs:199`）。
- `match` の対象は `check_match_subject`（`src/semantic/tagged_unions.rs:488`）が `CInt` だけを拒否する（`:536`）。配列は `match` の対象にできる（`docs/LANGUAGE_SPEC.md:11`）。`c_char` の配列を許すと、ここで素通りする。
- 配列の `for` は `range_foreach.rs:95`〜`:105` で要素型の束縛を作る。`c_char` の配列を許すと、要素の束縛が通ってしまう。
- 配列どうしの `==` はもともと拒否される（試作で「`==` does not accept `[i32; 2]`」）。
- `uses_c_int`（`src/validated.rs:562`）は、シグネチャと宣言の型に `is_c_int()` を使う。この真偽で `<stddef.h>`・`<limits.h>` の取り込みを決める（`src/codegen.rs:541`）。長さの仮引数をシグネチャから除くと、`size_t` の長さだけを使う外部C関数で `<stddef.h>` が抜ける。

### 字句と構文

- `TokenType::Char(char)`（`src/token.rs:77`）は宣言だけで、どこからも作られない。
- 識別子は `src/lexer.rs:162` で読む。`'` は `UnknownCharacter`（`:178`）になる。今は `b'A'` が識別子 `b` と2つの不明な文字になる（試作で確認）。
- 整数リテラルの接尾辞は字句の段で `ParsedIntegerLiteral.suffix` に入り（`src/numeric.rs:52`）、型付けが接尾辞の型に固定する（`suffixed_integer_literal_type`、`typing.rs:879`）。接尾辞付きの値は文脈の型へ変わらず、`let x: i32 = 65u8;` は「expected `i32`, found `u8`」になる。定数の式、`match` のパターン、範囲のパターンでも使える（試作で `const A: u8 = 65u8;` と `match (y) { 65u8 => 0, 66u8..=70u8 => 1, _ => 2 }` を確認）。
- 属性は宣言の前の `#[...]` だけを読む（`parse_attributed_item`、`src/parser.rs:486`。`parse_attribute`、`:650`）。種類は `export`・`repr(C)`・`move` の3つ（`:43`）。
- 仮引数の一覧は `parse_function_params`（`src/parser.rs:891`）が読む。呼び出し元は関数の見出し（`:784`。通常の関数・`#[export]`・外部C関数・トレイトのメソッドが共有）と無名関数（`:1967`）。外部C関数は `parse_extern_function`（`:739`）から見出しを読む。`Parameter` を作るのは `:935` の1か所だけである。

### C連携の合格条件

- `cia.h` は `unsigned int cia_checksum(const unsigned char *data, size_t len);` と `size_t cia_fill_letters(char *out, size_t len);` を宣言する（`tests/c_interop/library/cia.c:12`、`:21`）。
- `buffer_checksum.cyt` と `buffer_fill_letters.cyt` は、すでに `#[length_of(...)]`・`b'?'`・`[c_char; 6]`・`&data[2..2]` で書かれ、「仮の構文」のコメントを持つ。`// requires: c-scalar-types c-buffers-and-strings` で保留になっている。
- 合格条件のランナーは、gcc・clangで `-pedantic-errors` と4つの `-Werror=...`、MSVCで既存のC11の設定を使う。コンパイラの診断の出力そのものを失敗として扱う（`tests/c_interop/run_acceptance.ps1:172`〜`:178`、`:215`）。生成Cと `cia.c` は別の翻訳単位なので、宣言の型の不一致はこのランナーでは検出されない。
- 専用の実行テストは、`c-scalar-types` と `c-float-boundary` がそれぞれ `tests/<name>/run_boundary.ps1` を持ち、標準検証（`tests/run_compact.ps1:516`〜`:563`）とCI（`.github/workflows/ci.yml:43`〜`:57`、`:368`〜`:383`）で回している。段の並びは `tests/test_output_contract.ps1:721` が固定している。

## 構成の比較

### 外部C関数の呼び出しの下ろし方

| 案 | 内容 | 長所 | 短所 |
|---|---|---|---|
| A. 退避して展開 | 下ろす実引数を必ず一時変数へ退避し、退避と同時に長さを変換して別の一時変数に置く。呼び出しでは `f(t.data, t_len)` と展開する | 外部C関数を直接呼ぶ | 退避の計画（`OperandCapture`）に新しい種類が要る。後置 `?` の経路（`propagation.rs`）にも同じ退避と検査を足す必要があり、経路ごとの漏れが起きやすい |
| B. 中継関数と検査の包み | 実引数の式の値を、検査して同じ値を返す補助関数で包む。呼び出しは外部C関数ごとの `static inline` の中継関数へ向け、中継関数の中で `p.data` と `(size_t)p.len` に展開する | 評価順序は既存の規則に任せられる。各実引数は中継関数への1回の受け渡しで済む。後置 `?` の経路も、式を描く入口で包めば同じになる | 中継関数と検査の補助関数が生成Cに増える |
| C. 呼び出しの前に文で検査 | 呼び出しを含む文の前に検査を出す | 生成Cが読みやすい | 実引数の評価と検査の間に後続の実引数の評価が入り得る。式の中の呼び出し（`if` の条件など）で順序を保てない |

案Bを採る。長さの検査は「その実引数を評価した時点」で起きる必要がある（要件1.7、3.3）。検査を実引数の値の一部にすると、既存の評価順序の計画がそのまま正しい位置に置く。案Aは同じ保証を退避の計画で作り直すことになる。

### 長さの仮引数をシグネチャに含めるか

| 案 | 内容 | 判断 |
|---|---|---|
| A. 含めて印を付ける | `FunctionSignature.params` を宣言の全仮引数とし、長さには印を付ける | 実引数の個数の検査、実引数の型付け、借用の検査、move、生成など、`params[index]` を実引数の番号で引く箇所が全て直しになる |
| B. 除いて別に持つ | `FunctionSignature.params` は呼び出し側が渡す仮引数だけにし、外部C関数のCの仮引数の並びを別の表に持つ | 呼び出し側の規則は変わらない。Cの並びを使うのはプロトタイプ、中継関数、`uses_c_int`、外部C関数の統合だけ |

案Bを採る。`nullable_opaque_returns` と同じ形で表を持つ。

### `str` からの借用の表し方

| 案 | 内容 | 判断 |
|---|---|---|
| A. 構文で `.bytes` を見分ける | 生成側で `X.bytes` の形を特別扱いする | 構造体のフィールド名 `bytes`（`&p.bytes` が配列の借用）と区別できない。採らない |
| B. 型付けが位置を記録 | 型付けが「`str` の場所の `.bytes`」と判定した位置を記録し、借用の種類 `StrBytes` と部分範囲の元 `StrBytes` を加える。借用の経路は `s` の場所として作る | 型で判定するので取り違えがない。借用の重なりは `s` の経路で既存の規則が判定する |

案Bを採る。

### バイトリテラルの表し方

| 案 | 内容 | 判断 |
|---|---|---|
| A. 新しいトークンと式 | `TokenType::Byte` と `Expression::ByteLiteral` を加え、型付け・定数の評価・パターン・生成に分岐を足す | 要件5.5と5.6は「`u8` の整数リテラルと同じ意味」と「暗黙の変換なし」で、接尾辞 `u8` の付いた整数リテラルの振る舞いと同じ。同じ意味を別の経路で作り直すことになる |
| B. 接尾辞 `u8` の整数トークン | 字句解析が `b'A'` を、値65・接尾辞 `u8` の `TokenType::Int` として返す。字面は `b'A'` のまま残す | 式、定数の式、整数のパターン、範囲のパターン、型の固定、生成が全て既存の接尾辞の経路を通る |

案Bを採る。使われていない `TokenType::Char` は削除する。

### `c_char` を書ける位置

| 案 | 内容 | 判断 |
|---|---|---|
| A. `ArrayElement` を許す | 配列の要素の位置で `c_char` を許す | 構造体のフィールドの配列、戻り値の配列、参照の先の配列なども通る。要件6.8に反する |
| B. 外側の位置を引き継ぐ | ローカル変数の型の注釈の中の配列の要素（`LocalArrayElement`）と、スライスの要素（`SliceElement`）という位置を加え、そこでだけ `c_char` を許す | 型の注釈で書ける場所が要件6.1・6.2と一致する。推論で入る経路は既存の値の型による検査で止まる。配列リテラルだけ、`c_char` とその配列を通す |

案Bを採る。

## 合成

- **一般化**: スライスと `str` は、外部C関数の境界で「Cytlusの値を1つ受け取り、Cの引数1つか2つへ展開する」点で同じである。Cの仮引数の並び（`ExternCLayout`）と、実引数ごとの検査の包み（長さの検査、NULの検査）という2つの仕組みで両方を扱う。長さを持たない値の引数は並びの中でそのまま渡す。
- **既存の仕組みの再利用**:
  - 長さの範囲の判定は、`as` の範囲検査の条件式（`src/codegen/casts.rs` の `range_checks`・`c_int_cast_check`）を、新しい入口 `cast_condition` から使う。`i64` から長さの型への `CastPlan` として作る。
  - バイトリテラルは整数リテラルの接尾辞の経路に乗せる。
  - 借用の重なりは、既存の参照の経路と重なりの検査を使う。
  - 停止は既存の停止の入口を使う。
- **削ったもの**:
  - Cの `const char*` を表す新しい型は作らない。`str` の値を検査して同じ `cytlus_str` を返し、中継関数で `(const char *)p.bytes` にする。
  - 長さの一時変数と、退避の新しい種類も作らない。
  - 長さを持たない外部C関数（スライスも `str` もない）には並びの表を作らない。生成も変えない。

## 設計の判断

### 判断: `str` の値は直後に0のバイトを持つという前提

- **背景**: 要件3.2は `s.len` バイトの直後に0が続く領域を渡すことを求める。今の `str` は文字列リテラルからしか作られない。
- **検討した案**:
  1. NULを検査した後に `bytes[len] == 0` も確かめる。前提が崩れたときは範囲外の読み取りになり、検査として意味がない。
  2. 一時領域へ写してNULを付ける。freestandingで割り当てができず、要件7.2に合わない。
  3. 前提を明記し、`str` を作る新しい経路を再検証の条件にする。
- **採用**: 案3。NULの検査の補助関数は `len` バイトだけを読み、0がなければ同じ値を返す。前提「全ての `str` の値は、`len` バイトの直後に0のバイトがある記憶域を指す」を設計と言語仕様に書く。部分文字列、Cから受け取る文字列、所有する文字列など、`str` を作る経路を加える仕様は、この前提を保つか、渡し方を変える必要がある。
- **確認**: 0を含むリテラル、空のリテラル、構造体のフィールドと配列の要素に入れた `str` を、専用の実行テストでC側に渡し、C側で `strlen` と内容を照合する。

### 判断: `u8` の要素を `u8 *` で宣言する

- **背景**: プロトタイプでは要素の型を既存の綴り（`u8` は `uint8_t` のtypedef）で書く。`cia.h` は `const unsigned char *` で宣言している。
- **調べたこと**: glibc、MSVC、mingw-w64 の `<stdint.h>` は、いずれも `uint8_t` を `unsigned char` のtypedefとして定義する。`int8_t` も `signed char` になる。保証する5つの環境では、`const u8 *` と `const unsigned char *` は同じ型である。
- **確認**: 専用の実行テストで、生成Cに独立に書いたCの宣言（`const unsigned char *`・`char *`・`const char *`・`size_t`）を強制的に取り込んでコンパイルする。型が合わなければ宣言の不一致でコンパイルが止まる（`c-scalar-types` の `declarations.h` と同じ方法）。

## 危険と対策

- 検査の包みが描画の経路によって付かない、または2回付く。描く入口を `render_expression_with`（置き換えの判定の後）と `evaluate_expression`（後置 `?` の計画がある式）の2つに限り、同じ関数を呼ぶ。生成Cの検査の呼び出しの数と、後置 `?` を含む実引数の順序を実行テストで確かめる。
- 長さを除いたシグネチャで、外部C関数の統合が別のCの並びを同一とみなす。統合の条件にCの並びの一致を加え、Rustのテストで、長さの型か位置だけが違う2つの宣言が競合として報告されることを確かめる。
- `size_t` の長さが `uses_c_int` に数えられず、`<stddef.h>` が抜ける。Cの並びの長さの型と、スライスの要素の型を数える。Rustのテストで、`size_t` が長さにだけ現れるプログラムの生成Cに `<stddef.h>` があることを確かめる。
- `c_char` の配列を許したことで、`match` と `for` の拒否が抜ける。`check_match_subject` と配列の `for` の束縛で、型がCの整数型を含むかを見る。
- 文書の検査（`tests/*/docs.py`）は標準検証に入っていない。言語仕様の外部C関数のスライスの拒否などの文言を変えるので、全ての文書の検査を回す。

## 独立レビューの反映（2026-12-08）

Gemini Neon（NO-GO）と新しい文脈のClaude（GO、指摘つき）の設計レビューを、コードで確かめて反映した。

- **後置 `?` などの計画と `&s.bytes`**: `src/semantic/evaluation/propagation.rs` の `plans()`（`:88`〜`:96`）は `MemberAccess` を独立の計画の対象にし、`:564`〜`:575` は `ReferenceArgument` の基底に `array`・`place` をそのまま使う。`s.bytes` が基底のまま残るので、この計画でも `byte_views` の記録で `s` に読み替える。生成の `evaluate_subslice`（`src/codegen/subslices.rs:78`）も `str` の基底を扱う。
- **検査の記録を引く入口**: `ValidatedProgram::body_at`（`src/validated.rs:351`）は `source_function_at` でトップレベルの具体関数の本体しか引けない。無名関数の本体と汎用関数の実体の記録を取りこぼすので、記録は本体の `SemanticModel` に置き、生成は `self.body()`（`src/codegen.rs:897`）から引く。
- **汎用の経路**: `src/semantic/generic_types.rs` の `bind` は、スライスの要素（`:496`）と配列の要素（`:563`）を `ArrayElement` に固定している。型引数を持つ宣言があるプログラムでは、ローカル変数の注釈もこの経路で解決される（`uses.rs:221`）。同じ位置の規則をここにも入れる。外部C関数の型の使用の収集（`uses.rs:174`〜`:189`、`:300`）は全ての仮引数の型を解決するので、長さの仮引数を飛ばす。
- **`.bytes` の型付けの回数**: `object` を判定のために型付けし、そのあと `reference_place` に場所全体を渡すと、場所が2回型付けされ、評価の候補の重複で計画の構築が止まる（`evaluation.rs:572` の `unique_at`）。`type_member_access` を、`object` の型付けと、型が分かった後のメンバーの型付けに分ける。`reference_place` には `typed` で型を渡す（`check_iterator_receiver`、`typing.rs:3235` の前例）。
- **診断の順序**: 実引数の型付け（`typing.rs:2953`〜`:2970`）は、仮引数とのアクセスの不一致と参照でない仮引数を、`type_slice_argument` より先に報告する。要件4.7・4.8の文言を出すため、`.bytes` の判定をこの `match` の前に置く。`const S: str` の `S` は識別子なので `assignment_place` では場所に見え、`reference_place` の `reject_place` が定数の借用の一般の診断を出す。要件4.8の判定で定数も扱う。
- **範囲検査の条件式**: `src/codegen/casts.rs` に `cast_check` という関数はない（`c-scalar-types` の設計の名前で、実装は非公開の `range_checks`（`:15`）と `c_int_cast_check`（`:75`））。両者を選んで条件式を返す `cast_condition` を加える。
- **包みの括弧**: `render_ordered_values` と `subslice_result` は `CExprForm::Comma` を返す。包む前に `AssignmentValue` の文脈に通し、補助関数の引数の中で括弧に入れる。
- **中継関数の名前**: `cytlus_call_spills_u64` などの一時名（`src/cnames.rs:224`）が `cytlus_call_` を使っているので、接頭辞を `cytlus_extern_` にし、名前の登録を通す。中継関数はプロトタイプを出す外部C関数（`src/codegen.rs:813`〜`:819`、正規化したIDで `keeps_extern`）に限り、記録と並びは正規化したIDを鍵にする。
- **補助関数の位置**: 長さの検査の補助関数は記述子の値を受け取って返すので、スライスのtypedefより後に置く必要がある。停止の入口の直後の補助関数の節ではなく、中継関数と同じ位置に置く。
- **配列リテラルの検査**（`typing.rs:5729`）: 期待する配列型がない分岐にだけあり、この分岐は最後に必ず注釈のない配列リテラルとして拒否する（`:5737`）。変更しない（コミット `c3dc4d38`）。
- **常に動く評価の検証（2回目のレビュー）**: `plan_evaluation` は毎回 `validate_blocks`（`evaluation.rs:290`、`:2347`）を呼ぶ。退避すべき実引数は `intrinsic_sensitive_spans`（`:2651`）から計算され、`:2022` で実際の計画と比べられる。`ReferenceArgument` の計画の検証（`validate_reference_completeness`、`:2236`〜`:2280`）は `reference_plan_input`（`:2656`）の場所から `place_path` とanchorを作って比べる。検査の分類を `intrinsic_sensitive` にも入れ、`reference_plan_input` でも `byte_views` を読み替える。
- **`StrBytes` の1回だけの評価（2回目のレビュー）**: `render_reference_value` の `SharedSliceReborrow`（`src/codegen/sequencing.rs:630`）は場所の式を `.data` と `.len` で2回書く。識別子だけなので問題ないが、`str` の場所は添字を含み得る。後置 `?` の `Unary` の分岐（`src/codegen/propagation.rs:756`〜`:784`）は、退避されない後続の項を含む添字の式（`evaluation/propagation.rs:383`）を渡す。場所の式を1回だけ書く補助関数 `cytlus_str_bytes` を使う。
- **ほかの常時の検査の確認**: `validate_ordered_values`（`evaluation.rs:2681`）はスライスの借用の種類を `Address` 以外として扱うだけで、`StrBytes` も通る。`assert_value_type` は `Str` を受け付けるので、部分範囲の基底の一時変数（`Str`）も通る。生成の `PlanLedger`（`codegen/sequencing.rs:33`）は記録した計画の描画漏れを検査するが、`StrBytes` は既存の `ReferencePlace`・`Subslice` の計画をそのまま描く。宣言の仮引数とシグネチャを `zip` する箇所（`semantic.rs:1144`、`moves/flow.rs:423`・`:2250`・`:2662`・`:2874`、`generic_types/globals.rs:590`、`readonly_array_slices.rs:83`）は `RawSignature.params` か呼び出しの実引数と組むので、長さを除いた一覧どうしで揃う。AST の全仮引数と組むのは `codegen.rs:1035` の `format_signature` だけで、下ろし方を持つ外部C関数は `extern_calls` に任せる。`cnames.rs`（`:1998`、`:2089`、`:2359`、`:2448`）は外部C関数の全仮引数の名前を登録するので、長さの仮引数の名前もプロトタイプで使える。中継関数の仮引数には、呼び出し側の仮引数の登録済みの名前を使う。
- **テストの不足**: 要件6.4・6.5・6.6の要素の経路、4.2の定数の範囲、4.8の定数、`defer`・無名関数・汎用関数・NULLを返し得る戻り値・統合との組み合わせを、テストの方針に加えた。

## 参照

- `.kiro/specs/c-buffers-and-strings/requirements.md`、`workflow-delegation.md`
- `.kiro/specs/c-scalar-types/design.md`（Cの整数型の位置、`declarations.h` の方法）
- `.kiro/specs/opaque-handles/design.md`（外部C関数だけの追加情報と呼び出しの変換）
- `.kiro/specs/c-float-boundary/design.md`（専用の実行テストと標準検証の段）
- `docs/C_INTEROP_ACCEPTANCE.md`、`tests/c_interop/library/cia.h`
