# 設計: Cとの浮動小数点数の受け渡し

## Overview

**Purpose**: `float`・`double` を使うCの関数とstructを、C側にラッパーを書かずに、Cytlusの宣言だけで使えるようにする。

**Users**: Cライブラリを呼ぶCytlusの開発者と、`#[export]` 関数をCから呼ぶ開発者。

**Impact**:
- C境界と `#[repr(C)]` のmemberで、`f32`・`f64` が使えるようになる。
- `f32`・`f64` を使うプログラムの生成Cは、`<float.h>` を取り込み、使う幅ごとに形式の検査を持つ。
- 浮動小数点数を使わないプログラムの生成Cは変わらない。

### Goals

- `extern "C" fn`・`#[export]` の引数と戻り値、`#[repr(C)]` のmemberで、`f32`・`f64` を受け付ける（要件1、2）。
- 範囲外の使い方は拒否し続け、診断の文言を実態に合わせる（要件3）。
- 使う幅ごとに、生成Cに形式の検査を入れる（要件4）。
- 合格シナリオ `double_scale` を必須にする（要件5）。
- 保証する全ての処理系とプロファイルで、往復と検査を確かめる（要件6）。
- 文書を書く（要件7）。

### Non-Goals

- `long double`、浮動小数点数への参照とスライスのC境界での受け渡し、NaNのビット列の保持。
- 形式以外の浮動小数点の環境の検査（`FLT_EVAL_METHOD`・丸めモード）。演算ごとの丸めとFMAの抑止は、今の生成（`volatile` を使う補助関数）がすでに担っている。
- Cの整数型の `#[repr(C)]` member、コールバック、生成するCヘッダー。

## Boundary Commitments

### This Spec Owns

- `validate_abi_type` と `validate_repr_c_field` での `f32`・`f64` の受け付けと、両者の診断の文言。
- 生成Cでの浮動小数点の幅の使用の記録と、`<float.h>` の取り込み、幅ごとの形式の検査の出力。
- 浮動小数点の往復と形式の検査を確かめる実行のテスト（`tests/c_float_boundary/`）と、その標準検証・CIへの組み込み。
- 合格シナリオ `double_scale` の切り替えと、言語仕様の文書の該当節。

### Out of Boundary

- 浮動小数点の演算・リテラル・比較の生成と、その意味。今の出力の形を変えない。変わるのは、preludeに検査の行が加わることだけ。
- 固定名の予約の規則（`cmacros`・`creserved`）。`<float.h>` のマクロを、内容によらずすでに拒否しているので変えない。
- 浮動小数点の認定（`tests/float`）の在庫と記録。
- 合格用Cライブラリ（`tests/c_interop/library/`）。`cia_scale` はすでにある。

### Allowed Dependencies

- `c_base_type`（`c_declarator`・`c_temp_declarator` を含む）、`emit_float`、`float_helper`、`ExpressionSpill::c_type` の4つの生成点。
- 出力の行への差し込み（`CodeGenerator.output` の `splice`。前例は `codegen.rs:668-692`）。
- `creserved::HEADERS` の `freestanding` の区別と、`TargetProfile`。
- テストの補助（`tests/test_support/CapturedCommand.psm1`、MSVCの引数の補助）。

### Revalidation Triggers

- 生成Cに浮動小数点の綴りを書く箇所を増やした場合は、使用の記録の漏れを照合テストで確かめ直す。
- 検査の内容や `#error` の文言を変えた場合は、文書の案内と止まる場合のテストを確かめ直す。
- C境界で受け付ける型の変更は、`c-callbacks`（引数と戻り値）と `export-headers`（ヘッダーでの綴り）に影響する。

## Architecture

### Existing Architecture Analysis

- 境界の型は `src/semantic.rs` の `validate_abi_type` が、`#[repr(C)]` のmemberは `validate_repr_c_field` が判定する。どちらも、許す型を列挙し、それ以外を診断にしている。
- 生成Cは、`CodeGenerator::generate`（`src/codegen.rs:477`）で次の順に書く。行は `Vec<String>` に積む。
  1. ヘッダー
  2. 入口の前置き（`<stddef.h>`・`<limits.h>`）
  3. 型の別名
  4. 補助関数
  5. 本体
- 詳細と行番号は `research.md` に書いた。

### 処理の流れ

```mermaid
flowchart LR
  D[宣言] --> V[validate_abi_type / validate_repr_c_field]
  V -->|f32・f64を受け付ける| G[生成]
  G --> B[c_base_type]
  G --> L[emit_float]
  G --> H[float_helper]
  G --> X[式の一時変数の宣言]
  B --> U[FloatUse に幅を記録]
  L --> U
  H --> U
  X --> U
  U -->|本体の生成と文字列の差し替えの後| I[preludeの直後へ差し込む<br/>#include &lt;float.h&gt; と幅ごとの #if/#error]
```

**Architecture Integration**:

- 境界の受け付けは、既存の列挙に `Float` を1つ足すだけで済む。
- 使用の判定は、意味解析の走査ではなく、生成の段で行う。浮動小数点は書ける位置を限っていないので、意味解析で数えると漏れやすい。到達しないコードはもともと生成されないので、到達可能性の判定とも自動で一致する（`research.md` の「使用の判定を生成の段で行う」）。
- 設計レビュー（Gemini Neon、2026-12-07）の指摘の採否は、`research.md` の「設計レビューの反映」に記録した。

## File Structure Plan

### New Files

```
tests/
├── c_float_boundary.rs            # 受け付け・拒否・診断・生成Cの検査の行・照合のRustテスト
└── c_float_boundary/
    ├── run_boundary.ps1           # 実行テストのランナー（レーン・プロファイル・判定・log）
    ├── test_runner.ps1            # ランナーの自己テスト（判定と集計）
    ├── vendor.h / vendor.c        # 特別な値のビット列の照合と、往復の相手のC側、両プロファイルのdriverのmain
    ├── bad_float_format.h         # 形式を違えて見せる強制取り込みのヘッダー（止まる場合の検査）
    └── cases/*.cyt                # extern・export・#[repr(C)] member の往復のケース
```

### Modified Files

- `src/semantic.rs`:
  - `validate_abi_type` で `ResolvedType::Float(_)` を受け付け、既定の分岐の文言を「fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)」にする。
  - `validate_repr_c_field` で `ResolvedType::Float(_)` を受け付け、文言を「fixed-width integers, f32, f64, bool or `#[repr(C)]` structs」にする。
- `src/codegen.rs`:
  - `CodeGenerator` に、使った幅を記録する `FloatUse` を持たせる。
  - 型の綴りを書くメソッド（`self.c_type`・`self.c_decl`・`self.c_temp_decl`）を置き、幅を記録する。中身は今の自由関数 `c_base_type`・`c_declarator`・`c_temp_declarator` で、自由関数は記録しない純粋な補助としてテストのために残す。
  - `emit_function_body` の式の一時変数の宣言で、`ExpressionSpill::F32`・`F64` の幅を記録する。
  - `generate` では、preludeの直後の行の位置を覚えておく。本体の生成と、文字列の補助関数の差し替え（`string_start..string_end`）の後に、使った幅があれば、その位置に `#include <float.h>` と幅ごとの検査を差し込む。順序を逆にすると、文字列の差し替えの範囲がずれる。
- `src/codegen/floats.rs`:
  - `emit_float`・`float_helper` の呼び出し側で幅を記録する。
  - 検査の行を作る関数 `float_format_check(width) -> [&str; 3]` を置く。
- `src/codegen/closures.rs`・`src/codegen/tagged_unions.rs`: 自由関数の呼び出しを、記録するメソッドに置き換える。
- `tests/snapshot/expected/*.c`: 浮動小数点を使う約10件の期待値を更新する。
- `tests/extern_c_functions.rs`・`tests/c_export_functions.rs`・`tests/repr_c_structs.rs`: 今は浮動小数点の拒否を確かめているテストを、受け付けを確かめるものに直す。診断の文言の変更も反映する。
- `tests/c_interop/completed-specs.txt`、`docs/C_INTEROP_ACCEPTANCE.md`: `c-float-boundary` を完了とし、`double_scale` を必須にする。
- `tests/run_compact.ps1`、`tests/test_output_contract.ps1`、`.github/workflows/ci.yml`: `c-float-boundary`・`msvc-c-float-boundary` の段を加える。CIでは `tests/c_float_boundary/test_runner.ps1` も実行する。
- `docs/LANGUAGE_SPEC.md`:
  - 外部C関数の型の対応表（1120行付近）と `#[export]` の型の一覧（1293行付近）に `f32`・`f64` を加える。
  - 浮動小数点を未対応・エラーと書いた箇所（1139・2869・2951行付近）を直す。参照引数の拒否（1207行付近）は、浮動小数点への参照が範囲外のままなので残す。
  - freestandingの出力のヘッダーの記述（1495行付近）を、`<stddef.h>`・`<limits.h>`・`<float.h>` を使う場合に取り込むことを含めて直す。
  - 形式の検査の節（固定のアンカー `c-float-format`）を加える。

## Requirements Traceability

| 要件 | 内容 | 担う部分 |
|---|---|---|
| 1.1, 1.2 | 外部C関数・`#[export]` の引数と戻り値 | `validate_abi_type`、`c_base_type`（`float`・`double` は `f32`・`f64` の別名なので、綴りは今のままでよい） |
| 1.3, 1.4 | 値とNaNの往復 | 変換を挟まずにそのまま渡す。`tests/c_float_boundary` で確かめる |
| 1.5 | 幅の違いの拒否 | 既存の型検査（`f32` と `f64` は別の型で、暗黙の変換は無い）。Rustテストで確かめる |
| 2.1, 2.2 | `#[repr(C)]` のmember | `validate_repr_c_field`。structの定義は既存の生成のままで、memberは宣言の順に並ぶ |
| 2.3 | Cの整数型は拒否のまま | `validate_repr_c_field` の `CInt` の扱いを変えない |
| 3.1 | 参照の拒否 | `ExternReferenceTarget` の規則を変えない |
| 3.2 | 文言 | `validate_abi_type`・`validate_repr_c_field` の文言 |
| 3.3 | `long double` | 型を足さない。Rustテストで、名前が型として解決されないことを確かめる |
| 4.1, 4.2 | 幅ごとの検査の内容 | `float_format_check` |
| 4.3 | どこで使っても検査する | `FloatUse` を4つの生成点で記録する。全e2eケースと専用のケースの照合テストで確かめる |
| 4.4 | 止まったときのメッセージ | `#error` の文言（型の名前と `docs/LANGUAGE_SPEC.md#c-float-format`） |
| 4.5 | 使わなければ変えない | 記録が空なら何も差し込まない。浮動小数点を使わないsnapshotが変わらないことで確かめる |
| 4.6 | 両プロファイル | 差し込みはプロファイルによらない。`<float.h>` はfreestandingヘッダー |
| 5.1, 5.2 | 合格シナリオ | `completed-specs.txt` と `C_INTEROP_ACCEPTANCE.md` を同じ変更で更新する |
| 6.1, 6.2 | 処理系とプロファイルでの往復 | `tests/c_float_boundary/run_boundary.ps1` |
| 6.3 | 止まる場合の検査 | `bad_float_format.h` を強制的に取り込む |
| 6.4 | 標準検証とCI | `run_compact.ps1` と `ci.yml` |
| 7.1–7.3 | 文書 | `docs/LANGUAGE_SPEC.md` |

## Components and Interfaces

### 境界の受け付け（`src/semantic.rs`）

- `validate_abi_type`: `ResolvedType::Float(_)` を、引数でも戻り値でも受け付ける（`return`）。参照の位置は、これまでどおり `ExternReferenceTarget` の規則で先に拒否される。
- `validate_repr_c_field`: `accepted` に `ResolvedType::Float(_)` を加える。

### FloatUse（`src/codegen.rs`）

```rust
#[derive(Default, Clone, Copy)]
struct FloatUse { f32: bool, f64: bool }
```

- `CodeGenerator` が `std::cell::Cell<FloatUse>` として持つ。`&self` の経路からも記録できるようにするためで、前例は `match_string_eq_used: Cell<bool>`。
- 記録するのは、次の4つの生成点である。
  - 型の綴り: `CodeGenerator` のメソッド `c_type`・`c_decl`・`c_temp_decl`。テスト以外の呼び出しは全て `impl CodeGenerator` の中にあるので、自由関数の呼び出しをこのメソッドに置き換える。
  - `emit_float`
  - `float_helper`
  - 式の一時変数の宣言（`ExpressionSpill::F32`・`F64`）
- 記録の漏れは、照合テスト（Testing Strategy）で検出する。

### 検査の行（`src/codegen/floats.rs`）

```c
#include <float.h>
#if FLT_RADIX != 2 || FLT_MANT_DIG != 24 || FLT_MIN_EXP != -125 || FLT_MAX_EXP != 128
#error "Cytlus f32 requires C float to be IEEE 754 binary32; see docs/LANGUAGE_SPEC.md#c-float-format"
#endif
#if FLT_RADIX != 2 || DBL_MANT_DIG != 53 || DBL_MIN_EXP != -1021 || DBL_MAX_EXP != 1024
#error "Cytlus f64 requires C double to be IEEE 754 binary64; see docs/LANGUAGE_SPEC.md#c-float-format"
#endif
```

- `#include <float.h>` は、使った幅が1つ以上あるときに1回だけ出す。`#if` のブロックは、使った幅ごとに出す。
- 差し込む位置は、ヘッダーと入口の前置きの後、型の別名の前とする。`<limits.h>` の固定名の守り（`#if defined(..) #error #else`）がある場合は、その `#else` の内側に入る。守りが働くときは、その `#error` で止まるので問題はない。
- 文言はASCIIだけにする。MSVCがソースの文字コードを誤読しないようにするためである。

### 実行テスト（`tests/c_float_boundary/`）

- **ケース**（`cases/*.cyt`）:
  - `#[export]` 関数が引数を、`extern "C"` のC側の関数へそのまま渡し、戻り値を返す。
  - `#[repr(C)]` struct `{ f32, f64, i8 }` を、値と参照で受け渡す。
  - どのケースも `main` を持たない。hostedではライブラリとして出力し、両プロファイルとも `vendor.c` の `main` から動かす。ケースに `main` を持たせると、生成Cの `main` とぶつかるためである。
- **`vendor.c`**:
  - `main` は、特別な値の表を `memcpy` で作る。表は、正負のゼロ、正負の無限大、最小と最大の非正規化数、最小と最大の正規化数、ふつうの有限値、NaNからなる。
  - 各値を `#[export]` 関数へ渡す。
  - C側の受け口と戻り値で、ビット列を照合する（NaNは `x != x` で照合する）。
  - 一致しなければ、終了コード1で止まる。
- **`run_boundary.ps1`**:
  - レーンは、gcc・clang × c99・c11・c17・c23 × O0・O2、およびMSVCのc11 × O0・O2。各レーンで、hostedとfreestandingを回す。
  - 止まる場合の検査も回す。`bad_float_format.h` には、`float` だけを違えるもの、`double` だけを違えるもの、両方を違えるものの3通りを持たせる（マクロで選ぶ）。確かめることは次のとおり。
    - 違えた型を使うプログラムは、生成Cのコンパイルが失敗し、出力に `#error` の文言（型の名前と文書の場所）が含まれる。
    - 違えていない型だけを使うプログラムは通る。
    - 浮動小数点を使わないプログラムは、両方を違えても通る。
  - MSVCは `#error` を標準出力に出すので、文言は標準出力と標準エラーの両方から探す。
  - 合格した場合の判定は、終了コード0と、出力の合計の行による。

## Error Handling

- 境界と `#[repr(C)]` の型の誤り: 既存の診断（文言だけ更新）。
- 処理系の形式の違い: 生成Cのコンパイル時に `#error` で止まる。Cytlusのコンパイラは処理系の情報を持たないので、検査は生成Cの側に置く。
- 実行テストの失敗: ランナーが、レーンとケースごとにlogを `target/test-logs/c-float-boundary/` に残す。失敗の内容は、終了コードとC側の照合の出力で示す。

## Testing Strategy

- **Rustテスト**（`tests/c_float_boundary.rs`）:
  - 受け付け: 外部C関数・`#[export]`・`#[repr(C)]` のmemberで、`f32`・`f64` が通る（1.1、1.2、2.1）。
  - 拒否:
    - `&f64` の外部C関数の引数（3.1）。
    - `#[repr(C)]` のmemberの `c_int`（2.3）。
    - 宣言と幅が違う値を渡す呼び出し（1.5）。
    - `long double` に当たる名前（3.3）。
    - 新しい文言（3.2）。
  - 生成C:
    - `f32` だけ、`f64` だけ、両方、どちらも無しの4通りで、`<float.h>` と検査のブロックの有無が一致する（4.1、4.2、4.5）。
    - hostedとfreestandingで同じ（4.6）。
  - 照合（4.3）:
    - `tests/e2e/cases` の全ケースと、専用のケースを生成する。専用のケースは、浮動小数点を次の位置だけで使うもの。
      - リテラルだけ（`if 1.0 == 1.0 {}` など）
      - enumのpayload、タプル、配列、スライス、クロージャー
      - 外部C関数の宣言だけ
      - 式の一時変数
    - 前処理の行、注記、文字列リテラル、preludeの型の別名の行を除いた字句で、`f32`・`float`・`f` 付きの16進浮動小数点リテラルの有無を数える。同じく `f64`・`double`・接尾辞なしの16進浮動小数点リテラルの有無を数える。
    - これらと、検査のブロックの有無が、幅ごとに一致することを確かめる。
  - `<limits.h>` の固定名の守りと同時に出る場合: 検査が守りの `#else` の内側に入り、生成Cがコンパイルできる（4.6と同じテストの中で）。
- **実行テスト**（`tests/c_float_boundary/run_boundary.ps1`）: 全レーン・両プロファイルでの往復（1.3、1.4、2.2、6.1、6.2）と、止まる場合（4.4、6.3）。
- **合格シナリオ**: `run_acceptance.ps1` で、`double_scale` が必須として成功する（5.1）。
- **既存の検証**:
  - 浮動小数点の認定（`run_float.ps1`・`test_release.ps1`）が、検査の加わった生成Cでも通ること。
  - snapshotとe2eが、更新した期待値で通ること。
