# 設計: Cの整数型

## Overview

**Purpose**: Cライブラリの `int`・`size_t` などを使う関数を、Cytlusから幅を決め打ちせずに呼び出し、また公開できるようにする。

**Users**: Cライブラリを使うCytlusの開発者が、Cのヘッダーの宣言を `extern "C" fn` と `#[export]` に書き写すときに使う。

**Impact**: 型の種類に、幅を生成Cの処理系に任せる12の型が加わる。Cの整数型を使うプログラムに限り、生成Cが `<stddef.h>` と `<limits.h>` を取り込む。Cの整数型を使わないプログラムの生成Cは変わらない。

### Goals

- 12のCの整数型を、C境界の引数と戻り値、外部C関数の参照の引数、ローカル変数、`as` で使えるようにする（要件1〜3、5）。
- それ以外の場所へ広がる経路を、書いた場合も推論の場合も同じ診断で止める（要件4）。
- 変換の範囲を、生成Cをコンパイルした処理系の `<limits.h>` の値で判定する（要件5.4）。
- 合格シナリオ `error_code_success`・`error_code_failure` を必須にする（要件6）。

### Non-Goals

- `#[repr(C)]` のfieldでのCの整数型（2026-12-06決定。候補 `c-scalar-struct-fields`）。
- `usize`・`ptrdiff_t` など12以外の型、リテラルの接尾辞、演算子。
- `c_char` のスライス（`c-buffers-and-strings`）、浮動小数点（`c-float-boundary`）、コールバック（`c-callbacks`）。

## Boundary Commitments

### This Spec Owns

- 型 `ResolvedType::CInt(CIntKind)` と12の種類、それぞれのCytlusの名前とCの綴り。
- Cの整数型を書ける位置の規則と、推論で入り込む経路の拒否。
- Cの整数型を含む `as` の型付け、定数の拒否の規則、生成Cの範囲検査。
- C境界（`validate_abi_type`）と、外部C関数の参照の引数での受け付け。
- Cの整数型を使うプログラムでの `<stddef.h>`・`<limits.h>` の取り込みと、それに伴う名前の安全規則。
- 12の型の境界の受け渡しとtrapを確かめる実行のテスト（`tests/c_scalar_types/`）と、その標準検証・CIへの組み込み。
- 合格シナリオの切り替えと、言語仕様の文書の該当節。

### Out of Boundary

- 合格用Cライブラリ（`tests/c_interop/library/`）の宣言と振る舞い。変えない。
- 固定幅整数どうしの変換の生成。今の `range_checks` の経路のまま、出力も変えない。
- 参照の借用の検査（場所・権限・重なり）。型に依存しないので変更しない。
- Cの整数型を使わないプログラムのpreludeと、hostedの入口が `<limits.h>` を取り込む今の条件。

### Allowed Dependencies

- 既存の `as` の型付け（`type_cast`）、`CastPlan` の記録、変換の補助関数の生成（`cast_helper`）、trapの入口（`codegen/runtime.rs`）。
- 既存の `<limits.h>` の名前の保護（`LimitsNamePolicy`、`src/entry_point.rs`、`src/codegen/entry_point.rs`）。これを、Cの整数型を使うプログラムではプロファイルによらず働かせる。
- 生成Cの `<stdint.h>`（`intmax_t`・`uintmax_t`・`SIZE_MAX`・`UINTMAX_MAX`）と `<limits.h>`（`CHAR_MIN` から `ULLONG_MAX` まで）。
- テストの実行構成の補助（`tests/test_support/*.psm1`）。

### Revalidation Triggers

- `CIntKind` の名前・綴り・種類の増減: `c-buffers-and-strings`（`c_char` を要素型に使う）と `c-callbacks`（引数と戻り値に使う）。
- 書ける位置の規則の変更（特に `#[repr(C)]` のfieldを認める場合）: `target-array-length-limits` の大きさの下限、`c-float-boundary` のmemberの扱い。
- `<stddef.h>`・`<limits.h>` を取り込む条件の変更: 名前の安全規則の表と、固定名の検査。

## Architecture

### Existing Architecture Analysis

- 型は `src/types.rs` の `ResolvedType` で表す。型の構文の解決は `src/semantic.rs` の `resolve_type`・`resolve_named` で行い、位置は `TypePosition` で区別する。
- シグネチャの型の解決には2つの経路がある。
  - 通常は `semantic.rs` の `resolve_parameter_type`・`resolve_return_type` を通る。
  - プログラムにジェネリクスの宣言が1つでもあると、全ての関数が `generic_types/uses.rs` の `signature` を通る。このとき `abi` は渡らず、戻り値は `ReturnType` の位置で解決される（`uses.rs:149`、`:293`、`generic_types/globals.rs:138`）。
- 式の型付けは `src/semantic/typing.rs`、クロージャーの捕捉は `src/semantic/closure_typing.rs`、`match` の対象の検査は `src/semantic/tagged_unions.rs` で行う。
- 生成Cの型の綴りは `codegen.rs` の `c_base_type` が書く。trapの入口を出すかどうか（`needs_trap`、`codegen.rs:565`）と変換の補助関数は、どちらも `codegen/casts.rs` の `range_checks` に頼る。補助関数の名前は `cnames.rs` が決める。
- 調査の詳細と行番号は `research.md`。

### 処理の流れ

```mermaid
flowchart LR
  S[型の構文] --> P[signature_type_position<br/>宣言のABIから位置を決める]
  P --> R[resolve_named<br/>位置の規則]
  R -->|C境界・ローカル・as| T[ResolvedType::CInt]
  R -->|その他の位置| E1[診断: C境界とローカル変数だけ]
  T --> Y[式の型付け]
  Y -->|演算・比較・match| E2[診断: asで固定幅整数へ]
  Y -->|集約・型引数・捕捉へ推論| E1
  Y -->|as| C[CastPlan]
  C --> G[cast_check<br/>limits.hの境界で比較]
  T --> B[c_base_type<br/>int, size_t, ...]
  T --> H[uses_c_int<br/>stddef.h・limits.hと名前の保護]
```

**Architecture Integration**:

- 新しい列挙子で表すので、既存の `is_integer()` と網羅的な `match` が、既定で拒否する側に倒れる。受け付けるのは、明示的に足した箇所だけになる。
- 既存の慣例を守る。具体的には、位置で型の構文を拒否する仕組み、変換の補助関数を組ごとに1つ出す方式、`<limits.h>` を必要なときだけ名前の保護と一緒に出す方式（入口と同じ形）をそのまま使う。

## File Structure Plan

### New Files

```
tests/
├── c_scalar_types.rs              # 受け付け・拒否・生成Cの綴り・名前の保護のRustテスト
└── c_scalar_types/
    ├── run_boundary.ps1           # 実行テストのランナー（構成・判定・log）
    ├── test_runner.ps1            # ランナーの自己テスト（判定と集計）
    ├── vendor.h / vendor.c        # 12型の最小値・最大値・照合・出力引数のC側と、driverのmain
    ├── declarations.h             # 生成Cへ強制的に取り込む、独立に書いたC宣言
    ├── probe.c                    # 処理系の12型の最小値・最大値と c_char の符号を出力する
    └── cases/*.cyt                # 境界の受け渡し、変換、trap、参照のケース
```

### Modified Files

- `src/types.rs` — `CIntKind`、`ResolvedType::CInt`、`is_c_int()`・`contains_c_int()`、`CastPlan::needs_check()`。
- `src/semantic.rs`:
  - `primitive_type` に12の名前を加える。
  - `TypePosition` に `BoundaryParameter`・`BoundaryReturn`・`ExternReferenceTarget`・`ConstructorPath` を加え、`resolve_named` で位置の規則を適用する。
  - シグネチャの位置を宣言のABIから決める関数 `signature_type_position` を置き、`parameter_type_syntax_with`・`resolve_return_type` から使う。
  - 型を導入する宣言の名前の検査で、12の名前を拒否する。
  - `validate_abi_type` で受け付け、診断の文言を更新する。
  - `object_size_lower_bound` に、Cの整数型の分岐を加える。
- `src/semantic/generic_types/uses.rs`、`generic_types/globals.rs` — シグネチャの解決で `signature_type_position` を使い、ABIを渡す。
- `src/semantic/generic_types.rs`、`src/semantic/traits.rs` — 型引数の名前が12の名前と同じなら拒否する。`resolve_named` と同じ位置の規則を適用する。
- `src/semantic/tagged_unions.rs`:
  - 構築子の名前の解決に `ConstructorPath` を使う。
  - `check_match_subject` に、Cの整数型向けの診断を加える。
- `src/semantic/typing.rs`:
  - `type_cast` で、Cの整数型を含む変換を受け付け、定数を拒否する。
  - 演算子の診断に、Cの整数型向けの分岐を加える。
  - 集約と型引数について、値の型による検査を行う。
  - `display_type_with` で、Cの整数型の名前を表示する。
- `src/semantic/closure_typing.rs` — Cの整数型の変数の捕捉を拒否する。
- `src/semantic/const_eval/check.rs` ほか — 定数の型としてCの整数型が書かれたら、要件4.2の診断にする。
- `src/codegen.rs`:
  - `c_base_type` で、Cの綴りを出す。
  - `needs_trap` で、`CastPlan::needs_check()` を使う。
  - Cの整数型を使うプログラムで、`<stddef.h>`・`<limits.h>` と範囲の前提の検査を出す。
- `src/codegen/casts.rs` — `cast_check` を、固定幅整数の組（今の `range_checks`）とCの整数型を含む組に分ける。
- `src/codegen/entry_point.rs`、`src/entry_point.rs` — `LimitsNamePolicy` を、Cの整数型を使うプログラムではプロファイルによらず計算し、適用する。`<stddef.h>` の固定名の検査も加える。
- `src/cnames.rs`:
  - 変換の補助関数の名前を、Cの整数型の名前からも作る。
  - Cの引数とローカル変数の名前で、`<stddef.h>` の型名（`size_t`・`ptrdiff_t`・`wchar_t`・`max_align_t`・`nullptr_t`）を改名する。
- `src/creserved.rs`、`src/cmacros.rs` — `<stddef.h>` の名前の表を加える。型名と、関数形式のマクロ `offsetof`・`unreachable`（C23）。
- `tests/repr_c_structs.rs` など、名前の改名の期待値を固定しているテスト — 改名が増えた箇所だけを更新する。
- `tests/run_compact.ps1`、`tests/test_output_contract.ps1` — `c-scalar-types`・`msvc-c-scalar-types` の段を加え、段の名前と件数の契約も同じ変更で更新する。
- `.github/workflows/ci.yml` — c-interop と同じ位置で、Ubuntu の構成と MSVC でランナーを実行する。
- `tests/c_interop/completed-specs.txt`、`docs/C_INTEROP_ACCEPTANCE.md`、`tests/c_interop/scenarios/error_code_*.cyt` — 完了の切り替え。シナリオの「仮の構文」のコメントは消す。構文はすでに `c_int` で書かれている。
- `docs/LANGUAGE_SPEC.md` — 「Cの整数型」の節を新しく設ける。外部関数・`#[export]`・「整数を参照で渡す」の型の一覧も更新する。

## Requirements Traceability

| 要件 | 概要 | 実現する箇所 |
|---|---|---|
| 1.1 | 12の名前を組み込みの型に | `CIntKind`、`primitive_type` |
| 1.2 | 12の名前の型の宣言を拒否 | 型を導入する宣言の名前の検査、型引数の名前の検査 |
| 1.3 | 別の型として扱う | `ResolvedType::CInt` は種類まで等しいときだけ一致する。暗黙の変換はない |
| 1.4 | `usize`・`isize` は受け付けない | `primitive_type` に加えない。既存のテストを維持する |
| 2.1 | C境界で受け付け | `signature_type_position`、`validate_abi_type` |
| 2.2 | 生成Cでの宣言 | `c_base_type`、`cnames.rs` の型名の改名 |
| 2.3 | Cの関数を呼ぶときの受け渡し | 実行テストの境界のケース |
| 2.4 | 公開関数を呼ばれるときの受け渡し | 実行テストの境界のケース |
| 2.5 | hosted・freestanding | `uses_c_int` によるヘッダーの取り込み、名前の保護。実行テストで両方を回す |
| 3.1 | 参照を受け付け | `ExternReferenceTarget` |
| 3.2 | pointerの宣言 | `format_signature`（変更なし）、`c_base_type` |
| 3.3 | 書き込みが戻る | 実行テストの出力引数のケース |
| 3.4 | 書かなければ値を保つ | 実行テストの出力引数のケース |
| 3.5 | 借用の検査 | 既存の検査をそのまま使う。Rustテストと実行テストで確かめる |
| 3.6 | export・戻り値の参照の拒否 | 既存の2つの診断 |
| 4.1 | ローカル変数 | `LetAnnotation`・`ConversionTarget` で受け付け、推論で束縛 |
| 4.2 | それ以外の場所を拒否 | `resolve_named` の位置の規則、値の型による検査、捕捉の検査、定数の型の検査 |
| 4.3 | 演算子を拒否 | 演算子の診断の分岐 |
| 4.4 | `match` を拒否 | `check_match_subject` の分岐 |
| 5.1 | 変換を受け付け | `type_cast` |
| 5.2 | 範囲内はそのまま | `cast_check` |
| 5.3 | 範囲外はtrap | `cast_check`、`needs_trap` |
| 5.4 | 処理系の範囲で判定 | `<limits.h>` の境界 |
| 5.5 | どの処理系でも収まらない定数を拒否 | `type_cast` の定数の規則 |
| 5.6 | それ以外の定数は実行時に検査 | `type_cast` の定数の規則、`cast_check` |
| 6.1 | 完了の記録と表の更新 | 完了の変更 |
| 6.2 | シナリオの構文をそろえる | `error_code_*.cyt` のコメントの削除 |
| 6.3 | 全構成で通ってから完了 | 標準検証とCI |
| 6.4 | ほかのシナリオは保留のまま | `completed-specs.txt` と照合するランナー |
| 7.1 | 12型の受け渡しと最小値・最大値 | `tests/c_scalar_types/` の境界のケース |
| 7.2 | 幅の変わる型のtrap | `tests/c_scalar_types/` の変換のケース |
| 7.3 | E2Eと同じ構成で実行 | `run_compact.ps1`、`ci.yml` |
| 8.1 | 型と制限の説明 | `docs/LANGUAGE_SPEC.md` の新しい節 |
| 8.2 | fieldにはまだ使えないこと | 同上 |
| 8.3 | `int` の出力引数の例 | 同上。`tests/c_scalar_types/` で例を実行する |

## Components and Interfaces

### 型（`src/types.rs`）

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum CIntKind {
    Char, SChar, UChar, Short, UShort, Int, UInt,
    Long, ULong, LongLong, ULongLong, SizeT,
}

pub(crate) enum CIntSign { Signed, Unsigned, ImplementationDefined }

impl CIntKind {
    pub(crate) const ALL: [CIntKind; 12];
    pub(crate) fn cytlus_name(self) -> &'static str;     // "c_int", "size_t"
    pub(crate) fn c_spelling(self) -> &'static str;      // "int", "unsigned long long", "size_t"
    pub(crate) fn sign(self) -> CIntSign;                // Char だけ ImplementationDefined
    pub(crate) fn limits(self) -> (&'static str, &'static str); // ("INT_MIN", "INT_MAX")。符号なしは ("0", "UINT_MAX")、SizeT は ("0", "SIZE_MAX")
    pub(crate) fn minimum_size_bytes(self) -> u64;       // 規格の最小範囲から: char系1, short・int 2, long 4, long long 8, size_t 2
}

// ResolvedType に追加
CInt(CIntKind),

impl ResolvedType {
    pub(crate) fn is_c_int(&self) -> bool;
    pub(crate) fn contains_c_int(&self) -> bool;  // 配列・タプル・型引数・関数型の中を再帰的に見る
}

impl CastPlan {
    /// trapの入口と補助関数の両方がこの1つの判定を使う。
    pub(crate) fn needs_check(&self) -> bool;
}
```

- 不変条件: `is_integer()`・`is_signed_integer()`・`is_numeric()` は `CInt` に対して偽を返す。
- `needs_check()` は次のとおり判定する。
  - 両方が固定幅整数のとき: 今の `requires_range_check` と同じ。
  - どちらかが `CInt` のとき: 変換元と変換先が同じ種類なら偽（`c_int as c_int` は検査しない）、それ以外は真。
- `requires_range_check` を呼んでいる既存の箇所（`evaluation.rs:435` ほか）は、`needs_check()` に置き換える。

### シグネチャの位置（`src/semantic.rs`、`src/semantic/generic_types/uses.rs`、`globals.rs`）

```rust
pub(crate) enum SignatureSlot { Parameter, Return, ReferenceTarget }

/// 宣言のABIから型の位置を決める。2つのシグネチャの経路の両方がこれを使う。
pub(crate) fn signature_type_position(abi: Option<FunctionAbi>, slot: SignatureSlot) -> TypePosition;
```

| ABI | Parameter | Return | ReferenceTarget |
|---|---|---|---|
| `External` | `BoundaryParameter` | `BoundaryReturn` | `ExternReferenceTarget` |
| `Exported` | `BoundaryParameter` | `BoundaryReturn` | `ReferenceTarget`（参照は既存の診断で拒否） |
| なし | `Parameter` | `ReturnType` | `ReferenceTarget` |

- `generic_types/uses.rs` の `signature` は、関数の宣言のABIをこの関数に渡し、`ReturnType` の決め打ちをやめる。`globals.rs:138` も同じにする。
- `parameter_type_syntax_with` の外部参照の判定に、`primitive_type(name)` が `CInt` を返す場合を加える。

### 位置の規則（`resolve_named` ほか）

- `resolve_named` は `CInt` を、`BoundaryParameter`・`BoundaryReturn`・`ExternReferenceTarget`・`LetAnnotation`・`ConversionTarget` でだけ返す。ほかの位置では、要件4.2の診断を出す。
  - 診断の文言: `` C integer type `{name}` can only be used at the C boundary and in local variables; convert with `as` ``
- `ConstructorPath` は、構築子の名前（`tagged_unions.rs:271`、`generic_types/uses.rs:214, 240`、`instances.rs:733`）に使う。12の名前は、この位置でも要件4.2の診断にする。これで `LetAnnotation` は、ローカル変数の型の注釈だけを表すようになる。
- `tuple_position_allowed` は、新しい位置を、既存の `Parameter`・`ReturnType`・`ReferenceTarget` と同じに扱う。
- ジェネリクスと trait の型の解決も、同じ規則で `CInt` を判定する。

### 名前の予約（要件1.2）

- 12の名前を予約するのは、型を導入する宣言だけにする。具体的には、struct・enum・trait の名前と、ジェネリクスの型引数の名前。
- 名前の検査の関数（`semantic.rs:1764`）は関数や変数の名前の検査にも使われているので、この関数には足さない。型を導入する宣言の呼び出し元で、`CIntKind::ALL` と照合する。
- 診断は既存の予約名の文言（`reserved type name ...`）を使う。
- 変数・関数・引数の名前としての `c_int` や `size_t` は、今までどおり書ける。

### 値の型による検査（要件4.2）

型の構文を通らずに、推論で型が決まる箇所を止める。値の型が `contains_c_int()` なら、要件4.2と同じ診断を出す。

- タプルのリテラルの要素（`typing.rs`）
- 配列のリテラルの要素（`typing.rs`）
- ジェネリック関数・ジェネリック型の型引数を推論して具体化する箇所（`generic_types/instances.rs`、trait の呼び出しの型引数 `typing.rs:3984` を含む）。`Option`・`Result` の構築子もここを通る。
  - 実装時の注記（2026-12-07）: この言語には型引数の推論がなく、型引数はいつも明示して書く（`std.Option::<T>::Some` など）。明示した型引数のCの整数型は「位置の規則」の `TypeArgument` で止まるので、この経路には検査を足していない。
- クロージャーの捕捉（`closure_typing.rs:92`・`:232`）。Cの整数型の変数を捕捉すると、クロージャーの環境のstructのfieldになるため。

診断の位置は、`CInt` の値を生んだ式、または捕捉した変数の参照とする。

ほかの経路は、既存の型の検査で止まるので、検査を足さない。

- `if`・`match` の結果、`let`-`else`、`defer`: 値は一時的に通るだけで、ローカル変数の外に保存されない。
- 通常の関数の戻り値、structのリテラル、enumの非ジェネリックな構築子: 宣言の型との不一致になる。
- iteratorの `for`: 受け手と `Option<T>` の検査で止まる。
- 範囲の `for`: 整数の検査で止まる。

### 定数（要件4.2、5.5、5.6）

- 定数の型の注釈にCの整数型を書くと、要件4.2の診断になる（`const_eval` の型の検査）。
- 定数の式で `as` を使えないという既存の規則は変えない。そのため、Cの整数型の値が定数の式に現れることはない。
- 要件5.5の「定数」は、次の2つとする。
  - `eval_integer_const` で評価できる式（リテラルと単項マイナスの連なり）。
  - 名前で参照した、評価済みの整数の定数。`const NEG: i32 = -1;` の `NEG` など。
- それ以外の式（`(-2147483647 - 1)` など）は定数として扱わず、実行時に検査する。

### C境界（`validate_abi_type`）

- 受け付けの分岐に `CInt(_)` を加える。
- 拒否の文言を次のようにする。
  - `{kind} function types must be fixed-width integers, C integer types, bool or #[repr(C)] structs (...)`

### 演算子と `match`

- 二項演算子（`BinaryKind::accepts` の呼び出し元）、単項の `-`・`~`・`!`、複合代入、`checked_*` 系で、対象が `CInt` なら次の診断を出す。
  - `` C integer type `{name}` does not support `{op}`; convert to a fixed-width integer with `as` first ``
- `check_match_subject` で、対象が `CInt` なら次の診断を出す。
  - `` `match` cannot inspect C integer type `{name}`; convert to a fixed-width integer with `as` first ``

### 変換の型付け（`type_cast`）

- 変換元と変換先が、それぞれ「固定幅整数または `CInt`」なら受け付ける。
- 変換先が固定幅整数のときは、今の定数の検査をそのまま使う。
- 変換先が `CInt` で、演算対象が上の「定数」で負の値になり、かつ種類の符号が `Unsigned` のときは、次の診断を出す（要件5.5）。
  - `` `{value}` does not fit in `{name}` on any C implementation ``
- それ以外の定数は受け付け、実行時に検査する（要件5.6）。

### 範囲検査の生成（`src/codegen/casts.rs`）

```rust
/// 補助関数に書く検査の条件式。空なら検査しない。needs_trap もこれを使う。
pub(super) fn cast_check(plan: &CastPlan, value: &str) -> Option<String>;
```

- 両方が固定幅整数の組: 今の `range_checks` の出力をそのまま返す（出力は変わらない）。
- どちらかが `CInt` で `needs_check()` が真の組: 次の条件を返す。補助関数の形は既存の `cast_helper` と同じ。

```c
static inline T name(S v) { if (CHECK) trap(); return (T)v; }
```

`CHECK` は、変換元の符号で分ける。

| 変換元の符号 | CHECK |
|---|---|
| 符号なし（静的に決まる） | `(uintmax_t)v > (uintmax_t)(TMAX)` |
| 符号あり（静的に決まる） | `(intmax_t)v < (intmax_t)(TMIN) \|\| (v > 0 && (uintmax_t)v > (uintmax_t)(TMAX))` |
| `c_char` | `(CHAR_MIN < 0) ? (符号ありの式) : (符号なしの式)` |

- 変換先が固定幅整数のときは、`TMIN`・`TMAX` に `<stdint.h>` の `INTn_MIN`・`INTn_MAX`・`UINTn_MAX` を使う。
- 変換先が `CInt` のときは、`CIntKind::limits()` の `<limits.h>` の値と `SIZE_MAX` を使う。変換先が符号なしのときは、`TMIN` を `0` にする。
- 境界は処理系が与える値なので、値の表現（padding bit、2の補数か）を仮定しない。
- `uintmax_t` は、どの符号なしの標準の整数型の値も表せる。ただし、C23は `size_t` が拡張整数型である余地を残している。そこで、Cの整数型を使うプログラムには、次の前提の検査を1行出す。成り立たない処理系では、生成Cのコンパイルが止まる。名前は名前の登録（`NameRegistry`）から取る。

```c
typedef char cytlus_size_fits_uintmax[(SIZE_MAX <= UINTMAX_MAX) ? 1 : -1];
```

- 型の範囲と同じ値との比較（`-Wtype-limits` など）は、警告にとどまる。E2Eで失敗にする警告には含まれない。
- 補助関数の名前は、`cnames.rs` が `CIntKind::cytlus_name()` を使って作る。名前の一意性と、組ごとに1つだけ出すことは、既存の仕組みに従う。

### 生成Cの型とヘッダー（`src/codegen.rs`、`src/cnames.rs`、`src/creserved.rs`、`src/entry_point.rs`）

- `c_base_type` の `CInt(kind)` の分岐で、`kind.c_spelling()` を出す。
- `uses_c_int` を求める。保持される宣言のシグネチャ、ローカル変数、`CastPlan` のどれかに `CInt` があれば真。
- `uses_c_int` が真のときだけ、preludeの後に `<stddef.h>` と `<limits.h>` を出し、次の名前の保護を働かせる。
  - `LimitsNamePolicy` を、プロファイルによらず計算する。今はhostedの入口でだけ計算している。固定名（外部関数・公開関数の名前と `#[repr(C)]` structの名前）が `<limits.h>` のマクロと衝突するときの診断とガードは、今と同じものを使う。
  - 同じ固定名が、`<stddef.h>` の名前（`size_t`・`ptrdiff_t`・`wchar_t`・`max_align_t`・`nullptr_t`・`NULL`・`offsetof`・`unreachable`）と同じなら、次の診断を出す。
    - `` fixed C name `{name}` conflicts with a <stddef.h> name ``
- 固定名でないユーザーの名前は、`uses_c_int` によらず改名する。生成Cの名前が変わるだけで、Cytlusでの意味は変わらない。
  - file scope: `<stddef.h>` の型名と、`offsetof`・`unreachable` を改名する。`size_t`・`NULL` はすでに表にある。
  - Cの引数とローカル変数: `<stddef.h>` の型名を改名する。`extern "C" fn take(size_t: i32, n: size_t)` で、引数の名前が後の型名を隠してしまうのを防ぐ。
- `size_t` の型の綴りは、名前の改名を通さずにそのまま出す。

### 実行テスト（`tests/c_scalar_types/`）

- **構成:** ケースはすべて `#[export] fn cst_run() -> i32` を持つ。`vendor.c` の `main` がそれを呼ぶので、hostedとfreestandingを同じ形で回せる。
  - freestandingでは、`--freestanding` で生成したCを別の翻訳単位として、gcc・clangでは `-ffreestanding -fno-builtin` を付けてコンパイルする。
- **型の照合:** 生成Cに、独立に書いた `declarations.h` を強制的に取り込んでコンパイルする（gcc・clangは `-include`、MSVCは `/FI`）。`declarations.h` は、外部関数と公開関数を本物のCの型で宣言する。たとえば `int` を `long` と宣言した生成Cは、ABIが同じ処理系でも、宣言の不一致でコンパイルが止まる。
- **境界のケース（要件2.3・2.4・3.3・3.4・7.1）:** 12の型それぞれについて、次を確かめる。
  1. C側の `vendor_<型>_min()`・`_max()` が `<limits.h>` で返す値を、Cytlusで受け取る。
  2. 受け取った値を、そのまま `vendor_<型>_is_min()`・`_is_max()` に渡し、C側で照合する。
  3. C側からCytlusの `#[export]` 関数へ最小値・最大値を渡し、戻り値をC側で照合する。
  4. `&T` で読み取りだけを行う関数を呼ぶ。
  5. `&mut` の出力引数に、書き込む関数と書き込まない関数を呼ぶ。
- **変換のケース（要件5.2〜5.4・7.2）:**
  - 範囲内の変換は、C側の照合で確かめる。
  - 範囲外の変換は、符号ありの側（最小値より小さい値）と符号なしの側（最大値より大きい値）の両方を用意する。対象は、`c_long`・`c_ulong`・`c_char` など、処理系で幅や符号が変わる型を含む。
  - 各ケースの期待値（trapか、照合の結果か）は、ランナーが決める。ランナーは、同じコンパイラとフラグでコンパイルした `probe.c` から、12の型の最小値・最大値と `c_char` の符号を受け取ってから判断する。たとえば `vendor_long_max() as i32` は、`LONG_MAX > INT32_MAX` ならtrap、そうでなければ成功になる。
- **`c_char` の両方の符号:** gcc・clangでは、既定の構成に加えて `-funsigned-char` と `-fsigned-char` で、`c_char` を含むケースを回す。MSVCでは `/J` を付けた構成も回す。
- **trapの判定:**
  - hosted: `SIGABRT` による終了で判定する。Windowsは `abort()` の終了コード3、Linuxはシグナル6。
  - freestanding: `vendor.c` の `cytlus_trap_handler` が印を標準出力に書き、終了コード42で終わる。印と終了コードの両方を確かめる。
  - それ以外の異常な終了は失敗にする。
- **ランナー:** `run_boundary.ps1` は、`run_acceptance.ps1` と同じ `-Compiler gcc|clang|msvc`・`-Std`・`-Opt` を受け取り、`tests/test_support/*.psm1` の補助を使う。
  - MSVCは、既存のMSVCの補助（`MsvcEnvironment.psm1`）の `/std:c11` と警告の設定を使う。MSVCがない環境では、既存の標準検証と同じく、理由付きの未実行と表示する。
  - 失敗したケースのlogを `target/test-logs/c-scalar-types/` に残す。
  - 判定と集計は `test_runner.ps1` で自己テストする。

## Data Models

`CIntKind` の12の種類と綴りは次のとおり。

| CIntKind | Cytlus | C | 符号 | 範囲（`limits()`） |
|---|---|---|---|---|
| Char | `c_char` | `char` | 処理系依存 | `CHAR_MIN`〜`CHAR_MAX` |
| SChar | `c_schar` | `signed char` | あり | `SCHAR_MIN`〜`SCHAR_MAX` |
| UChar | `c_uchar` | `unsigned char` | なし | `0`〜`UCHAR_MAX` |
| Short | `c_short` | `short` | あり | `SHRT_MIN`〜`SHRT_MAX` |
| UShort | `c_ushort` | `unsigned short` | なし | `0`〜`USHRT_MAX` |
| Int | `c_int` | `int` | あり | `INT_MIN`〜`INT_MAX` |
| UInt | `c_uint` | `unsigned int` | なし | `0`〜`UINT_MAX` |
| Long | `c_long` | `long` | あり | `LONG_MIN`〜`LONG_MAX` |
| ULong | `c_ulong` | `unsigned long` | なし | `0`〜`ULONG_MAX` |
| LongLong | `c_longlong` | `long long` | あり | `LLONG_MIN`〜`LLONG_MAX` |
| ULongLong | `c_ulonglong` | `unsigned long long` | なし | `0`〜`ULLONG_MAX` |
| SizeT | `size_t` | `size_t` | なし | `0`〜`SIZE_MAX` |

## Error Handling

すべてコンパイル時の診断で、既存の `Diagnostic::new(message, span)` を使う。

| 状況 | 診断 | 要件 |
|---|---|---|
| 12の名前で型（struct・enum・trait・型引数）を宣言 | 既存の予約名の文言（`reserved type name ...`） | 1.2 |
| 固定幅整数とCの整数型、または異なるCの整数型を変換なしで混用 | 既存の型の不一致 | 1.3 |
| 許されない位置（書いた場合・推論の場合・捕捉・定数・構築子の名前） | `C integer type ... can only be used at the C boundary and in local variables; convert with as` | 4.2 |
| 演算子 | `C integer type ... does not support ...` | 4.3 |
| `match` | `` `match` cannot inspect C integer type ... `` | 4.4 |
| 負の定数を符号なしの型へ | `... does not fit in ... on any C implementation` | 5.5 |
| `#[export]` の参照の引数 | 既存の `references cannot be used at the external C boundary` | 3.6 |
| C境界の参照の戻り値 | 既存の `reference types are only allowed as function parameter types` | 3.6 |
| 固定名が `<stddef.h>` の名前と衝突（Cの整数型を使うプログラム） | `fixed C name ... conflicts with a <stddef.h> name` | 2.5 |
| 固定名が `<limits.h>` のマクロと衝突（Cの整数型を使うプログラム） | 既存の `LimitsNamePolicy` の診断・ガード | 2.5 |

実行時の範囲外は、既存のtrapの入口を使う。hostedでは `abort()`、freestandingでは `cytlus_trap_handler` を呼ぶ（要件5.3）。

## Testing Strategy

### Rustテスト（`tests/c_scalar_types.rs`、`rust` 段）

- **受け付け（1.1、2.1、3.1、4.1、5.1）:** hosted・freestandingの両方で、12の型をそれぞれ次の場所に使ったプログラムが通る。
  - 外部関数・`#[export]` の引数と戻り値、外部関数の `&`・`&mut`、ローカル変数（注釈あり・推論）、同じ型の代入と複写、`as` の両方向。
  - 同じプログラムにジェネリック関数があっても、上と同じく通る。
- **生成C（2.2、3.2）:**
  - `extern int f(int a, const long *b, size_t *c);` のように、Cの綴りで宣言されている。
  - `size_t` という名前の引数とローカル変数が、Cで改名されている。
  - Cの整数型を使わないプログラムの生成Cは、変更前と同じである。
- **予約（1.2、1.4）:**
  - 12の名前の struct・enum・trait・型引数の宣言が拒否される。
  - `c_int` という名前の変数・関数・引数は受け付けられる。
  - `usize`・`isize` は今までどおり拒否される。
- **型の区別（1.3）:** `c_int` と `i32`、`c_int` と `c_long` の変換なしの混用が拒否される。
- **位置（4.2）:** 次の各場所で、要件4.2の診断が1回だけ出る。
  - 通常の関数の引数と戻り値、structのfield（`#[repr(C)]` を含む）、enumのpayload、配列・タプルの要素、型引数、定数、クロージャーの引数と戻り値、構築子の名前。
  - 推論による `(f(), 1)`・`[f()]`・`Some(f())`・`id(f())`、クロージャーの捕捉。
  - 一方で、`if` の結果として一時的に通すことと、`defer` の中での使用は受け付けられる。
- **演算子と `match`（4.3、4.4）:** 二項・単項・複合代入・`==`・`match` が、それぞれの診断で拒否される。
- **変換の定数（5.5、5.6）:**
  - `-1 as c_uint`・`-1 as size_t`・`NEG as c_ulong`（`const NEG: i32 = -1;`）は拒否される。
  - `-1 as c_char`・`70000 as c_int`・`(-2147483647 - 1) as c_int` は受け付けられる。
- **参照（3.5、3.6）:**
  - 同じ変数を `&` と `&mut` で同時に渡すと、既存の重なりの診断が出る。
  - 不変の変数を `&mut` で渡すと、既存の権限の診断が出る。
  - `#[export]` の参照の引数と、C境界の参照の戻り値は、既存の診断で拒否される。
- **名前の保護（2.5）:**
  - Cの整数型を使うプログラムで、外部関数の固定名 `offsetof`・`INT_MAX` が、それぞれの診断になる。
  - Cの整数型を使わないプログラムでは、今までどおり受け付けられる。

### 実行テスト（`tests/c_scalar_types/run_boundary.ps1`）

- 2.2〜2.5・3.2〜3.4・7.1: `declarations.h` を強制的に取り込んだうえで、境界のケースをhostedとfreestandingで回す。
- 5.2〜5.4・7.2: 変換のケースを、`probe.c` から求めた期待値で回す。`c_char` は両方の符号で回す。
- 8.3: 言語仕様の文書の `int` の出力引数の例と同じプログラムを、ケースの1つとして回す。
- 7.3: 回す構成は次のとおり。
  - 標準検証: Windows・Linux の gcc・clang の C11 `-O0`・`-O2` の4構成と、MSVCの1構成。
  - CI: c-interop と同じ Ubuntu の構成と、Windows の MSVC。

### 合格シナリオ（`tests/c_interop/run_acceptance.ps1`）

- 6.1〜6.4: `completed-specs.txt` に `c-scalar-types` を加えた状態で、次を確かめる。
  - `error_code_success`・`error_code_failure` が、必須として全構成で通る。
  - ほかの `c-scalar-types` を含むシナリオは、保留のままになる。
  - 文書の表と記録の照合が通る。

### 既存のテスト

- snapshotとE2Eの全ケースの生成Cが、変わらないことを確かめる。既存のケースはCの整数型を使わず、`<stddef.h>` の名前もファイルの有効範囲で使っていない前提。違えば、改名だけの差分であることを確かめて更新する。
- `<stddef.h>` の名前の衝突は、既存の標準検証のC23の名前の検査の段にも、ケースを1つ加えて確かめる。
- 標準検証の全段と、`tests/run_docs.py` の全ての文書検査を回す。

## Migration Strategy

既存のプログラムへの影響は、次の3つである。

- 12の名前で struct・enum・trait・型引数を宣言しているプログラムは、コンパイルエラーになる。`#[repr(C)]` struct の `size_t` は、もともとC名の安全規則で拒否されている（`tests/repr_c_structs.rs:361`）。
- file scope の `ptrdiff_t`・`max_align_t`・`wchar_t`・`nullptr_t`・`offsetof`・`unreachable` と、引数・ローカル変数の `<stddef.h>` の型名は、生成Cで改名される。Cytlusでの意味は変わらない。
- Cの整数型を使わないプログラムの生成Cは、上の改名を除いて変わらない。
