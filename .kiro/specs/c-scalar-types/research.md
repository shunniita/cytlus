# 調査記録: c-scalar-types

## 調査の範囲

既存の機能を広げる仕様なので、`kiro-spec-design` の design-discovery-light に従い、統合点と既存の型・変換・生成Cの慣例を調べた。調査はソースを読むだけで、ビルドと試作はしていない。行番号は2026-12-06の `spec/c-scalar-types`（438907b3）のもの。

## 調べたこと

### 型の表現

- `ResolvedType::Int { width, signed }`（`src/types.rs:180`）は幅を固定で持つ。Cの整数型の幅は生成Cをコンパイルする処理系が決めるので、この形には入らない。
- `Int` に印を足す案は採らない。`Int { width, signed }` に一致する分岐（`typing.rs:436, 709, 892, 1036` など）と `is_integer()` が、Cの整数型を黙って受け付けてしまう。演算、比較、リテラルの推論、定数、配列長、範囲パターンが、すべて通ってしまう。
- 新しい列挙子 `ResolvedType::CInt(CIntKind)` なら、既定で拒否される。根拠は次の3つ。
  - `is_integer()`・`is_numeric()` が偽になる。
  - 網羅的な `match`（`c_base_type`・`display_type_with`・`object_size_lower_bound`）が、コンパイルの時点で分岐の追加を求める。
  - 許可の一覧で判定する検査（`validate_abi_type`・`check_match_subject`・`validate_repr_c_field`）は、`_` の分岐で拒否する。
- 既定で受け付ける `_` の分岐は、`moves.rs:358` `type_is_valid` と `contains_move` などで、Cの整数型をcopyの値として扱う。これは望む動作。
- `CastPlan::requires_range_check`（`types.rs:254`）と、`integer_name`・`integer_bits`・`integer_is_signed` は、`Int` 以外で止まる（panic）。変換の生成を分けてから使う。

### 書ける場所

- 型の名前は `resolve_named`（`semantic.rs:3447`）で解決する。最初に `primitive_type`（`3491`）を見る。
- 位置ごとの拒否には `TypePosition`（`1857`）を使う。`Unit` の拒否（`requires_a_value`）と、参照の拒否（`3287`、`3311`）が前例。
- `Parameter` と `ReturnType` は、外部関数・公開関数・通常の関数で共通に使われている。位置だけでは区別できない。`parameter_type_syntax_with`（`2419`）は `abi` を知っている。
- ジェネリクスの宣言は、`generic_types.rs:630` の別の解決を通る。trait のメソッドも `traits.rs:842/848` で別に解決する。
- 型注釈を書かずに入る経路が残る。たとえば `let t = (f(), 1);`、`[f(), f()]`、`Some(f())`、`fn id<T>(x: T)` への推論。どれも型の構文を通らないので、位置の検査では止まらない。
- `is_reserved_type_name` は `Unit`・`str` だけを予約する。この関数は変数の宣言（`scopes.rs:385`）でも使われる。ここに12の名前を足すと、`size_t` という変数まで書けなくなり、要件1.2の範囲を超える。
- `#[repr(C)] struct size_t` は、C名の安全規則ですでに拒否されている（`tests/repr_c_structs.rs:361`）。通常のstructは確かめていない。

### 変換

- `as` の型付けは `type_cast`（`typing.rs:1002`）で行う。演算対象は期待型なしで型付けされるので、`-1` は `i32` のリテラルになる。
- 定数の評価 `eval_integer_const`（`typing.rs:40`）は、リテラルと単項マイナスの連なりだけを扱う。`(-2147483647 - 1)` は定数として畳まず、実行時の変換になる。
- 範囲の検査 `range_checks`（`codegen/casts.rs:15`）は、生成の時点で幅が分かることを前提にしている。境界を10進数で書き、変換元の型で比べる。

### 生成C

- 値と引数の型は `c_base_type`（`codegen.rs:287`）が書く。参照の引数は、`&T` を `const T *`、`&mut T` を `T *` にする（`format_signature`、`936`）。
- prelude のヘッダーは `creserved::HEADERS`（`creserved.rs:1521`）で、`<stdint.h>`・`<stdbool.h>`・`<stdio.h>`（hostedのみ）・`<stdlib.h>`（hostedのみ）の4つ。プログラムの中身によらず同じものを出す（`codegen.rs:476` のコメント）。
- `size_t` は、hostedでは `<stdio.h>`・`<stdlib.h>` が定義する。freestandingでは定義されない。
- `<limits.h>` は、hostedのときだけ、名前の保護（`LimitsNamePolicy`、`src/entry_point.rs:100`）と一緒に出す。出すのは `i32` を返す入口のときと、hostedのライブラリでも固定名のガードが要るとき（`src/codegen/entry_point.rs:7`）。freestandingではこの保護が働かない。

### テストの基盤

- 拒否の検査は、Rustの統合テストで書く（前例: `tests/extern_scalar_references.rs`）。
- Cと組み合わせて実行する検査には、2つの前例がある。
  - `tests/extern_scalar_references/run_abi.py`: Pythonで書かれ、CIだけで動く。
  - `tests/c_interop/run_acceptance.ps1`: 標準検証とCIの両方で動き、MSVCにも対応する。MSVCの補助は `tests/test_support/MsvcEnvironment.psm1` で共有されている。
- E2Eの警告で失敗扱いになるのは、`-Werror=implicit-function-declaration`・`unused-function`・`parentheses`・`unused-label` だけ。型の範囲の警告（`-Wtype-limits`）は失敗にならない。

## 判断

### 型は `ResolvedType::CInt(CIntKind)` として別の列挙子にする

既定で拒否される側に倒れるため（上の「型の表現」）。

### 範囲は `<limits.h>` の値を使う

最初の版（0a64e1a7）では、`<limits.h>` を使わず、型から定数式で範囲を求めた。たとえば符号ありの型の最大値は `(K)((U)-1 >> 1)` とした。独立レビューで、これはC99〜C17が許す値に使わないbit（padding bit）や、2の補数でない表現で誤ると指摘された。そこで、処理系が与える `<limits.h>` の値と、`<stdint.h>` の `SIZE_MAX` を使う形に改めた。

`<limits.h>` は、hostedの入口と同じく、必要なときだけ名前の保護（`LimitsNamePolicy`）と一緒に出す。Cの整数型を使うプログラムでは、この保護をプロファイルによらず働かせる。

### 比較は最大幅の整数型で行う

変換元の符号が処理系で決まる型（`c_char`）があるので、既存の「変換元の型で比べる」証明は使えない。比べる前に、`intmax_t` または `uintmax_t` へ広げる。

標準の整数型の値は、すべて `intmax_t`・`uintmax_t` で表せる。ただし、C23は `size_t` が拡張整数型である余地を残している。そこで、`SIZE_MAX <= UINTMAX_MAX` を生成Cのコンパイル時に確かめる1行を出す。C99の構成もあるので、`_Static_assert` ではなく、負の長さの配列の型を作る形にする。

### `<stddef.h>` はCの整数型を使うプログラムに限って出す

最初の版では、preludeを中身によらず同じにする慣例に従い、`<stddef.h>` を常に出すとした。独立レビューで、`<stddef.h>` は関数形式のマクロ `offsetof` と、C23 の `unreachable` も定義すると指摘された。常に出すと、今は通る既存のプログラム（たとえばこれらの名前の関数）が壊れる。

`<limits.h>` と同じく、Cの整数型を使うプログラムに限って出す形に改めた。固定名（外部関数・公開関数の名前）の衝突は、そのときだけ診断する。固定名でない名前の改名は、常に行っても意味が変わらないので、条件を付けない。これで、既存のプログラムの生成Cとsnapshotは、改名の対象となる名前を使っていない限り変わらない。

### 定数の拒否は「負の値を符号なしの型へ」だけにする

規格は型の幅の上限を定めていない。そのため、値が大きいことだけを理由に、どの処理系でも収まらないとは言えない。どの処理系でも収まらないと言えるのは、負の定数を符号なしのCの整数型（`c_char` を除く）へ変換する場合だけである。それ以外の定数は受け付け、実行時に検査する（要件5.6）。

### 型注釈のない経路もふさぐ

要件4.2は書いた場所を挙げているが、背景には「Cとやりとりする場所にだけ使う」とある。そこで、推論で集約やジェネリクスに入る経路も、同じ診断で拒否する。型の構文の位置の検査とは別に、値の型に `CInt` を含むかを見る検査を置く。

### 名前の予約は型の宣言に限る

`is_reserved_type_name` には足さず、struct・enum・型の別名を宣言する箇所でだけ12の名前を拒否する。`c_int` という名前の変数や関数は、今までどおり書ける。

## 設計の独立レビュー（2026-12-06）

0a64e1a7 の設計を、Codexが読み取り専用で独立にレビューした。判定は NEEDS_FIX で、指摘はブロッカー4件、重要6件、軽微1件。原文は `C:/build/.claude/projects/C--Users-local-user-Documents-GitFiles-newlang-to-C/dcf73cd1-138d-48d5-9c2e-7ca1d04821d3/tool-results/b8b44tzhr.txt`。

ブロッカーのうち2件は、ソースで確かめた。

- ジェネリクスがあると、全ての関数のシグネチャが `generic_types/uses.rs` の経路を通り、ABIが渡らない（`uses.rs:149`）。
- `needs_trap` は、全ての変換に `range_checks` を呼ぶ（`codegen.rs:565`）。

全件を設計に反映した。主な変更は次のとおり。

- シグネチャの位置を、宣言のABIから決める1つの関数を、両方の経路で使う。
- 変換の検査の要否を `CastPlan::needs_check()` の1か所で判定する。`c_int as c_int` は検査しない。
- 範囲を `<limits.h>` の値で求め、`SIZE_MAX <= UINTMAX_MAX` を生成Cで確かめる。
- `<stddef.h>`・`<limits.h>` を、Cの整数型を使うプログラムに限って出す。名前の保護と、引数・ローカル変数の `size_t` の改名を加える。
- 定数に、名前で参照した評価済みの整数の定数を含める。
- クロージャーの捕捉を拒否する。構築子の名前に専用の位置を設ける。
- 名前の予約を、型を導入する宣言（型引数を含む）に限る。
- 実行テストに、強制的に取り込む独立のC宣言による型の照合、`probe.c` による実際の範囲の取得、`c_char` の両方の符号、trapの種類の判別、`&T` の読み取りを加える。
- 標準検証の段の契約のテスト（`tests/test_output_contract.ps1`）を、同じ変更で更新する。

Codexは、最初の版の範囲の式324組と12型の境界を、Windows の GCC 16.2・Clang 23.1、C99〜C23、`-O0`・`-O2`、`char` の両方の符号で構文検査し、全て通ることを確かめた。MSVC・Linux と、生成Cの実行は確かめていない。

## タスク計画のレビュー（2026-12-06）

タスク計画の健全性を、独立のサブエージェント（independent）で2回レビューした。

- 1回目は NEEDS_FIXES（9件）。主な指摘は、変換の生成より前のタスクで `as` を使うプログラムの受け付けを完了の条件にしていたこと。そのほか、大きすぎるタスクの分割、ケースの記録の書式の未定義があった。
- 2回目も NEEDS_FIXES（3件）。指摘は、位置を列挙する許可の判定を2.1へ移すこと、生成Cのコンパイルの確認を4.1からにすること、freestandingでの名前の保護を確かめるテストにすること。

kiroの手順では2回目で止めるので、3件を下書きに反映したうえで、利用者に判断を求めた。利用者は「十分なら確定」とし、Claudeが確定と判断した。根拠は次の2つ。

- 2回目の指摘は1回目の直しで生じた順番の細部で、設計との食い違いはない。
- 残る見落としの類いは、実装時の `cargo build` と各タスクの独立レビューで拾える。

3件の反映は再レビューしていない。

## 文書とコードの食い違い

- 要件7.1から7.3は、テストを「標準検証で」実行すると定めている。前例の `tests/extern_scalar_references/run_*.py` は、標準検証（`run_compact.ps1`）に入っておらず、CIだけで動いている。この仕様では、前例に倣わずに標準検証の段として加える。

## 参照したスキル

`kiro-spec-design` の design-principles、design-discovery-light、design-review-gate と design テンプレートに従った。コードの調査は `kiro-researcher` へ2件に分けて委ねた。
