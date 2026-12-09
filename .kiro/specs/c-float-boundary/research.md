# 調査記録: Cとの浮動小数点数の受け渡し

## 範囲

拡張なので、軽い調査（light discovery）を行った。対象は、既存のC境界の規則、生成Cのpreludeと名前の保護、浮動小数点の生成、検証の仕組み。

## 調べたこと

### 境界の型の規則

- `validate_abi_type`（`src/semantic.rs:3103`）は、`Int`・`CInt`・`Bool`・`Unknown`・`Unit`（戻り値だけ）・`#[repr(C)]` の `Struct` を受け付ける。`Float` は既定の分岐（`:3145`）に落ち、「{kind} function types must be fixed-width integers, C integer types, bool or `#[repr(C)]` structs」で拒否される。
- `#[repr(C)]` のmemberは `validate_repr_c_field`（`:3052`）が判定する。受け付けるのは `Int`・`Bool`・`Unknown`・`#[repr(C)]` の `Struct` で、`CInt` は受け付けない。拒否の文言は `:3076`。
- 外部C関数の参照の引数は `ExternReferenceTarget` の位置で解決する。`&f64` は今は拒否される（`docs/LANGUAGE_SPEC.md:1207`）。この仕様でも拒否のまま（要件3.1）。

### 生成Cの浮動小数点

- `f32`・`f64` は、preludeで常に `typedef float f32;`・`typedef double f64;` と書く（`creserved::TYPEDEFS`、`src/codegen.rs:488`）。
- 生成Cで浮動小数点の値が現れる主な箇所は3つある（4つ目の式の一時変数は「設計レビューの反映」を参照）。
  - 型の綴り。`c_base_type`（`src/codegen.rs:287`）の `Float` の分岐。宣言・引数・戻り値・member・変換・集約の要素は、全てここを通る。
  - リテラル。`emit_float`（`src/codegen/floats.rs:3`）が16進の浮動小数点リテラルを書く。
  - 演算の補助関数。`float_helper`（`src/codegen/floats.rs:37`）が `float`・`double` と直接書く。
- 形式の検査は生成Cにない。形式を確かめているのは、テストの `tests/float/numeric_harness.c:16` だけである。

### 名前の保護

- 普通の名前（`x`・`Point` など）は、生成Cでもそのままの綴りで出る。ただし、標準ヘッダーのマクロ名（`cmacros::is_standard_macro_name`）と一致する名前は、`creserved::is_remapped` がどの位置でも `cytlus_` を付けて改名する。そのため、`FLT_MAX` のような名前をCytlusで使っても、`<float.h>` のマクロとは衝突しない（試作で確かめた）。
- 固定名は、標準ヘッダーのマクロ名（`cmacros::is_standard_macro_name`）と一致すると、内容によらず拒否される。固定名とは、外部C関数と `#[export]` 関数の名前、`#[repr(C)]` structの名前とmemberの名前である。
  - この表は `<float.h>` のマクロ（`FLT_*`・`DBL_*`・`LDBL_*`・`DECIMAL_DIG`・`NAN` など）を含む（`src/cmacros.rs:283` 以降）。
  - 試作で、`extern "C" fn FLT_MAX`・`#[export] fn DBL_MIN`・`#[repr(C)] struct FLT_DIG`・member `NAN` が拒否されることを確かめた。
- `generate` の注記（`src/codegen.rs:478`）は、ヘッダーを内容によって取り込み分けると、拒否する名前の集合が内容に依存すると警告している。`<float.h>` の場合、拒否の表がもともと内容によらず `<float.h>` のマクロを含むので、条件付きで取り込んでもこの問題は起きない。

### 検証の仕組み

- `tests/c_interop/run_acceptance.ps1` は `c-float-boundary` を既知の仕様に持つ。`scenarios/double_scale.cyt` は `// requires: c-float-boundary` で保留になっている。
- `tests/c_scalar_types/run_boundary.ps1`（650行）は、`c_char` の符号の変種と処理系のprobeに強く結び付いている。浮動小数点の往復には要らない部分が多い。
- 浮動小数点の認定（`tests/float`）は、生成Cと補助のハッシュで在庫を固定している。境界の検証をそこへ入れると、認定の在庫が変わる。そのため別の場所に置く。認定の記録はコミットされていない（`tests/float/qualification` は無い）ので、生成Cが変わっても既存の記録は壊れない。
- snapshotの期待値130件のうち、浮動小数点を使う約10件は、`<float.h>` と検査の行が加わって変わる。

## 設計の判断

### 使用の判定を生成の段で行う

- **案A**: 意味解析の結果を走査する（`uses_c_int` と同じ形）。
  - 浮動小数点は、C整数型と違って書ける位置を限っていない。そのため、シグネチャ、型の定義、宣言、リテラル、変換、演算を全て数える必要がある。
  - 1か所でも数え漏らすと、検査なしで出力されてしまう。漏れは利用者からは見えない。
- **案B**: 生成Cに浮動小数点の綴りを書いた時点で、その幅を記録する。
  - 生成点は上の3つだけである。
  - 到達しないコードは生成されないので、到達可能性の判定とも自動で一致する。
- 案Bを採る。検査の行は、本体を生成し終えてから、preludeの直後に差し込む。出力は行の `Vec<String>` で、差し込みの前例がある（`codegen.rs:668-692`）。
- 漏れを防ぐため、テストで照合する。具体的には、生成したCの字句（文字列リテラルを除く）を読み、浮動小数点の綴りの有無と、検査の有無が幅ごとに一致することを、全てのe2eケースで確かめる。

### 検査の形

- `#if`/`#error` を使う。要件4.4はメッセージに型の名前と文書の場所を求めている。負の配列の大きさによる検査（`size_t` で使った形）では、メッセージを書けない。
- `FLT_RADIX` は、規格が `#if` で使えると明記している。仮数の桁と指数の範囲のマクロについては、gcc・clang・MSVCの `<float.h>` が整数リテラルとして定義することを、検証の段で確かめる（全レーンで、検査の通る場合と止まる場合の両方を確かめる）。
- 形式以外の環境は、要件で範囲外とした。対象は `FLT_EVAL_METHOD`・丸めモード・`sizeof` である。

### 止まる場合の検査の作り方

- 処理系に、`<float.h>` を先に取り込んでから `DBL_MANT_DIG` などを定義し直すヘッダーを、強制的に取り込ませる（gcc・clangは `-include`、MSVCは `/FI`）。
- 生成Cの `#include <float.h>` は、インクルードガードのため何もしない。そのため、定義し直した値で検査が評価される。
- 実際に形式の違う処理系（例: AVR向けgccの `-mdouble=32`）は、保証する環境に無い。そのため、この方法で代える。

### 実行テストは専用の小さなランナーにする

- `c_scalar_types` のランナーは、符号の変種とprobeに結び付いている。これを共通化すると、既存の検証を変えることになる。
- 新しいランナーは、レーン（処理系・規格・最適化）、プロファイル、ケースとC側の `vendor.c`、終了コードの判定、止まる場合の検査だけを持つ。処理系の起動とMSVCの引数には、`tests/test_support` の既存の補助を使う。

## 設計レビューの反映（2026-12-07、Gemini Neon）

採ったもの:
- **`main` の二重定義**: hostedのケースに `main` を持たせると、生成Cの `main` と `vendor.c` の `main` がぶつかる。そこで、どのケースも `main` を持たせない。hostedではライブラリとして出力し、両プロファイルとも `vendor.c` の `main` から動かす。
- **照合テストの誤検出**: `#include <float.h>` の `float` や `// Float Helpers` の注記を拾わないように、前処理の行と注記を除いて数える。e2eのケースだけに頼らず、次を使う専用のケースを足す。リテラルだけ、enumのpayload、タプル、配列、スライス、クロージャー、外部C関数の宣言だけ、式の一時変数。
- **差し込みの順序**: 文字列の補助関数の差し替え（`string_start..string_end` の `splice`）は、浮動小数点の検査より後ろの位置で起きる。そのため、浮動小数点の差し込みは文字列の差し替えの後に行う。`<limits.h>` の固定名の守り（`#if defined(..) #error #else`）がある場合、検査は `#else` の内側に入る。この組み合わせのテストを1件置く。
- **記録の手段**: `c_base_type`・`c_declarator`・`c_temp_declarator` のテスト以外の呼び出しは、全て `impl CodeGenerator` の中にある（`codegen.rs`・`closures.rs`・`tagged_unions.rs`）。そこで、記録するメソッドを `CodeGenerator` に置き、自由関数は記録しない純粋な補助として残す（テストが使う）。
- **記録点の追加**: 式の一時変数の宣言（`emit_function_body` の `ExpressionSpill::c_type()`）も `f32`・`f64` を直接書く。これも記録点に入れて、4点とする。
- **止まる場合の交差の検査**:
  - `DBL_MANT_DIG` だけを違えたとき、`f32` だけのプログラムは通ること。逆の場合も確かめる。
  - 両方を違えたとき、浮動小数点を使わないプログラムは通ること。
  - MSVCは `#error`（C1189）を標準出力に出すので、文言は標準出力と標準エラーの両方から探す。
- **MSVCの最適化**: `Get-MsvcC11Arguments` は `/O2` に対応している。そこで、MSVCも O0・O2 を回す。
- **ランナーの自己テスト**: `test_runner.ps1` をCIで実行する。
- **文言**: `validate_abi_type` の既存の文言の末尾「(Unit is allowed only as a return type)」は残す。
- **文書の直す箇所**:
  - 外部C関数の型の対応表（`LANGUAGE_SPEC.md:1120-1127`）と、`#[export]` の型の一覧（`:1293`）に加える。
  - 参照引数の拒否（`:1207`）は、浮動小数点への参照が範囲外のままなので残す。
  - freestandingのヘッダーの記述（`:1495`）は、c-scalar-typesで入った `<stddef.h>`・`<limits.h>` も反映していないので、`<float.h>` と一緒に直す。

採らなかったもの:
- **`FLT_HAS_SUBNORM`・`DBL_HAS_SUBNORM` の検査**: 非正規化数を持たない処理系を止める案。承認済みの要件4.1・4.2の範囲を超えるので、この仕様では見送る。

## 危険と対策

- **検査のマクロが `#if` で使えない処理系**: 全レーンの検証で検出する。見つかった場合は、その場で利用者に相談する。
- **snapshotの差分**: 期待値の更新は、検査を入れるタスクと同じ変更で行う。
- **freestandingの出力**: `<float.h>` は規格のfreestandingヘッダーなので、取り込んでよい。文書の「freestandingの出力は `<stdint.h>` と `<stdbool.h>` だけ」（`docs/LANGUAGE_SPEC.md:1495`）は書き直す。
