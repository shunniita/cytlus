# 設計: バッファと文字列のC連携

## Overview

**Purpose**: ポインターと長さを受け取るC関数にスライスだけを渡し、`const char*` を受け取るC関数に `str` を渡せるようにする。Cの `char` のバッファを `c_char` の配列として持てるようにし、ASCIIの1文字をバイトリテラル `b'A'` で書けるようにする。

**Users**: Cライブラリを使うCytlusの開発者が、Cのヘッダーの宣言を `extern "C" fn` に書き写し、C側のラッパーなしで呼ぶ。

**Impact**: 外部C関数の仮引数に、スライス、長さの属性 `#[length_of(...)]`、`str` が加わる。これらを使う外部C関数の呼び出しは、生成Cでは外部C関数ごとの中継関数を通る。長さとNULの検査は、その実引数を評価した時点で行う。`str` から `&[u8]` を借りる `&s.bytes` と、`c_char` の配列・スライスも加わる。これらを使わないプログラムの生成Cは変わらない。

### Goals

- 外部C関数のスライスの仮引数に長さの仮引数を結び付け、先頭のポインターと要素数を宣言どおりのC引数として渡す（要件1、2）。
- `str` をNUL終端の `const char*` として渡し、途中の0のバイトでは停止する（要件3）。
- `&s.bytes` と `&s.bytes[a..b]` で、文字列を読み取り専用のバイト列として渡す（要件4）。
- `b'A'` を `u8` の整数リテラルと同じ意味で書けるようにする（要件5）。
- `c_char` を、ローカル変数の配列とスライスの要素に使えるようにする（要件6）。
- `buffer_checksum`・`buffer_fill_letters` を必須にし、`str` の受け渡しを専用のテストで保証する（要件7）。

### Non-Goals

- Cから返る `const char*` の受け取り、文字型、所有する文字列型、`void*`。
- `#[export]` 関数のスライスと `str`。長さを結び付けないスライス引数。
- `&"abc".bytes` のような一時値からの借用。`&s[a..b]` を `str` として取り出すこと。
- `c_char` 以外のCの整数型の配列・スライス。構造体のフィールドなどでの `c_char`（候補 `c-scalar-struct-fields`）。

## Boundary Commitments

### This Spec Owns

- 仮引数の属性の構文（`#[length_of(名前)]`）と、その誤用の診断。
- 外部C関数の「Cの仮引数の並び」（`ExternCLayout`）。長さの仮引数を呼び出し側のシグネチャから除き、Cのプロトタイプと中継関数で使う。
- 外部C関数のスライスと `str` の仮引数の受け付け、要素型の制限、プロトタイプの綴り、中継関数。
- 長さの検査とNULの検査の補助関数、それを実引数の値に含める規則、検査を含む実引数の評価順序上の分類。
- `str` の場所からの借用 `&s.bytes`・`&s.bytes[a..b]`（借用の種類 `StrBytes`）と、その誤用の診断。
- バイトリテラルの字句解析と、その誤りの診断。
- `c_char` を書ける位置のうち、ローカル変数の配列の要素とスライスの要素。それに伴う `match` と `for` の拒否。
- 専用の実行テスト `tests/c_buffers_and_strings/` と、その標準検証・CIの段。2つの合格シナリオの必須化。言語仕様の該当節。

### Out of Boundary

- 合格用Cライブラリ（`tests/c_interop/library/`）の宣言と振る舞い。変えない。
- スライスの記述子の形、部分範囲の範囲検査、借用の重なりの検査の規則。既存のものを使い、変えない。
- `as` の範囲検査の判定の中身（`src/codegen/casts.rs` の `range_checks`・`c_int_cast_check`）。条件式を取り出す入口を1つ加えるだけで、判定は変えない。
- `str` を作る新しい経路。この仕様では作らない（下の「`str` の前提」を参照）。
- `#[export]` の境界の規則と、外部C関数の既存の値・参照・不透明型の受け渡し。

### Allowed Dependencies

- 字句: 整数リテラルの接尾辞の経路（`ParsedIntegerLiteral.suffix`、`suffixed_integer_literal_type`）。
- 意味解析: `parameter_type_syntax_with`、`validate_abi_type`、`resolve_type`・`resolve_named` の位置の規則、`type_slice_argument`・`reference_place`、`ReferencePlacePath` による重なりの検査、評価順序の計画（`OrderedValues` と停止し得るかの分類）。
- 生成: `c_type`（型の綴りは必ずここを通す）、`casts.rs` の範囲検査の条件式、停止の入口、`StringHelperNeeds` と `kept_uses`、スライスの記述子、部分範囲の生成。
- テスト: `tests/test_support/*.psm1`、`tests/c_interop/run_acceptance.ps1` のコンパイラ設定と診断の判定、MSVCの補助。

### Revalidation Triggers

- **`str` を作る新しい経路**（部分文字列、Cから受け取る文字列、所有する文字列、連結など）: `str` の前提が崩れ得る。その仕様は前提を保つか、`str` の仮引数の渡し方を見直す。NULの検査の補助関数は `len` バイトしか読まない。
- **関数名を値として渡せるようにする変更**（`c-callbacks` を含む）: 下ろし方を持つ外部C関数は中継関数を通してしか呼べない。値として渡す経路を作るなら、中継関数を渡すか、その外部C関数を拒否する。
- **スライスの記述子の形、`ReferenceArgumentKind`・`SubsliceSource` の変更**: プロトタイプ、中継関数、`StrBytes` の生成。
- **`#[export]` でスライスや `str` を許す変更**（`export-headers` を含む）: Cの仮引数の並びを公開関数にも使うかを決め直す。
- **`c_char` を書ける位置の変更**（`c-scalar-struct-fields`）: `LocalArrayElement`・`SliceElement` と値の型による検査。
- **`CIntKind` の名前や種類の変更**: 長さの型の判定とプロトタイプの綴り。

## Architecture

### Existing Architecture Analysis

- 外部C関数の宣言は `RawSignature`（`src/semantic.rs:117`）を経て、通常の経路（`src/semantic.rs:2735` 付近）と、型引数を持つ宣言があるプログラムの経路（`src/semantic/generic_types/globals.rs:120`〜`:240`）の2つで `FunctionSignature` になる。外部C関数だけの追加情報は、`nullable_opaque_returns` と同じく `FunctionId` を鍵にした表で生成まで運ぶ。
- 呼び出しの実引数は `signature.params[index]` で型付けされ、`OrderedValues` の計画で順序が保たれる。生成は `render_expression_with`（`src/codegen.rs:1786`）と、後置 `?` を含む式の `evaluate_expression`（`src/codegen/propagation.rs:17`）の2つの入口から描く。
- スライスは `cytlus_slice_N { [const] T *data; int64_t len; }`、`str` は `cytlus_str { const unsigned char *bytes; i64 len; }`。`str` は文字列リテラルからだけ作られる。
- 調査の詳細と行番号は `research.md`。

### 処理の流れ

```mermaid
flowchart LR
  Lex[字句 b quote A quote] --> Int[u8 接尾辞の整数トークン]
  Parse[仮引数の属性 length_of] --> Split[Cの仮引数の並びを作り 長さを除く]
  Split --> Sig[呼び出し側のシグネチャ]
  Split --> Layout[ExternCLayout]
  Sig --> Typing[実引数の型付け]
  Typing --> Checks[検査の記録 長さ NUL]
  Typing --> Views[str の借用 StrBytes]
  Checks --> Order[評価順序 停止し得る実引数]
  Order --> Render[実引数の値を検査で包む]
  Layout --> Proto[プロトタイプ]
  Layout --> Thunk[中継関数]
  Render --> Thunk
  Thunk --> CFn[外部C関数]
```

**Architecture Integration**:

- **中継関数と検査の包み**: 外部C関数の呼び出しは、生成Cでは中継関数の呼び出しになる。中継関数は、呼び出し側のシグネチャと同じ並びの引数を値で受け取り、Cの仮引数の並びに展開して外部C関数を呼ぶ。長さとNULの検査は、実引数の値を検査済みの同じ値として返す補助関数で包む。検査を実引数の値の一部にするので、評価順序の既存の計画が、後続の実引数より先に検査を実行させる。各実引数は中継関数へ1回だけ渡る。比較した案は `research.md` の「外部C関数の呼び出しの下ろし方」。
- **シグネチャとCの並びの分離**: 呼び出し側から見たシグネチャには長さの仮引数を含めない。実引数の個数・型・借用の検査は既存のまま動く。Cの並びを使うのは、プロトタイプ、中継関数、`uses_c_int`、外部C関数の統合だけになる。
- **既存の慣例**: 外部C関数だけの情報を `FunctionId` の表で運ぶ形（`nullable_opaque_returns`）、補助関数を使う位置があるときだけ出す形（`StringHelperNeeds` と `kept_uses`）、Cの整数型を位置で受け付ける形（`TypePosition`）を使う。

### `str` の前提

全ての `str` の値は、`len` バイトの直後に値0のバイトがある記憶域を指す。今の `str` は文字列リテラルだけから作られ、生成Cではリテラルを `(const unsigned char *)"..."` で指す。Cの文字列リテラルの配列は末尾にNULを持つので、この前提が成り立つ。`str` の値のコピー（フィールド、配列の要素、引数、Optionのペイロード）は記述子をそのまま写すので、前提を保つ。

NULの検査は `len` バイトだけを読み、`bytes[len]` は読まない。前提が崩れた場合に範囲外を読む検査は、安全性を足さないからである。前提は言語仕様にも書き、Revalidation Triggers に載せる。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| コンパイラ | Rust（外部crateなし） | 字句・構文・意味解析・生成 | 新しい依存はない |
| 生成C | C99〜C23、hosted・freestanding | プロトタイプ、中継関数、検査の補助関数 | 標準Cライブラリの関数は呼ばない |
| 検証 | gcc・clang（Windows・Linux）、MSVC（Windows） | 専用の実行テストと合格シナリオ | 既存のランナーの補助を使う |

## File Structure Plan

### New Files

```
src/
├── semantic/
│   └── extern_buffers.rs        # 仮引数の属性の検査、Cの仮引数の並び（ExternCLayout）の構築、長さの型の検査
└── codegen/
    └── extern_calls.rs          # 下ろし方を持つ外部C関数のプロトタイプの仮引数、中継関数、長さの検査の補助関数、実引数の包み
tests/
├── c_buffers_and_strings.rs     # 受け付け・拒否・生成Cの綴り・出力の不変のRustテスト
└── c_buffers_and_strings/
    ├── run_boundary.ps1         # 実行テストのランナー（構成・判定・log）
    ├── test_runner.ps1          # ランナーの自己テスト（判定と集計）
    ├── vendor.h / vendor.c      # C側の関数（照合・書き込み・呼び出しの印）とdriverのmain、freestandingのtrap handler
    ├── declarations.h           # 生成Cへ強制的に取り込む、独立に書いた外部C関数の宣言
    └── cases/*.cyt              # スライス、長さ、str、&s.bytes、c_char、評価順序のケース
```

### Modified Files

- `src/token.rs` — 使われていない `TokenType::Char` を削除する。`LexErrorKind` にバイトリテラルの2つの誤り（`InvalidByteLiteral`・`UnterminatedByteLiteral`）と文言を加える。
- `src/lexer.rs` — 識別子 `b` の直後に `'` が続くときだけ、バイトリテラルを読む。値を持つ `TokenType::Int`（接尾辞 `u8`）を返す。
- `src/ast.rs` — `Parameter` に `length_of: Option<LengthOf>` を加える。
- `src/parser.rs` — `parse_function_params` で仮引数の前の属性を読む。外部C関数の見出しからだけ受け付け、それ以外では診断する。
- `src/semantic.rs`:
  - `TypePosition` に `LocalArrayElement`・`SliceElement` を加え、`resolve_type`・`resolve_named`・`tuple_position_allowed` で使う。
  - `parameter_type_syntax_with` で、外部C関数のスライスを受け付ける。
  - `validate_abi_type` で、外部C関数の仮引数のスライス（要素の制限つき）と `str` を受け付ける。
  - `RawSignature` の作成で `extern_buffers::split_extern_parameters` を呼び、長さの仮引数を除く。Cの並びの表を `ResolvedGlobals`・`SemanticModel` に運ぶ。
  - `validate_and_merge_fixed_names` の統合の条件に、Cの並びの一致を加える。
- `src/semantic/generic_types.rs` — 汎用の経路の型の結び付け（`bind`）で、スライスの要素（`:496`）を `SliceElement`、配列の要素（`:563`）を外側が `LetAnnotation`・`LocalArrayElement` なら `LocalArrayElement` にする。`:485`・`:639`・`:747` の判定も新しい位置に合わせる。
- `src/semantic/generic_types/globals.rs` — Cの並びの表を `ResolvedGlobals` へ運ぶ。
- `src/semantic/generic_types/uses.rs` — 外部C関数の型の使用の収集（`:174`〜`:189` から `signature`、`:300`）で、長さの仮引数を飛ばす。長さの型は `split_extern_parameters` が検査するので、ここで解決すると診断が重複する。
- `src/semantic/evaluation/propagation.rs` — 後置 `?`・値の `if`・`let ... in` を含む式の計画（`plans()`、`:88`〜`:96`、`:564`〜`:575`）で、`byte_views` に記録した `s.bytes` を独立の計画の対象にせず、`ReferenceArgument` の基底と `Unary` の対象を `s` の位置にする。
- `src/semantic/typing.rs`:
  - `str` の場所の `.bytes` の判定、借用、誤用の診断を加える（`type_slice_argument`・`reference_place`・`type_member_access`・添字と部分範囲の型付け）。
  - 外部C関数の呼び出しで、実引数ごとの検査（`ExternArgumentCheck`）を記録する。
  - 配列リテラルの値の型の検査（`:5729`）は変更しない（下の「`c_char` の値の検査」を参照）。
- `src/semantic/tagged_unions.rs` — `check_match_subject` で、Cの整数型を含む型（`c_char` の配列）も拒否する。
- `src/semantic/range_foreach.rs` — 配列の `for` で、要素がCの整数型を含むときに拒否する。
- `src/semantic/evaluation.rs` — 検査を記録した実引数を停止し得ると分類する（`intrinsic_sensitive` と、計画の `expression` の戻り値全体の両方）。`str` の借用の基底を、`byte_views` の記録に従って `s` の場所として計画する。常に動く検証（`validate_blocks`）が使う `reference_plan_input` も同じ読み替えをする。
- `src/types.rs` — `ReferenceArgumentKind::StrBytes`、`SubsliceSource::StrBytes`、`ExternArgumentCheck` を加える。
- `src/validated.rs` — Cの並びと検査の記録を引く入口を加える。`uses_c_int` で、Cの並びの長さの型と、Cの整数型を含む型を数える。
- `src/cnames.rs` — 中継関数、長さの検査の補助関数、NULの検査の補助関数（`StringNames.c_string`）、`str` のバイト列の記述子を作る補助関数（`StringNames.bytes_view`）の名前を割り当てる。
- `src/codegen.rs`:
  - `format_signature` で、下ろし方を持つ外部C関数のプロトタイプを `extern_calls` に任せる。
  - 呼び出しの描画で、その外部C関数を中継関数へ向ける。
  - `render_expression_with` で、記録した実引数の値を包む。
  - `needs_trap` に新しい補助関数を足す。補助関数を出す位置を決める。
- `src/codegen/propagation.rs` — `evaluate_expression` の計画がある分岐でも、同じ包みを付ける。
- `src/codegen/casts.rs` — 範囲検査の条件式を返す `cast_condition` を加える（`range_checks` と `c_int_cast_check` を選ぶだけ）。
- `src/codegen/strings.rs` — `StringHelperNeeds` に `c_string` を加え、NULの検査の補助関数を出す。
- `src/codegen/sequencing.rs`、`src/codegen/subslices.rs` — `StrBytes` の借用と部分範囲を描く。`subslices.rs` は、式の値の経路（`subslice_base_capture`・`subslice_result`）と、後置 `?` の文の経路（`evaluate_subslice`）の両方で、基底が `str` の場合を扱う。
- 既存のテストの期待値:
  - 外部C関数のスライスの拒否の文言を固定したテスト（`tests/readonly_array_slices.rs:102`、`tests/extern_scalar_references.rs:110`、`tests/extern_repr_c_references.rs:269`、`src/semantic/mutable_array_slices.rs:257`）を、長さの仮引数がない場合の新しい文言へ更新する。`#[export]` の行は変えない。
  - `tests/c_scalar_types.rs` の `array_and_tuple_elements_reject_c_int`（`:240`〜`:246`）は、ローカル変数の配列と `&[T]` の要素で12の型を全て拒否すると固定している。`c_char` の行を受け付けに直し、ほかの11の型は拒否のまま残す。
  - 外部C関数の `str` の仮引数の拒否を固定したテスト（`tests/c_scalar_types.rs:174`〜`:185`、`tests/repr_c_structs.rs:562`〜`:572`）は、外部C関数の行を受け付けに直す。`#[export]` と `[i32; 2]` の行は拒否のまま。
  - `tests/extern_repr_c_references.rs:267`〜`:270` の `&[S]`・`&mut [S]` は、長さを求める診断と要素型の診断の2つになる。
- `tests/c_interop/scenarios/buffer_checksum.cyt`、`buffer_fill_letters.cyt` — 「仮の構文」のコメントを消す。
- `tests/c_interop/completed-specs.txt`、`docs/C_INTEROP_ACCEPTANCE.md` — `c-buffers-and-strings` を完了にし、2つのシナリオを必須にする。
- `tests/run_compact.ps1`、`tests/test_output_contract.ps1` — `c-buffers-and-strings`・`msvc-c-buffers-and-strings` の段を加え、段の並びと件数の契約を同じ変更で更新する。
- `.github/workflows/ci.yml` — `c-float-boundary` と同じ位置で、Ubuntuの構成とMSVCのランナーを実行する。
- `.kiro/steering/tech.md` — 標準検証の段の一覧と数を更新する。
- `docs/LANGUAGE_SPEC.md` — 外部C関数の対応表、バッファと文字列の節、`&s.bytes`、バイトリテラル、Cの整数型を使える位置、`str` の変換の記述を更新する。

## System Flows

`buffer_checksum` の `cia_checksum(&data[1..4])` の生成は次の形になる（名前は説明用）。

```mermaid
sequenceDiagram
  participant Caller as 呼び出し側の式
  participant Check as 長さの検査
  participant Thunk as 中継関数
  participant C as cia_checksum
  Caller->>Caller: 部分範囲の検査と記述子の作成
  Caller->>Check: 記述子
  Check-->>Caller: len が size_t に収まれば同じ記述子 収まらなければ停止
  Caller->>Thunk: 検査済みの記述子
  Thunk->>C: data と size_t の len
  C-->>Thunk: unsigned int
  Thunk-->>Caller: 戻り値
```

```c
extern unsigned int cia_checksum(const u8 *data, size_t len);
static inline cytlus_slice_u8_ro cytlus_length_slice_u8_ro_size_t(cytlus_slice_u8_ro v) {
    if (/* cast_condition(i64 → size_t, v.len) */) { cytlus_trap(); }
    return v;
}
static inline unsigned int cytlus_extern_cia_checksum(cytlus_slice_u8_ro data) {
    return cia_checksum(data.data, (size_t)data.len);
}
/* 呼び出し: cytlus_extern_cia_checksum(cytlus_length_slice_u8_ro_size_t(<部分範囲の式>)) */
```

名前とメンバー名（`data`・`len`・`bytes`）は説明用で、実際は `cnames.rs` が登録した名前（スライスの `slice_members()`、`StringNames` の `bytes`・`len` など）を使う。

- 長さの型への変換が検査を要しない組（`i64`）では、包みを付けない。
- `str` の仮引数は `cytlus_str_c_string(<str の式>)` で包み、中継関数で `(const char *)s.bytes` を渡す。
- 包んだ実引数は停止し得る式になる。そのため、それより前の停止し得る実引数は既存の規則で一時変数へ退避され、それより後の実引数は検査の後に評価される。

## Requirements Traceability

| 要件 | 概要 | 実現する箇所 |
|---|---|---|
| 1.1 | スライスと長さの宣言を受け付け | `parse_function_params` の属性、`split_extern_parameters`、`parameter_type_syntax_with`、`validate_abi_type` |
| 1.2 | 長さを除いた順に実引数 | `RawSignature` から長さを除く。呼び出しの型付けは変えない |
| 1.3 | 先頭のポインターと要素数を宣言の位置で渡す | `ExternCLayout`、中継関数 |
| 1.4 | `&[T]` は `const`、`&mut [T]` は非 `const` | 記述子の `data` の型、`extern_parameter_declarations` |
| 1.5 | 長さ0でも非NULL | 既存の記述子の作り方（配列のmember、`data + start`）。実行テストで確認 |
| 1.6 | 宣言した型で長さを渡す | `ExternCParameter::Length { ty }`、中継関数の `(L)p.len` |
| 1.7 | 長さが収まらなければ評価時点で停止 | 長さの検査の補助関数、評価の計画の `expression` |
| 1.8 | 複数のスライス、長さは前後どちらでも | `split_extern_parameters` の対応付け |
| 1.9 | 既存のスライスの作り方を受け付け | `type_slice_argument`（変更なし） |
| 1.10 | 左から右へ各1回 | 包みを実引数の値に含める、既存の `OrderedValues` |
| 1.11 | 重なる借用の拒否 | 既存の参照の重なりの検査（変更なし） |
| 2.1 | 長さのないスライスを拒否 | `split_extern_parameters` |
| 2.2 | 名前がスライスを指さない | `split_extern_parameters` |
| 2.3 | 1つのスライスに複数の長さ | `split_extern_parameters` |
| 2.4 | 属性の重複と名前の個数 | `parse_parameter_attribute` |
| 2.5 | 長さの型が整数でない | `split_extern_parameters` の長さの型の検査 |
| 2.6 | 外部C関数以外の属性 | `parse_function_params` の属性の受け付けの区分 |
| 2.7 | ほかの属性 | `parse_parameter_attribute` |
| 2.8 | 長さの実引数も書いた | 既存の実引数の個数の検査（長さを除いた期待値） |
| 2.9 | 要素型の制限 | `validate_abi_type` のスライスの分岐 |
| 2.10 | `#[export]` のスライスと `str` | 既存の診断（`parameter_type_syntax_with`、`validate_abi_type`） |
| 3.1 | `str` の仮引数を `const char*` で宣言 | `validate_abi_type`、`extern_parameter_declarations` |
| 3.2 | NULが続く領域の先頭を渡す | `str` の前提、中継関数の `(const char *)p.bytes` |
| 3.3 | 0のバイトで停止 | NULの検査の補助関数、評価の計画の `expression` |
| 3.4 | 空の文字列 | リテラルの記憶域。実行テストで確認 |
| 3.5 | `str` の戻り値を拒否 | 既存の `validate_abi_type` の戻り値の分岐 |
| 3.6 | `&str`・`&mut str` を拒否 | 既存の `parameter_type_syntax_with` の診断 |
| 3.7 | `str` に長さを結び付けたら拒否 | `split_extern_parameters` |
| 4.1 | `&s.bytes` を `&[u8]` として渡す | `str` の場所の判定、`ReferenceArgumentKind::StrBytes` |
| 4.2 | `&s.bytes[a..b]` | `SubsliceSource::StrBytes`、既存の範囲検査 |
| 4.3 | 通常・汎用・メソッド・外部C関数で受け付け | 借用の種類は呼び出し先によらない |
| 4.4 | `s` の共有の借用として重なりを検査 | 借用の経路を `s` の場所で作る |
| 4.5 | `&` なしの `s.bytes` | `type_member_access`・部分範囲の型付けの診断 |
| 4.6 | 1バイトを指す | 添字の型付けの診断 |
| 4.7 | `&mut s.bytes` | 実引数の型付けの前の `.bytes` の判定（仮引数のアクセスによらない） |
| 4.8 | 場所でない `str` | 実引数の型付けの前の `.bytes` の判定（リテラル、呼び出しの結果、定数） |
| 4.9 | 実引数以外の位置 | 既存の診断（変更なし） |
| 5.1 | 印字可能ASCIIの1文字 | `read_byte_literal` |
| 5.2 | 6つのエスケープ | `read_byte_literal` |
| 5.3 | 中身の誤り | `LexErrorKind::InvalidByteLiteral` |
| 5.4 | 閉じない | `LexErrorKind::UnterminatedByteLiteral` |
| 5.5 | `u8` の整数リテラルと同じ意味 | 接尾辞 `u8` の整数トークン |
| 5.6 | 他の型の位置で不一致 | 既存の接尾辞の型の固定 |
| 5.7 | 識別子 `b` は変えない | `b` の直後が `'` のときだけ読む |
| 6.1 | ローカル変数の `c_char` の配列 | `LocalArrayElement`、配列リテラルの値の型の検査 |
| 6.2 | スライスの要素の `c_char` | `SliceElement` |
| 6.3 | C側の書き込みを読める | 中継関数が記述子の `data` を渡す。実行テストで確認 |
| 6.4 | `&frame[i]` を `&c_char` へ | 既存の `ExternReferenceTarget` と参照の経路。Rustテストと実行テストで確認 |
| 6.5 | `as` の変換の規則 | 既存の `type_cast`・`cast_helper`。要素からの変換をRustテストと実行テストで確認 |
| 6.6 | 演算と `match` の制限 | 既存の演算子の診断、`check_match_subject` の拡張 |
| 6.7 | ほかのCの整数型は拒否 | `resolve_named` で `c_char` だけを通す |
| 6.8 | 既存のスカラーの許可位置を維持し、対象外の位置は拒否 | `allows_c_int()`、外側の位置を引き継がない `ArrayElement`、既存の値の型の検査、`for` の拒否 |
| 7.1 | ヘッダーと型が適合するC | プロトタイプの綴り。実行テストで独立の宣言を取り込んでコンパイル |
| 7.2 | freestandingで標準Cライブラリを呼ばない | 補助関数はループと比較だけで書く |
| 7.3 | 使わないプログラムの生成Cは同じ | 下ろし方を持たない外部C関数と、新しい記録のない本体では生成の経路が変わらない |
| 7.4 | 2つの合格シナリオを全環境で必須 | `completed-specs.txt`、合格条件のランナー、CI |
| 7.5 | 専用のテストで `str` と停止 | `tests/c_buffers_and_strings/` |
| 7.6 | 言語仕様の文書 | `docs/LANGUAGE_SPEC.md` |

## Components and Interfaces

| Component | Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| バイトリテラル | 字句 | `b'A'` を接尾辞 `u8` の整数トークンにする | 5.1〜5.7 | 整数リテラルの接尾辞（P0） | Service |
| 仮引数の属性 | 構文 | `#[length_of(名前)]` を読み、誤用を診断する | 1.1、2.4、2.6、2.7 | `parse_function_params`（P0） | Service |
| Cの仮引数の並び | 意味解析 | 長さを結び付け、呼び出し側のシグネチャから除く | 1.1〜1.3、1.6、1.8、2.1〜2.3、2.5、3.7 | `RawSignature`（P0）、統合（P1） | Service、State |
| 型の位置 | 意味解析 | スライス・`str`・`c_char` を書ける位置 | 1.1、1.4、2.9、2.10、3.1、3.5、3.6、6.1、6.2、6.7、6.8 | `resolve_type`（P0）、`validate_abi_type`（P0） | Service |
| 実引数の検査の記録 | 型付け | 長さとNULの検査を実引数ごとに記録する | 1.7、1.10、3.3 | 呼び出しの型付け（P0）、評価順序（P0） | State |
| `str` の借用 | 型付け | `&s.bytes`・`&s.bytes[a..b]` と誤用の診断 | 4.1〜4.9 | `type_slice_argument`（P0）、参照の経路（P0） | Service |
| `c_char` の値の検査 | 型付け | 配列リテラルを通し、`match`・`for` を拒否する | 6.1、6.6、6.8 | 値の型による検査（P1） | Service |
| 外部呼び出しの生成 | 生成 | プロトタイプ、中継関数、検査の補助関数、包み | 1.3〜1.7、3.1〜3.4、6.3、7.1〜7.3 | `c_type`（P0）、`casts.rs` の条件式（P0）、停止の入口（P0） | Service |
| 実行テスト | テスト | 5環境でC側から受け渡しと停止を照合する | 1.3、1.5、1.7、1.8、1.10、3.2〜3.4、4.1、4.2、6.3、7.1、7.2、7.5 | ランナーの補助（P1） | Batch |

### 字句: バイトリテラル（`src/lexer.rs`、`src/token.rs`）

**Responsibilities & Constraints**

- 識別子の分岐で、読もうとする文字が `b` で、その次の文字が `'` のときだけ `read_byte_literal` に進む。`b` に別の文字が続く識別子（`b`・`bx`・`ab`）は今までどおり識別子になる（5.7）。
- `b'` の後を、エスケープでない `'`・改行・ファイル末尾のいずれかまで読む。
  - `'` で閉じたとき、中身を判定する。印字可能ASCII（0x20〜0x7E）で `'` と `\` を除く1文字なら、その文字のコード（5.1）。`\n`・`\r`・`\t`・`\\`・`\'`・`\0` なら、対応するバイト値（5.2）。
  - それ以外は `InvalidByteLiteral` とし、リテラル全体（`b` から閉じの `'` まで）の位置で報告する（5.3）。対象は、空・2文字以上・印字できない文字（生のタブを含む）・ASCII以外・上記以外のエスケープ。
  - `b'''` は空のリテラルの後に `'` が続く形なので、3つ目の `'` までを1つのリテラルとして読み、エスケープしない `'` として1回だけ報告する。
  - 改行かファイル末尾に達したら `UnterminatedByteLiteral` とし、`b` から読んだ位置までを報告する（5.4）。
- 成功したら `TokenType::Int(ParsedIntegerLiteral { radix: Decimal, magnitude: 値, suffix: Some(IntegerSuffix::U8) })` を返す。トークンの字面は `b'A'` のまま残す。

```rust
// src/token.rs
pub enum LexErrorKind {
    // 既存の列挙子 …
    InvalidByteLiteral(ByteLiteralProblem),
    UnterminatedByteLiteral,
}
pub enum ByteLiteralProblem { Empty, TooLong, NotPrintable, NotAscii, UnescapedQuote, UnknownEscape(char) }
```

- 文言: `` invalid byte literal: {problem}; write one printable ASCII character or one of \n \r \t \\ \' \0 `` と `` unterminated byte literal: expected a closing `'` on the same line ``。
- 型付け、定数の評価、パターン、生成は、接尾辞 `u8` の整数リテラルの経路をそのまま通る（5.5、5.6）。たとえば `let x: i32 = b'A';` は既存の `` expected `i32`, found `u8` `` になる。

### 構文: 仮引数の属性（`src/ast.rs`、`src/parser.rs`）

```rust
// src/ast.rs
pub struct LengthOf {
    pub target: Identifier, // 括弧の中の名前
    pub span: Span,         // `#` から `]` まで
}
pub struct Parameter {
    pub mut_span: Option<Span>,
    pub pattern: Pattern,
    pub param_type: TypeSyntax,
    pub length_of: Option<LengthOf>,
}

// src/parser.rs
enum ParameterAttributes { Allowed, Rejected }
fn parse_function_params(&mut self, allow_patterns: bool, attributes: ParameterAttributes) -> PResult<Vec<Parameter>>;
fn parse_parameter_attribute(&mut self) -> PResult<(String, Option<Vec<Identifier>>, Span)>;
```

- 各仮引数の前で、`#` がある間は属性を読む。中身は `#[名前]` か `#[名前(識別子, ...)]` に限る。それ以外の字句は既存の構文エラー。
- `ParameterAttributes::Allowed` を渡すのは、外部C関数の見出し（`parse_extern_function` から）だけである。通常の関数、`#[export]`、メソッド、トレイトのメソッド、無名関数は `Rejected` とし、属性ごとに `` parameter attributes are only allowed in `extern "C"` function declarations `` を属性の位置で報告する（2.6）。読み捨てて解析を続ける。
- `Allowed` のとき、属性ごとに次の順で判定し、属性の位置で報告する。報告しても解析は続け、その属性は `length_of` に入れない。
  1. 名前が `length_of` でない: `` unsupported parameter attribute `{name}` ``（2.7）。
  2. 同じ仮引数の2つ目の `#[length_of]`: `` duplicate `#[length_of]` attribute ``（2.4）。
  3. 括弧がない、名前が0個または2個以上: `` `#[length_of]` takes exactly one parameter name ``（2.4）。
- 既存の宣言の属性（`#[export]` など）の構文と診断は変えない。

### 意味解析: Cの仮引数の並び（`src/semantic/extern_buffers.rs`）

```rust
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExternCParameter {
    /// 呼び出し側の index 番目の実引数。スライスは先頭のポインター、`str` は `const char *` になる。
    Argument(usize),
    /// 呼び出し側の index 番目のスライスの要素数を、宣言した型で渡す。
    Length { slice: usize, ty: ResolvedType },
}

/// 宣言の順（= Cの仮引数の順）に並べる。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExternCLayout {
    pub(crate) parameters: Vec<ExternCParameter>,
}

pub(super) struct SplitParameters {
    /// 呼び出し側の仮引数になる、宣言の仮引数の番号。
    pub(super) visible: Vec<usize>,
    /// 長さの仮引数かスライスの仮引数があるときだけ作る。
    pub(super) layout: Option<ExternCLayout>,
}

pub(super) fn split_extern_parameters(
    params: &[Parameter],
    abi: Option<FunctionAbi>,
    diagnostics: &mut Vec<Diagnostic>,
) -> SplitParameters;
```

- 呼ぶ場所は `RawSignature` を作る1か所（`src/semantic.rs:426` の手前）。`collect_params` は宣言の全仮引数で行い、長さの仮引数の名前も既存の名前の検査を受ける。`RawSignature.params` には `visible` の仮引数だけを入れる。そのため、通常の経路と汎用の経路の両方で、`FunctionSignature.params` は呼び出し側が渡す仮引数だけになる（1.2、2.8）。
- `abi` が `External` でないときは、`visible` を全仮引数、`layout` を `None` にする。属性の誤用は構文の段で報告済みである。
- 判定は型の構文だけで行う。
  - スライスの仮引数: 型が `&[T]` か `&mut [T]`。
  - `str` の仮引数: 型が修飾なしの `str`。
- 各 `length_of` の対象を、同じ宣言の仮引数の名前で引く。報告する誤りと位置は次のとおり。
  - 対象が `str` の仮引数: 属性の位置に `` `str` parameters are passed as NUL-terminated strings and cannot have a length parameter ``（3.7）。
  - 対象がない、またはスライスでない: 属性の位置に `` `#[length_of({name})]` must name a slice parameter of the same declaration ``（2.2）。自分自身を指す場合も含む。
  - 同じスライスへの2つ目以降: その属性の位置に `` slice parameter `{name}` already has a length parameter ``（2.3）。
  - 長さの型が、修飾も型引数もない名前で、`primitive_type` が固定幅整数か `CInt` を返す型でない（参照・スライス・配列・構造体を含む）: その仮引数の型の位置に `` a length parameter must have a fixed-width integer or C integer type ``（2.5）。
  - 結び付いた長さのないスライス: そのスライスの仮引数の型の位置に `` slice parameter `{name}` of an external C function needs a length parameter marked `#[length_of({name})]` ``（2.1）。
- 誤りのない宣言では、宣言の順に `Argument(呼び出し側の番号)` か `Length { slice, ty }` を並べる。長さの仮引数はスライスの前にも後にも置ける（1.8）。長さの型は `primitive_type` の結果を使う。
- 誤りがあっても `visible` は作り、本体のない外部C関数の呼び出しの型付けを続けられるようにする。その宣言の `layout` は作らず、生成へは進まない（診断があるので）。

**State**: `RawFunctions` が `extern_layouts: HashMap<FunctionId, ExternCLayout>` を持つ。通常の経路と汎用の経路の両方が、この表を `ResolvedGlobals` と `SemanticModel` へそのまま写す（`nullable_opaque_returns` と同じ運び方）。

**統合**: `validate_and_merge_fixed_names` は、同じ固定名の外部C関数を統合する条件を「`FunctionSignature` が等しい」から「`FunctionSignature` と `extern_layouts` の項目（ないことを含む）が等しい」に変える。長さの型か位置だけが違う宣言は、既存の `conflicting signature` の診断になる。

### 意味解析: 型の位置（`src/semantic.rs`、`src/semantic/generic_types.rs`）

**スライスと `str` の仮引数**

- `parameter_type_syntax_with` は、`abi == Some(External)` のときスライスの参照先を受け付け、`TypePosition::SliceTarget(access)` を返す。`#[export]` は今までどおり `slice parameters cannot be used at the external C boundary`（2.10）。
- `validate_abi_type` に次の分岐を加える。
  - `External` の仮引数の `Slice { element, .. }`: 要素が `Int` か `CInt(Char)` なら受け付ける。それ以外は `` external C slice elements must be fixed-width integers or `c_char` ``（2.9）。
  - `External` の仮引数の `Str`: 受け付ける（3.1）。
  - 戻り値の `Str`、`#[export]` の `Str` と `Slice`: 既存の既定の文言のまま拒否する（3.5、2.10）。
- `&str`・`&mut str` は、`parameter_type_syntax_with` の既存の `references cannot be used at the external C boundary` で拒否される（3.6）。

**`c_char` の位置**

```rust
pub(crate) enum TypePosition {
    // 既存の列挙子 …
    /// ローカル変数の型の注釈の中にある配列の要素。
    LocalArrayElement,
    /// スライスの要素。
    SliceElement,
}
impl TypePosition {
    pub(crate) const fn allows_c_char_element(self) -> bool; // LocalArrayElement | SliceElement
}
```

- `resolve_type` の配列の分岐は、外側の位置が `LetAnnotation` か `LocalArrayElement` のとき要素を `LocalArrayElement` で解決し、それ以外は今までどおり `ArrayElement` で解決する。入れ子の `[[c_char; 4]; 2]` も、ローカル変数の注釈の中なら通る（6.1）。
- スライスの分岐は要素を `SliceElement` で解決する。スライスの要素の中の配列は `ArrayElement` になり、`c_char` を通さない。
- `resolve_named` は、`CInt(Char)` を `allows_c_int() || allows_c_char_element()` の位置で受け付ける。ほかのCの整数型は、新しい2つの位置でも既存の `c_int_position_diagnostic` で拒否する（6.7）。
- `tuple_position_allowed` と、汎用の経路の同じ判定（`generic_types.rs:485`・`:639`・`:747`）は、新しい2つの位置を `ArrayElement` と同じに扱う。
- 通常の関数・汎用関数・メソッドの `&[c_char]`・`&mut [c_char]` は、`SliceTarget` から `SliceElement` を通って受け付けられる（6.2）。外部C関数・公開関数のABIと単体のローカル変数は、従来どおり `allows_c_int()` が許可する。通常・汎用関数の値の仮引数と戻り値、固定長配列への参照、構造体のフィールド、タプルの要素、列挙型のペイロード、型引数、`const`、無名関数の仮引数には、追加した許可位置を適用しない（6.8）。

### 型付け: 実引数の検査の記録（`src/semantic/typing.rs`、`src/semantic/evaluation.rs`）

```rust
// src/types.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExternArgumentCheck {
    /// 記述子の len（i64）が長さの型に収まるかを確かめる。
    Length { slice: ResolvedType, length: ResolvedType },
    /// `len` バイトに値0がないかを確かめる。
    CString,
}
```

- 呼び出し先が外部C関数で、`index` 番目の仮引数の型が `Slice` のとき、`ExternCLayout` の `Length { slice: index, ty }` を引く。`CastPlan { source: i64, target: ty }.needs_check()` が真なら、実引数の式の位置に `Length` を記録する。偽（`ty` が `i64`）なら記録しない。
- 仮引数の型が `Str` なら、実引数の式の位置に `CString` を記録する。
- 記録は本体ごとの表（`ExternArgumentTable`、`(Span, ExternArgumentCheck)` の列）に置き、`SemanticModel::extern_argument_check_at(span)` で引く。生成側は既存の他の計画と同じく `self.body().extern_argument_check_at(site)`（`src/codegen.rs:897` の `body()`）で引き、評価の計画は自分の本体の `SemanticModel` から引く。`ValidatedProgram` の `body_at(span)`（`src/validated.rs:351`）はトップレベルの具体関数しか引けず、無名関数の本体と汎用関数の実体の記録を取りこぼすので、そこには入口を置かない。
- 呼び出し先は、別モジュールの同名の宣言を統合した後の正規化したID（`canonical_function`）で引く。`ExternCLayout`、中継関数、検査の記録の対象は全てこのIDを鍵にする（`nullable_opaque_return` と同じ。`src/validated.rs:695`）。
- 停止し得るかの判定は、計画を作る側と、計画を検証する側の両方で同じ結果にする。
  - 計画を作る側: 計画の `expression`（`src/semantic/evaluation.rs:895`）が実引数ごとに停止し得るかを返す。識別子・文字列リテラル・修飾名（`:942`〜`:949`）や `ReferenceArgument`（`:950`）の分岐は `intrinsic_sensitive` を通らずに判定する。そこで分岐ごとではなく、`expression` の戻り値全体にこの表の記録の有無（`extern_check_sensitive`）を論理和で加える。`f(s, g())`・`f("a\0b", g())`・`f(g(), s)` のように `str` の実引数を識別子やリテラルで書いた場合も、検証側と同じ分類になる。
  - 検証する側: `validate_blocks`（`:2347`）は毎回のコンパイルで動き、`intrinsic_sensitive_spans`（`:2651`）が集めた位置から、退避すべき実引数を計算して実際の計画と比べる（`:2022` の `assert_eq!`）。そのため、`intrinsic_sensitive`（`:421`）の先頭でもこの表を引き、記録がある式（`ReferenceArgument`、識別子、リテラルなど種類によらない）を停止し得るとする。
  - 判定は1つの関数 `extern_check_sensitive(model, span)` にまとめ、両方から呼ぶ。
- これで既存の `values` が、検査を含む実引数より前の停止し得る実引数を退避し、後の実引数を検査の後に評価させる（1.7、1.10、3.3）。退避の計画の形は変えない。
- 外部C関数の呼び出しの実引数の型付け・借用の記録・重なりの検査は、通常の関数と同じ経路のまま（1.9、1.11）。

### 型付け: `str` の借用（`src/semantic/typing.rs`、`src/types.rs`）

```rust
// src/types.rs
pub enum ReferenceArgumentKind { /* 既存 … */ StrBytes }
pub enum SubsliceSource { /* 既存 … */ StrBytes }

// src/semantic/typing.rs
/// `object` を1回だけ型付けした結果。
struct TypedMember<'a> { object: &'a Expression, object_type: ResolvedType }
/// `X.bytes` の形なら X を型付けして返す。それ以外の形では何も型付けしない。
fn type_bytes_object<'a>(place: &'a Expression, cx: &mut TypingContext<'_>) -> Option<TypedMember<'a>>;
/// 型が分かったオブジェクトのメンバーを型付けする。今の `type_member_access` の後半を切り出したもの。
fn type_member_of(chain: Span, object: &Expression, object_type: ResolvedType, member: &Identifier, cx: &mut TypingContext<'_>) -> TypeResult;
```

**1回だけの型付け**: `type_member_access` を、`object` の型付け（`slice_place_type`）と、型が分かった後のメンバーの型付け（`type_member_of`）に分ける。`.bytes` の形を扱う全ての箇所は、`object` を1回だけ型付けし、その型で分岐する。

- 型が `Str`: `str` のバイト列として扱う。`view`（`X.bytes` の位置）を `StringTable.byte_views` に記録する。
- それ以外（構造体のフィールド `bytes` など）: 同じ型で `type_member_of` を続ける。`reference_place` へは `typed: Some(メンバーの型)` で渡し、場所をもう一度型付けさせない。これは `check_iterator_receiver`（`typing.rs:3235`）と同じ渡し方である。`&p.bytes` や `&packets[i].bytes` は今までどおり配列の借用になる。

生成と評価の計画は `byte_views` の記録だけで見分け、構文の形では判断しない。

**実引数の `&X.bytes`・`&X.bytes[a..b]`**: 実引数の型付け（`typing.rs:2953` の `match`）の前で判定する。今の `match` は、仮引数とのアクセスの不一致（`:2961`）や参照でない仮引数（`:2953`）を先に報告するので、その前に置かないと要件4.7・4.8の文言にならない。場所（部分範囲ならその基底）が `.bytes` の形なら、`type_bytes_object` で `object` を型付けし、次の順に判定する。

1. `object` が場所でない（リテラル、呼び出しの結果など）か、定数の名前（`const S: str`）で、型が `Str`: `` bind the `str` to a variable before borrowing its bytes ``（4.8）。定数は `reference_place` の `reject_place` より前にここで扱う。
2. 型が `Str` で、借用が `&mut`: `` the bytes of a `str` cannot be modified ``（4.7）。仮引数のアクセスによらない。`s` が `let mut` でも同じ。
3. 型が `Str` で、仮引数がスライスでない: `` expected `{declared}`, found `&[u8]` ``。
4. 型が `Str` で、仮引数のスライスの要素型が `u8` でない: 既存の `` expected `{destination}`, found `&[u8]` ``。
5. 型が `Str` で、それ以外: `reference_place` を `object`（`s` の場所）について、共有で `typed: Some(Str)` を渡して呼ぶ。経路と添字のanchorは `s` のものになり、`&mut s` などとの重なりは既存の規則で検査される（4.4）。種類は、範囲がなければ `StrBytes`（4.1）、あれば `Subslice { source: StrBytes }` とする（4.2）。範囲の検査は元を `Slice { access: Shared }` と同じに扱う。定数の負の位置と逆転は型付けで拒否し、長さを超える位置は実行時に停止する。部分範囲の候補（`SubsliceCandidate`）の `base` は、`object` の位置と `Str` の型にする。
6. 型が `Str` でない: 既存の経路へ戻す。そのとき、型付け済みの結果を上の「それ以外」のとおり `typed` で渡す。

- 呼び出し先が通常の関数・汎用関数・メソッド・外部C関数のどれでも、`&[u8]` の仮引数へはこの経路を通る（4.3）。
- 誤用の診断:
  - `type_member_of` で `str` の `bytes` を値として使った: `` borrow the bytes of a `str` as `&s.bytes` ``（4.5）。部分範囲の式 `s.bytes[a..b]` を `&` なしで書いた場合も、基底を見て同じ文言にする。
  - 添字の型付けで、配列の側が `.bytes` の形で `object` の型が `Str`（`s.bytes[i]`、`&s.bytes[i]`）: `` index the `str` directly with `s[i]` to read one byte ``（4.6）。どちらも1回だけ報告する。
  - `&s.bytes` を実引数以外に書いた: 既存のスライスの診断（4.9）。
- `reference_place` の `contains_str_projection` による拒否は、`.bytes` 以外の文字列の射影（`&s.len`、`&s[i]`）に今までどおり効く。

### 型付け: `c_char` の値の検査（`src/semantic/typing.rs`、`tagged_unions.rs`、`range_foreach.rs`）

- 配列リテラルの要素の値の型の検査（`typing.rs:5729`）は変更しない。期待する配列型がない場合、`c_char` の `m` を並べた `let a = [m, m];` は、各要素に既存のC整数型の位置の診断を出して拒否する。要素から診断が出なければ `an array literal without a type annotation is unsupported` を出す。注釈のある `let a: [c_char; 2] = [m, m];` は、期待する要素型と個数を確かめる分岐を通る。この2つの入力で拒否と受理を確かめる。
- タプルの要素、無名関数の捕捉、定数の型の既存の検査は `first_c_int` を見るので、`c_char` の配列も拒否される（6.8）。
- `check_match_subject` は、対象の型が `CInt` のときに加え、Cの整数型を含む型（`c_char` の配列）のときも、既存の `match` の診断を出す（6.6）。
- 配列の `for`（`range_foreach.rs`）は、要素の型がCの整数型を含むとき、`c_int_position_diagnostic` を反復する式の位置で報告する（6.8）。
- 要素の読み書き、ローカル変数どうしのコピー、`as` の変換、演算子の拒否は、要素の型が `c_char` の既存の規則で決まる（6.1、6.5、6.6）。`&frame[i]` を外部C関数の `&c_char`・`&mut c_char` へ渡す経路も既存のまま（6.4）。

### 生成: 外部呼び出し（`src/codegen/extern_calls.rs`、`src/codegen.rs`、`src/codegen/strings.rs`、`src/cnames.rs`）

```rust
impl CodeGenerator<'_> {
    /// 下ろし方を持つ外部C関数のプロトタイプの仮引数を、宣言の順に返す。
    fn extern_parameter_declarations(&self, func: FunctionId, params: &[Parameter]) -> Vec<String>;
    /// 中継関数の定義を返す。保持される本体から呼ばれる外部C関数だけに出す。
    fn extern_thunk(&self, func: FunctionId, params: &[Parameter]) -> String;
    /// 長さの検査の補助関数を、(スライスの型, 長さの型) の組ごとに返す。
    fn extern_length_check(&self, slice: &ResolvedType, length: &ResolvedType, trap: &str) -> String;
    /// 記録した実引数の値を、検査の補助関数で包む。記録がなければそのまま返す。
    fn wrap_extern_argument(&self, site: Span, value: CExpr) -> CExpr;
}
```

**下ろし方を持つ外部C関数**: 呼び出し側のシグネチャにスライスか `str` の仮引数がある外部C関数。それ以外の外部C関数は、プロトタイプも呼び出しも今までどおり生成する（7.3）。

**プロトタイプ**（`format_signature` から呼ぶ）: AST の仮引数（長さを含む全て）と `ExternCLayout` を宣言の順に対応させる。`layout` がない（スライスがなく `str` だけ）ときは、仮引数と呼び出し側の番号が一致する。綴りは次のとおりで、型は全て `c_type` を通す。

| 仮引数 | Cの綴り | 例 |
|---|---|---|
| `&[T]` | `const {T} *{name}` | `const u8 *data` |
| `&mut [T]` | `{T} *{name}` | `char *out` |
| 長さ `#[length_of(..)] n: L` | `{L} {name}` | `size_t len` |
| `str` | `const char *{name}` | `const char *text` |
| ほかの値・参照 | 既存の綴り | `i32 x`、`const int *p` |

`u8` は `uint8_t`、`i8` は `int8_t` のtypedefで、保証する5つの環境では `unsigned char`・`signed char` と同じ型になる（`research.md`）。`c_char` は `char`。不透明型はスライスの要素にできないので、`format_const_declaration` の特例はこの表に現れない（1.4、3.1、7.1）。

**中継関数**: 外部C関数ごとに1つ、`static inline` で出す。

```c
static inline R cytlus_extern_NAME(<呼び出し側の仮引数ごとの既存の綴り>) {
    return NAME(<Cの並びの順の式>);   /* R が void なら return を付けない */
}
```

- 仮引数の綴りは、スライスは記述子の型（`cytlus_slice_N`）、`str` は `cytlus_str`、ほかは外部C関数のプロトタイプと同じ綴りとする。仮引数の名前は、`cnames.rs` が外部C関数の仮引数に登録済みの名前（`:2359`）を使う。
- Cの並びの各項目を次の式にする。
  - スライスの `Argument(i)`: `p_i.data`
  - `Length { slice: i, ty }`: `({ty})p_i.len`
  - `str` の `Argument(i)`: `(const char *)p_i.bytes`
  - ほかの `Argument(i)`: `p_i`
- 戻り値の型 `R` は外部C関数のプロトタイプと同じ。NULLを返し得る不透明型の戻り値は、呼び出し側で既存の `convert_nullable_opaque_result` が中継関数の呼び出しを包む。
- 呼び出し側では、`src/codegen.rs:2040` 付近の呼び出しの描画が、関数名を中継関数の名前にする。実引数の描画は既存のまま（不透明型の参照の `*` を含む）とする。
- 中継関数は、プロトタイプを出す外部C関数（`src/codegen.rs:813`〜`:819` の、正規化したIDで `keeps_extern` が真のもの）のうち、保持される本体に呼び出しがあるものだけに出す。位置はプロトタイプの後、関数の定義の前。
- 1引数の呼び出しの長い連鎖をまとめる経路（`render_sequenced_scalar_calls`）は、仮引数がスライス（参照渡し）か `str`（スカラでない）の呼び出しで既存の条件により止まる。中継関数の呼び出しはこの経路に入らない。

**長さの検査の補助関数**:

```c
static inline cytlus_slice_N cytlus_length_slice_N_L(cytlus_slice_N v) {
    if (<cast_condition(CastPlan { source: i64, target: L }, "v.<len>")>) { <trap>(); }
    return v;
}
```

- 条件式は、`src/codegen/casts.rs` に加える `pub(super) fn cast_condition(plan: &CastPlan, value: &str) -> Option<String>` から得る。今の `casts.rs` には共通の入口がなく、固定幅整数の組は非公開の `range_checks`（`<stdint.h>` の境界、条件の列）、Cの整数型を含む組は `c_int_cast_check`（`<limits.h>` と `SIZE_MAX` の境界）が条件式を作る。`cast_condition` はこの2つを選んで1つの条件式にまとめるだけで、`cast_helper` の出力は変えない。検査が要らない組では `None` を返す。
- 組ごとに1つ出す。記録された `Length` の検査があり、その本体が保持されるときだけ出す。
- 置く位置は、スライスの記述子のtypedefより後でなければならない（引数と戻り値が記述子の値なので）。そのため、停止の入口の直後にある既存の補助関数の節（`// Conversion Helpers` など）には置かず、中継関数と同じく関数のプロトタイプの後、関数の定義の前に置く。

**NULの検査の補助関数**（`src/codegen/strings.rs`）: `StringHelperNeeds` に `c_string` を加え、保持される本体に `CString` の記録があるときだけ出す。

```c
static cytlus_str cytlus_str_c_string(cytlus_str v) {
    for (i64 <i> = 0; <i> < v.<len>; <i> = <i> + 1) {
        if (v.<bytes>[<i>] == 0) { <trap>(); }
    }
    return v;
}
```

**包み**: `wrap_extern_argument` は、記録がある位置の値を `cytlus_length_...(値)` または `cytlus_str_c_string(値)` で包む。呼ぶ入口は2つに限る。

- `render_expression_with`: 退避済みの値への置き換えを確かめた後。置き換えが効いたときは包まない（置き換え先は、退避のときに包んだ値である）。
- `evaluate_expression`（`src/codegen/propagation.rs`）: 後置 `?` の計画を持つ式を展開した結果。計画のない式は `render_expression_with` に戻るので、そちらで包む。

どの経路でも、1つの実引数の値は1回だけ包まれる。`render_expression_with` では、`OrderedValues` の計画を描いた結果（`render_ordered_values` が返すコンマ式）を含め、入口が返す値の全体を包む。包む前に値を `in_context(value, CExprContext::AssignmentValue)` に通し、コンマ式（`render_ordered_values`、`subslice_result` が返す `CExprForm::Comma`）が補助関数の引数の中で括弧に入るようにする。包んだ結果は `CExprForm::Postfix` とする。

**停止の入口と取り込み**:

- `needs_trap` に、長さの検査の補助関数を出すことと、`string_needs.c_string` を加える。どちらも既存の停止の入口を呼ぶので、hostedでもfreestandingでも動く。
- 補助関数はループ、比較、メンバーの読み出しだけで書き、`strlen` や `memchr` などの標準Cライブラリの関数を呼ばない（7.2）。
- `uses_c_int` は、保持される外部C関数の `ExternCLayout` の長さの型と、シグネチャ・宣言の型がCの整数型を含むか（`contains_c_int`）を数える。`size_t` が長さにだけ現れるプログラムでも `<stddef.h>` が入る。今あるプログラムには、配列やスライスにCの整数型を含むものがないので、出力は変わらない（7.3）。

**名前**: `cnames.rs` が、中継関数（`cytlus_extern_` を接頭辞とする）、長さの検査の補助関数、`StringNames.c_string` を、既存の補助関数と同じく名前の登録（`NameRegistry`）を通して割り当てる。`cytlus_call_` は既存の一時名（`cytlus_call_spills_u64` など、`src/cnames.rs:224`）が使っているので避ける。登録を通すので、利用者の名前や外部C関数の名前と衝突しない。名前は使う位置があるときだけ登録し、この仕様の機能を使わないプログラムでは名前の割り当てを変えない（7.3）。固定名の外部C関数の名前は変えない。

### 生成: `str` の借用（`src/codegen/sequencing.rs`、`src/codegen/subslices.rs`）

- `render_reference_value` の `StrBytes`: `s` の場所の式を1回だけ書き、補助関数 `cytlus_str_bytes(<s の場所の式>)` に値で渡す。補助関数は `cytlus_str` を受け取り、`&[u8]` の記述子 `{ .<data> = v.<bytes>, .<len> = v.<len> }` を返す。`SharedSliceReborrow` のように場所の式を `.bytes` と `.len` で2回書くと、場所に添字があるとき、添字の式（後置 `?` の計画で退避されない後続の項、`evaluation/propagation.rs:383`）と境界の検査が2回評価される。`SharedSliceReborrow` は識別子の場所だけなので2回書いても問題がないが、`str` の場所は構造体のフィールドや添字の要素であり得る。
  - この補助関数は `&[u8]` の記述子の型を使うので、長さの検査の補助関数と同じく、スライスのtypedefの後に置く。保持される本体に `StrBytes` の借用があるときだけ出し、名前は `StringNames` に登録する。
  - `render_reference_value` は、通常の描画、`OrderedValues` の退避、後置 `?` の `Unary` の分岐（`src/codegen/propagation.rs:756`〜`:784`）のどれからも呼ばれるので、どの経路でも場所の式は1回だけ評価される。
  - 部分範囲は、基底の値を一時変数へ1回だけ退避してから `bytes` と `len` を読む（既存の `subslice_base_capture` と `evaluate_subslice` の形）。
- 部分範囲の基底は、評価の計画で `s` の値（`cytlus_str`）として退避する。`subslice_base_capture` は長さに `base.len`、`subslice_result` はデータに `base.bytes` を使う。範囲の検査と記述子の組み立ては既存の部分範囲と同じ。
- 常に動く検証の `reference_plan_input`（`evaluation.rs:2656`）も、記録がある基底を `object` に読み替えて返す。読み替えないと、`validate_reference_completeness`（`:2243`）が `place_path(s.bytes)`（`references.rs:135` が `Field("bytes")` を足す）と、借用の経路（`s`）を比べて止まる。添字のanchorの照合（`access_path` と `evaluation_candidates.accesses`）も `s` の場所について行う。
- 評価の計画（`evaluation.rs` の `ReferenceArgument` の分岐。今は部分範囲なら `array`、それ以外は `place` を基底にする）、後置 `?`・値の `if`・`let ... in` を含む式の計画（`evaluation/propagation.rs` の `plans()` と `ReferenceArgument` の `PropagationAction`）、生成（`render_reference_argument`、`evaluate_subslice`）は、基底が `StringTable.byte_views` に記録された位置なら、その `object`（`s`）を基底の場所として扱う。添字のanchorと境界の検査は `s` の場所について作る。

### 実行テスト（`tests/c_buffers_and_strings/`）

- **構成**: `c-float-boundary` のランナーと同じく、`-Compiler gcc|clang|msvc`・`-Std`・`-Opt` を受け取り、`tests/test_support/*.psm1` の補助を使う。ケースは `#[export] fn cbs_run() -> i32` を持ち、`vendor.c` の `main` がそれを呼ぶ。
- **コンパイラ設定**: gcc・clangは `run_acceptance.ps1` と同じ `-pedantic-errors` と `-Werror=...` の組、MSVCは `Get-MsvcC11Arguments` を使う。コンパイラの診断の出力そのものを失敗にする判定も、`run_acceptance.ps1` と同じにする（7.1）。
- **型の照合**: 生成Cに `declarations.h` を強制的に取り込んでコンパイルする（gcc・clangは `-include`、MSVCは `/FI`）。`declarations.h` は、`vendor.c` の関数を `const unsigned char *`・`unsigned char *`・`char *`・`const char *`・`size_t`・`int`・`uint8_t` などの本物のCの型で宣言する。綴りが食い違えば、宣言の不一致でコンパイルが止まる（7.1）。
- **freestanding**: `--freestanding` で生成したCを別の翻訳単位とし、gcc・clangでは `-ffreestanding -fno-builtin` を付けてコンパイルする。生成Cに標準Cライブラリの関数の呼び出しがないことも、生成Cの字句で確かめる（7.2）。
- **停止の判定**: hostedは `abort()` による終了で判定する（Windowsは終了コード3、Linuxはシグナル6）。freestandingは `vendor.c` の `cytlus_trap_handler` が印を出して終了コード42で終わる。C側の関数は、呼ばれると印を標準出力に書いてfflushする。ランナーは停止のケースで、停止より後の実引数の印と、呼ばれてはいけない外部C関数の印がないことを確かめる（1.7、3.3）。
- **構成の範囲**: 標準検証ではWindowsのgcc・clangのC11 `-O0`・`-O2` とMSVC。CIではUbuntuのgcc・clangの全規格版と、WindowsのMSVC。保証する5つの環境を全て回す（7.5）。失敗したケースのlogは `target/test-logs/c-buffers-and-strings/` に残す。

## Data Models

### Cの仮引数の並び

宣言 `extern "C" fn f(#[length_of(b)] nb: u8, a: i32, b: &mut [c_char], s: str);` の場合:

| 項目 | 値 |
|---|---|
| 呼び出し側のシグネチャ | `(a: i32, b: &mut [c_char], s: str)` |
| `ExternCLayout.parameters` | `[Length { slice: 1, ty: u8 }, Argument(0), Argument(1), Argument(2)]` |
| プロトタイプ | `extern R f(u8 nb, i32 a, char *b, const char *s);` |
| 中継関数の本体 | `f((u8)p1.len, p0, p1.data, (const char *)p2.bytes)` |
| 実引数の検査 | `b`: `Length { slice: &mut [c_char], length: u8 }`、`s`: `CString` |

### 不変条件

- 全てのスライスの仮引数に、長さの仮引数がちょうど1つ結び付く。長さの仮引数は呼び出し側のシグネチャに現れない。
- 中継関数に渡る記述子の `len` は、長さの型に収まる（検査済み、または検査の要らない `i64`）。`data` は非NULL。
- 中継関数に渡る `str` の `len` バイトに0はなく、`bytes[len]` は0である（`str` の前提）。

## Error Handling

全てコンパイル時の診断で、既存の `Diagnostic::new(message, span)` を使う。実行時の停止は既存の停止の入口（hostedは `abort()`、freestandingは `cytlus_trap_handler`）を使う。

| 状況 | 診断 | 位置 | 要件 |
|---|---|---|---|
| 長さのないスライスの仮引数 | `slice parameter ... needs a length parameter marked #[length_of(...)]` | スライスの仮引数の型 | 2.1 |
| 名前がスライスを指さない | `#[length_of(...)] must name a slice parameter of the same declaration` | 属性 | 2.2 |
| 2つ目の長さ | `slice parameter ... already has a length parameter` | 2つ目以降の属性 | 2.3 |
| 属性の重複、名前の個数 | `duplicate #[length_of] attribute`、`#[length_of] takes exactly one parameter name` | 属性 | 2.4 |
| 長さの型 | `a length parameter must have a fixed-width integer or C integer type` | 長さの仮引数の型 | 2.5 |
| 外部C関数以外の属性 | `parameter attributes are only allowed in extern "C" function declarations` | 属性 | 2.6 |
| ほかの属性 | `unsupported parameter attribute ...` | 属性 | 2.7 |
| 長さの実引数も書いた | 既存の実引数の個数の不一致 | 呼び出し | 2.8 |
| スライスの要素型 | `external C slice elements must be fixed-width integers or c_char` | 仮引数の型 | 2.9 |
| `#[export]` のスライスと `str` | 既存の診断 | 既存 | 2.10 |
| `str` の戻り値、`&str` | 既存の `validate_abi_type`・`parameter_type_syntax_with` の診断 | 既存 | 3.5、3.6 |
| `str` に長さ | `str parameters are passed as NUL-terminated strings and cannot have a length parameter` | 属性 | 3.7 |
| `&` なしの `s.bytes` | `borrow the bytes of a str as &s.bytes` | 式 | 4.5 |
| 1バイトを指す | `index the str directly with s[i] to read one byte` | 式 | 4.6 |
| `&mut s.bytes` | `the bytes of a str cannot be modified` | 借用 | 4.7 |
| 場所でない `str` | `bind the str to a variable before borrowing its bytes` | 借用 | 4.8 |
| バイトリテラルの中身 | `invalid byte literal: ...` | リテラル全体 | 5.3 |
| 閉じないバイトリテラル | `unterminated byte literal: ...` | リテラルの開始から | 5.4 |
| `c_char` の位置、ほかのCの整数型 | 既存の `C integer type ... can only be used at the C boundary and in local variables` | 型または式 | 6.7、6.8 |
| `c_char` の配列の `match` | 既存の `match cannot inspect C integer type ...` | 対象 | 6.6 |
| 長さが収まらない、0のバイト | 実行時の停止 | — | 1.7、3.3 |

## Testing Strategy

### Rustテスト（`tests/c_buffers_and_strings.rs`、`src/lexer.rs` の単体テスト）

- **宣言の受け付け（1.1、1.6、1.8、2.9、3.1、6.2）**:
  - 長さが前・後ろ・2つのスライス、長さの型が8つの固定幅整数型と12のCの整数型の宣言を受け付ける。
  - 要素型が8つの固定幅整数型と `c_char` のスライスを受け付ける。
  - `str` の仮引数を受け付ける。
  - 型引数を持つ宣言を含むプログラムでも、同じ結果になる（汎用の経路）。
- **誤用（2.1〜2.7、2.9、2.10、3.5〜3.7）**: 診断の一覧の各行について、文言と位置を確かめる。
  - 2.6は、通常の関数・汎用関数・メソッド・`#[export]`・無名関数の5つで確かめる。
  - 2.5は、`bool`・`f64`・構造体・`&size_t`・`&[u8]` で確かめる。
- **呼び出し（1.2、2.8、1.9、1.11、4.4）**:
  - 長さを除いた個数で受け付け、長さの実引数を加えると個数の不一致になる。
  - 既存の8つの作り方と再借用の実引数を受け付ける。
  - `f(&mut a, &a)`、`f(&mut a) + a[0]`、`g(&s.bytes, &mut s)` を拒否し、共有どうしは受け付ける。
- **統合**: 長さの型か位置だけが違う同名の外部C関数を別モジュールで宣言すると、`conflicting signature` になる。同じ宣言は統合される。
- **`str` の借用（4.1〜4.9）**:
  - ローカル変数・仮引数・構造体のフィールド・配列の要素・スライスの要素の `str` から借りられる。
  - 通常の関数・汎用関数・メソッド・外部C関数へ渡せる。
  - 構造体のフィールド `bytes`（配列）の `&p.bytes` は、配列の借用のまま。
  - 誤用の5つの診断が1回ずつ出る。4.7は `&mut [u8]` と `&[u8]` のどちらの仮引数へ渡しても同じ文言になる。4.8は文字列リテラル、呼び出しの結果、`const S: str` の3つで確かめる。
  - `&s.bytes[-1..2]`、`&s.bytes[3..1]` を型付けで拒否する（4.2）。
  - 常に動く評価の検証（`validate_blocks`）を通る形をコンパイルし、止まらないことを確かめる: `&s.bytes`・`&s.bytes[a..b]`・`&xs[i].bytes`・`&strs[i()].bytes`、検査のある実引数の後に停止し得る実引数がある外部C関数の呼び出し（`f(&a, g())`、`f(s, g())`）、検査のある実引数の前に停止し得る実引数がある呼び出し（`f(g(), &a)`）、後置 `?` を含む実引数。生成Cで退避の数も確かめる。
  - `&p.bytes`・`&packets[i].bytes`（構造体のフィールドの配列）は今までどおり配列の借用で、場所の型付けは1回だけ記録される（評価の計画の構築が重複で止まらない）。
  - 型引数を持つ宣言（`std.Option` など）を含むプログラムでも、`let buf: [c_char; 6]` と `&[c_char]` の仮引数を受け付け、`#[length_of]` の誤りの診断が1回だけ出る（汎用の経路）。
- **バイトリテラル（5.1〜5.7）**:
  - 字句の単体テストで、95の印字可能文字のうち `'` と `\` を除く93文字と、6つのエスケープの値を確かめる。
  - 誤りの各種類（空・2文字・生のタブ・制御文字・非ASCII・`b'''`・`\x`）を確かめる。
  - 改行とファイル末尾で閉じない場合を確かめる。
  - 識別子 `b`・`b2`・`ab`、`b '` の分割を確かめる。
  - 式・`const`・`match` のパターンと範囲で `65u8` と同じ生成Cになる。
  - `let x: i32 = b'A';` が型の不一致になる。
- **`c_char`（6.1、6.2、6.6〜6.8）**:
  - ローカル変数の注釈・入れ子・注釈のある配列リテラル・添字の読み書き・コピー（`let b = a;`）を受け付け、注釈のない配列リテラルは従来の診断で拒否する。
  - 要素の `as` の変換（`frame[0] as u8`、`b? as c_char`）を受け付ける。要素への演算子（`frame[0] + frame[1]`、`frame[0] == frame[1]`、`-frame[0]`、複合代入）を既存のCの整数型の診断で拒否する（6.5、6.6）。
  - `&frame[i]` を外部C関数の `&c_char`、`&mut frame[i]` を `&mut c_char` へ渡せる。通常関数の同じ呼び出しに `&mut frame` と `&frame[i..j]` を渡すと重なりで拒否する。外部C関数にスライスを渡せるようにしてから、`&frame[i]` と `&mut frame` を渡す形でも重なりによる拒否を確かめる（1.11、6.4）。
  - 要件6.8の各位置（値の仮引数と戻り値、`&[c_char; 6]`、構造体のフィールド、タプル、ペイロード、`id::<c_char>(frame[0])`、`std.Option::<[c_char; 6]>::Some(frame)`、`const`、捕捉、`for`）を拒否する。
  - `c_int` の配列とスライスを拒否する。
  - `c_char` の配列の `match` を拒否する。
- **生成C（1.4、3.1、7.1〜7.3）**:
  - プロトタイプが `extern unsigned int cia_checksum(const u8 *data, size_t len);`・`char *out`・`const char *s` の形になる。
  - 中継関数と検査の補助関数が、使う場合だけ1つずつ出る。
  - `i64` の長さには長さの検査がない。
  - `size_t` が長さにだけ現れるプログラムに `<stddef.h>` が入る。
  - freestandingの生成Cに標準Cライブラリの関数名が現れない。
  - この仕様の機能を使わないプログラムの生成Cは、既存のsnapshotの期待値とE2Eの全ケースで変わらない。

### 実行テスト（`tests/c_buffers_and_strings/run_boundary.ps1`）

C側の関数が受け取った値を照合し、印を出す。

- **スライス（1.3、1.4、1.5、1.6、1.8、6.3、7.1）**:
  - `&a`・`&a[i..j]`・`&xs`・`&xs[i..j]`・再借用の各形で、C側がポインターの内容と要素数を照合する。
  - 長さ0の部分範囲では、C側が `len == 0` と `p == base + i` を確かめる。`base` は有効な全体スライスの先頭、`i` はその先頭から既知の範囲内の位置とする。
  - 長さが前・後ろの宣言と、2つのスライスを持つ宣言を回す。
  - `&mut [c_char]` にC側が書いた値を、呼び出しの後に配列の要素として読む。`u8` の可変スライスも同じ。
  - 長さの型は `size_t`・`c_int`・`u8`・`i64` を回す。
- **長さの停止（1.7、1.10）**:
  - 長さの型 `i8` に128要素のスライスを渡すと停止する。127要素は成功する。
  - 停止のケースでは、後の実引数の呼び出しの印と外部C関数の印が出ない。
  - 前の実引数の印は出る。
  - 後置 `?` を含む実引数と組み合わせても、同じ順序になる。
- **`str`（3.2〜3.4、7.5）**:
  - リテラル・空の文字列・構造体のフィールドと配列の要素に入れた `str` を渡し、C側が `strlen` と内容を照合する。
  - `"a\0b"`・`"\0"`・`"ab\0"` で停止し、後の実引数とC関数の印が出ない。
- **`&s.bytes`（4.1、4.2）**: 全体と部分範囲を、`const unsigned char *` と `size_t` を受け取るC関数で照合する。範囲外の部分範囲で停止する。後置 `?` を含む形（`&s.bytes[a()?..b]`、`&strs[idx()?].bytes`）も照合する。
- **1回だけの評価（4.1）**: `&strs[next()].bytes` と `&strs[a()? + next()].bytes`（`next` はC側の呼び出し回数を数える）を渡し、`next` が1回だけ呼ばれ、境界の検査も1回であることを確かめる。
- **組み合わせ**: 外部C関数の呼び出しを、`defer` の中、無名関数の中、汎用関数の実体の中に書き、検査と中継関数が働くことを確かめる。NULLを返し得る不透明型の戻り値とスライスの仮引数を持つ外部C関数を、中継関数を通して呼び、`Option` で受け取る。別モジュールで同じ外部C関数を宣言し、統合後に中継関数が1つだけ出ることを確かめる。
- **`c_char` の要素（6.4、6.5）**: `&mut frame[i]` を `&mut c_char` のC関数に渡して書き込ませ、読み戻す。`c_char` の要素を、両方の符号で収まる値（0〜127）で `as u8`・`as i8` と往復させる。`c_char` に収まらない値の停止は、`c-scalar-types` の実行テストが `char` の両方の符号で確かめている。要素からの変換が同じ変換の補助関数（`cytlus_cast_c_char_to_u8` など）を呼ぶことは、Rustテストで生成Cを見て確かめる。
- **構成（7.2、7.5）**: 全ケースをhostedとfreestandingで、保証する5つの環境で回す。

### 合格シナリオ（`tests/c_interop/run_acceptance.ps1`）

- `completed-specs.txt` に `c-buffers-and-strings` を加えた状態で、`buffer_checksum`・`buffer_fill_letters` が必須として全構成で通る（7.4）。
- ほかの保留のシナリオは保留のまま。文書の表と記録の照合が通る。

### 既存のテストと文書

- 標準検証の全段、`tests/run_docs.py`、全ての `tests/*/docs.py` を回す。文書の検査は標準検証に入っていないので、別に回す。
- 言語仕様の例は、実行テストのケースの1つとして同じプログラムを回す（7.6）。
- 評価順序の行列（`tests/evaluation_order/`）は変えない。変えないことを、標準検証の `order` 段で確かめる。

## Migration Strategy

既存のプログラムへの影響は次のとおり。

- 長さのないスライスを持つ外部C関数の宣言は、今までの `slice parameters cannot be used at the external C boundary` から、長さを求める診断に変わる。どちらもコンパイルエラーのまま。
- `b'` で始まる字句は、今まで不明な文字の誤りだった。正しいバイトリテラルは受け付けられ、誤ったものはバイトリテラルの診断になる。
- `c_char` のローカル変数の配列とスライスの要素は、今まで拒否されていた。新しく受け付ける。
- それ以外のプログラムの生成Cと診断は変わらない。
