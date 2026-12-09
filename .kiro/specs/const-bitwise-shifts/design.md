# 設計書: 定数式・`const fn`・配列長でのビット演算とシフト演算 (`const-bitwise-shifts`)

## 概要

定数評価サブシステム（`src/semantic/const_eval/`）が既に共有している型付き定数チェック・評価パイプラインに、単項 `~` および二項 `&`・`|`・`^`・`<<`・`>>` を追加する。前段の `src/semantic/typing.rs` はすでに実行時および定数式に対してこれら 6 演算子の型推論・型チェック・リテラル範囲検査・静的シフト量検査（`report_shift_count`）を実行し、`ArithmeticTable`（`bitwise_plan_at` および `plan_at`）へ演算計画を記録している。したがって、コンパイラ本体の変更は定数構文許可・定数 IR lowering（`ir.rs`, `check.rs`）と定数評価器（`evaluate.rs`）の 3 ファイルだけに局所化し、実行時コード生成・パーサー・汎用型解決・到達可能性解析は既存実装をそのまま再利用する。

## Boundary Commitments

- 本仕様が所有する責務は、定数文脈（`const` 初期化式、`const fn` 本体、`[T; 式]` 配列長）における単項 `~` と二項 `&`・`|`・`^`・`<<`・`>>` の構文許可・IR 変換・2 の補数ビット正確な評価・評価時シフト量範囲検査、および既存テスト対照差し替え・仕様書更新・32 構成＋互換検証一式である。
- 既存の `typing.rs` が提供する型推論・異種整数拒否・符号なし単項 `-` 拒否・リテラル範囲検査・静的シフト量検査の順序（`integer_literal_error` → `report_shift_count`）をそのまま信頼して再利用し、二重実装しない。
- `const_eval::prepare` がすべてのコンパイル入口（通常経路・汎用型経路・CLI・単一ソース API・モジュール API・hosted/`--freestanding`）で共有されている性質をそのまま使い、複数モジュール可視性（`pub const` / `pub const fn`）・配列長制約（非整数 `bool`/0/負/`i64::MAX` 超過）・配列全体サイズ上限検査と一貫させる。

### Out of Boundary

- `src/semantic/typing.rs`、`src/parser/const_syntax.rs`、`src/codegen.rs`、`src/codegen/arithmetic.rs`、`src/codegen/bitwise.rs` の変更、および実行時のビット演算・シフト意味論・診断規則の変更。
- `const` 文脈での `as` キャスト、`wrapping_*`・`checked_*` 呼び出し、浮動小数・文字列・配列値・構造体・enum・タプル・参照・代入・複合代入（`&=`/`<<=`/`>>=`）・ループ・再帰・ジェネリック `const fn` の解禁。
- 真偽値に対するビット演算・シフト（`~true`、`true & false`、`1 << true` 等）の許可。
- 新規 CLI フラグ・新規コード生成ヘルパ・実行時ライブラリ依存の追加。

### Allowed Dependencies

- コンパイラ実装の変更は `src/semantic/const_eval/ir.rs`、`src/semantic/const_eval/check.rs`、`src/semantic/const_eval/evaluate.rs` の 3 ファイルに限定する。
- 前段および下流の既存モジュール（`src/semantic.rs`, `src/semantic/typing.rs`, `src/semantic/const_eval.rs`, `src/semantic/const_eval/{index.rs, uses.rs, dependencies.rs, budget.rs, runtime.rs}`, `src/semantic/generic_types.rs`, `src/semantic/generic_types/{globals.rs, instances.rs}`, `src/parser.rs`, `src/parser/const_syntax.rs`, `src/codegen.rs`, `src/codegen/{arithmetic.rs, bitwise.rs}`, `src/creserved.rs`）は既存インターフェースのまま変更せず再利用・参照する。
- テスト・検証基盤は既存 `tests/result_errdefer/run_integration.py` のユーティリティ、オフライン `cargo test`、システム GCC・Clang（C99/C11/C17/C23 × `-O0`/`-O2` × hosted/`--freestanding`）、凍結したベースライン CLI バイナリのみに依存する。

### Revalidation Triggers

- `src/semantic/typing.rs` の `BinaryKind::Bitwise` / `BinaryKind::Shift`、`eval_integer_const`、`report_shift_count`、`ArithmeticTable::bitwise_plan_at` / `plan_at` の記録条件または診断優先順が変更された場合。
- `src/semantic/const_eval.rs` または `src/semantic/const_eval/{index.rs, uses.rs, dependencies.rs, budget.rs, runtime.rs}` の定数パイプライン接続（汎用型経路や配列長エラー文言含む）が変更された場合。
- `src/codegen/bitwise.rs`（`bitwise_helper`）または `src/codegen/arithmetic.rs`（`shift_helper`）の 2 の補数ビット幅折り返し・符号付き算術右シフト・トラップ条件が変更された場合。
- `src/codegen.rs` の `ConstantUse` 展開形式（`INT64_MIN` / `UINT64_C`）や `docs/LANGUAGE_SPEC.md` 内の既存 `<!-- ctfe-guide: shared -->` アンカー、または `tests/compile_time_functions.rs` の未選択枝対照テストが変更された場合。

## アーキテクチャと詳細設計

### 1. 定数構文と型解決との接続（`typing.rs` は無変更）

1. **構文解析と定数構文検査（`src/parser/const_syntax.rs`, `src/semantic/const_eval/check.rs`）**:
   - `Expression::Prefix`・`Expression::Infix` は既存パーサーがすでに `~`、`&`、`|`、`^`、`<<`、`>>` を構文木として構築する。`parser.rs` は括弧 `(expr)` を透過的に外す。
   - `check_syntax`（`src/semantic/const_eval/check.rs:245-333`）を次のように拡張する:
     - `Expression::Prefix { operator, .. }`: `matches!(operator.as_str(), "-" | "!" | "~")` を許可。
     - `Expression::Infix { operator, .. }`: 既存の算術・比較・論理演算子群に `"&" | "|" | "^" | "<<" | ">>"` を追加して許可。
   - これ以外の構文（`Expression::Cast`, `Expression::FloatLiteral`, `Expression::StringLiteral`, `Expression::CompoundAssign` 等）は引き続き `check_syntax` で `"expression is not allowed in a constant context"` として拒否され、`wrapping_*`・`checked_*`・通常/外部/汎用関数呼び出しも引き続き `resolve_callee`（`check.rs:442-482`）で拒否される。
2. **前段の型検査・静的シフト量検査の再利用（`src/semantic.rs:4021`, `src/semantic/typing.rs`）**:
   - `check_root` は `check_syntax` 通過後に `type_constant_expression` を呼ぶ。
   - `typing::resolve_value` は `const` 初期化式および `const fn` 本体の宣言期待型（配列長では `AnyValue`）を用いて、未確定整数リテラルを期待型・相手オペランド・既定 `i32` に解決する。
   - 異種整数型、符号なし単項 `-`、範囲外リテラル、`bool` オペランド、静的シフト量（`eval_integer_const` が扱うリテラルまたは括弧付きリテラル・単項 `-` 付きリテラル）に対する診断および優先順は `typing.rs`（`type_prefix`, `type_infix`, `finalize_operand`, `report_shift_count`）が未選択枝・短絡右辺・未使用定数を含めてそのまま処理する。
   - **重要（型テーブル取得先）**: `typing.rs` は `<<` / `>>` の型を `arithmetic.plan_at(site)` へ記録し、`~` / `&` / `|` / `^`（リテラル由来 `PendingInt` および即時解決の両方）の型を `arithmetic.bitwise_plan_at(site)`（`typing.rs:759, 2256, 2461`）へ記録する（`PendingInt` 経路では `expression_types` には記録されない）。そのため `check.rs::lower`（`555-572`）では型解決列に次を加える:
     ```rust
     let bitwise_type = output
         .arithmetic
         .bitwise_plan_at(site)
         .map(|plan| ResolvedType::Int {
             width: plan.width,
             signed: plan.signed,
         });
     ```
     `saturating_type.as_ref().or(bitwise_type.as_ref()).or_else(|| ...)` の順で取得することで、期待型なし配列長 `[u8; ~0]` や複合式 `(1 << 4) | 2` を含むすべての部分式の `ConstType` が欠落せず解決される。
   - **重要（リテラル畳み込み境界）**: `check.rs::literal`（`484-503`）および `typing::eval_integer_const`（`typing.rs:40-48`）は変更せず単項 `-` と整数リテラルのみを扱う。したがって `~(-128i8)` の内側の `-128i8` は `ConstOp::Literal(-128)` に下がり、外側の `~` が `UnaryOp::BitwiseNot` に下がって評価段へ渡る。`1 / (~(-1i32))` や `-(~2147483647i32)` も同様に `~` を含む部分が評価段で正確に評価される。

### 2. 定数 IR 拡張とビット正確な評価・評価時シフト量検査（`ir.rs`, `evaluate.rs`）

1. **定数 IR 拡張（`src/semantic/const_eval/ir.rs`）**:
   - `UnaryOp` に `BitwiseNot` を追加。
   - `BinaryOp` に `BitwiseAnd`, `BitwiseOr`, `BitwiseXor`, `ShiftLeft`, `ShiftRight` を追加し、`BinaryOp::checked`（`82-101`）で `"&" => Self::BitwiseAnd`, `"|" => Self::BitwiseOr`, `"^" => Self::BitwiseXor`, `"<<" => Self::ShiftLeft`, `">>" => Self::ShiftRight` を対応付ける。
   - `check.rs::lower`（`582-590`）の `Expression::Prefix` 変換で `"-"` → `UnaryOp::Negate`、`"!"` → `UnaryOp::Not`、`"~"` → `UnaryOp::BitwiseNot` とする。
2. **評価順序と非短絡の維持（`src/semantic/const_eval/evaluate.rs`）**:
   - `ConstEvaluator::run` の `ConstOp::Binary`（`230-238`）は左辺 `Visit(*left)` の完了後に `Action::BinaryLeft(op, *right, ty, span)` へ進む。
   - `Action::BinaryLeft`（`261-273`）の短絡条件は `matches!((op, left), (BinaryOp::And, TypedScalar::Bool(false)) | (BinaryOp::Or, TypedScalar::Bool(true)))` のまま維持するため、論理演算 `&&`/`||` のみが短絡し、`&`・`|`・`^`・`<<`・`>>` は必ず左辺を完了評価してから右辺 `Visit(right)` を評価する。左辺が `EvalFailure`（ゼロ除算・算術オーバーフロー・シフト量範囲外等）を返した場合は `run` から即座に `Err` 復帰し、右辺は評価しない。
3. **2 の補数ビット表現変換と演算規則（`evaluate.rs`）**:
   - 複雑度を抑えて可読性を保つため、単一責務の純粋関数を `evaluate.rs` へ設ける:
     - `bit_mask(bits: u32) -> u64`: `if bits == 64 { u64::MAX } else { (1u64 << bits) - 1 }`（`bits == 64` での `1u64 << 64` シフトオーバーフローを回避）。
     - `to_bits(value: i128, bits: u32) -> u64`: `(value as u64) & bit_mask(bits)`。
     - `from_bits(raw: u64, ty: ConstIntegerType) -> i128`: `let masked = raw & bit_mask(ty.width.bits());` に対し、`!ty.signed` なら `i128::from(masked)`、`ty.signed` なら符号ビット `sign_bit = 1u64 << (ty.width.bits() - 1)` が立つとき `i128::from(masked) - (1i128 << ty.width.bits())`、立たないとき `i128::from(masked)`。これにより 8/16/32/64 ビット符号付き・符号なし全値域（`INT64_MIN` 含む）へ一意写像される。
     - `shift_count_out_of_range(span: Span) -> EvalFailure`: `EvalFailure::Arithmetic { span, message: "constant evaluation shift count out of range" }`。
     - `unary`: `(UnaryOp::BitwiseNot, TypedScalar::Integer { value, ty: operand_ty }) => integer(Some(from_bits(!to_bits(value, operand_ty.width.bits()), operand_ty)), ty, span)`。
     - `eval_bitwise(op, left, right, operand_ty) -> i128`: `BitwiseAnd`/`BitwiseOr`/`BitwiseXor` を `to_bits` 上で適用し `from_bits` で返す。
     - `eval_shift(op, left, right, operand_ty, span) -> Result<i128, EvalFailure>`:
       - まず `if right < 0 || right >= i128::from(operand_ty.width.bits()) { return Err(shift_count_out_of_range(span)); }` を検査し、`let shift = right as u32;` を得る（範囲検査により `shift < 64` かつ `u32` 安全変換を保証）。
       - `ShiftLeft`: `Ok(from_bits(to_bits(left, operand_ty.width.bits()) << shift, operand_ty))`（下位 `W` ビット折り返し、実行時 `shift_helper` の `(u64)lhs << rhs` + 符号復元とビット一致）。
       - `ShiftRight`: `if operand_ty.signed { Ok(left >> shift) } else { Ok(i128::from(to_bits(left, operand_ty.width.bits()) >> shift)) }`。Rust の符号付き `i128` に対する `>>` は算術右シフト（負数で上位側 1 埋め＝負方向切り捨て）であり、実行時 `shift_helper`（`arithmetic.rs:191` の `-(-(lhs + 1) >> rhs) - 1`）と全 `i8`/`i16`/`i32`/`i64` 値域（`MIN` 含む）で完全一致する。
   - **実行時パリティおよび後続算術**: 同じ `const fn` を実行時に呼ぶ場合は `src/codegen/bitwise.rs` の `bitwise_helper` と `src/codegen/arithmetic.rs` の `shift_helper` が生成 C で実行され、全有効入力でビット一致し、範囲外シフトは `trap()` / `cytlus_trap_handler()` で停止する。`-(~2147483647i32)` や `1 / (~(-1i32))` 等の後続演算は既存の `unary` (`Negate`)・`binary` (`Divide`) を通過するため既存の `"constant evaluation overflow"` / `"constant evaluation division by zero"` を報告する。

### 3. 配列長・生成 C・既存互換・ドキュメント配置

- **配列長と C 出力（無変更の既存再利用）**: `const_eval::prepare`（`const_eval.rs:131-158`）が評価結果を検証し、`Bool`（`"array length must be an integer"`）・`0`（`"an array type cannot declare zero elements"`）・負数（`"array length must be positive"`）・`i64::MAX` 超過（`"array length cannot exceed i64::MAX"`）および `Err(error)`（`shift_count_out_of_range` 等）を配列長位置へ診断する。配列全体のバイトサイズ上限（`i64::MAX` バイト）と同一値の固定長配列型の等価性（`[i32; 1 << 3]` と `[i32; 8]`）も既存経路で自動保証される。`codegen.rs:1645-1670` が評価済み `ConstantUse` を `INT64_MIN` / `UINT64_C(...)` 等で直接展開するため、定数の実行時初期化や VLA や不要な `const fn` 呼び出しは生成されず、`src/creserved.rs` により `--freestanding` も `<stdint.h>` と `<stdbool.h>` のみ維持する。
- **既存テスト・ドキュメントアンカーの保護**:
  - `tests/compile_time_functions.rs:196` の `"const N: i32 = if true { 1 } else { 1 << 2 };"` は、本仕様後には合法となるため、未選択枝での非対応構文検査をそのまま維持できるよう依然非対応である `"const N: i32 = if true { 1 } else { wrapping_add(1, 2) };"` へ更新する。
  - `docs/LANGUAGE_SPEC.md` の「名前付き定数とコンパイル時関数」節では既存の `<!-- ctfe-guide: shared -->` 抽出ブロックを無変更のまま保ち（`tests/compile_time_functions/run_guide.py` 保護）、その後の説明段落に `& | ^ ~ << >>` の規則・範囲外シフト検査を記述し、独立アンカー `<!-- ctfe-bitwise-guide: registers -->` にビットマスク・2 の冪乗バッファの実行可能例を追記する。

## File Structure Plan

| ファイル | 区分 | 役割 |
|---|---|---|
| `src/semantic/const_eval/ir.rs` | 変更対象 | `UnaryOp::BitwiseNot`、`BinaryOp::{BitwiseAnd, BitwiseOr, BitwiseXor, ShiftLeft, ShiftRight}`、`BinaryOp::checked` の拡張 |
| `src/semantic/const_eval/check.rs` | 変更対象 | `check_syntax` での `~`・`&`・`|`・`^`・`<<`・`>>` 許可、`lower` での `bitwise_plan_at` 参照および `BitwiseNot` lowering |
| `src/semantic/const_eval/evaluate.rs` | 変更対象 | 2 の補数ビット幅変換・ビット演算・算術/論理シフト・非短絡・`shift_count_out_of_range`（`"constant evaluation shift count out of range"`）評価ヘルパ群 |
| `src/semantic.rs`, `src/semantic/typing.rs`, `src/semantic/const_eval.rs` | 無変更（既存再利用） | `type_constant_expression`・`BinaryKind::{Bitwise, Shift}`・`report_shift_count`・`bitwise_plan_at`・`prepare` による配列長/非整数/上限検査・`ConstIndex` |
| `src/semantic/const_eval/{index.rs, uses.rs, dependencies.rs, budget.rs, runtime.rs}`, `src/semantic/generic_types.rs`, `src/semantic/generic_types/{globals.rs, instances.rs}` | 無変更（既存再利用） | 定数・配列長利用収集、循環検出、評価上限、実行時定数置換、汎用型コンパイル経路統合 |
| `src/parser.rs`, `src/parser/const_syntax.rs`, `src/codegen.rs`, `src/codegen/{arithmetic.rs, bitwise.rs}`, `src/creserved.rs` | 無変更（既存再利用） | 括弧透過構文解析、`parse_array_length`、`ConstantUse` の C 定数展開（`INT64_MIN`/`UINT64_C`）、実行時 `shift_helper`/`bitwise_helper`、freestanding ヘッダ維持 |
| `src/semantic/const_eval/{check_tests.rs, evaluate_tests.rs, length_tests.rs}` | 変更対象 | 全 6 演算・全 8 型・極値・推論・未選択枝・短絡非適用・評価時シフト違反・算術違反・配列長境界・非整数拒否の単体テスト追加 |
| `tests/compile_time_functions.rs`, `tests/compile_time_functions/run_guide.py` | 変更対象 / 無変更（再実行） | 196 行目の未選択枝対照を `wrapping_add(1, 2)` へ更新。`run_guide.py` は既存 32 構成回帰でそのまま利用 |
| `tests/const_bitwise_shifts.rs`, `tests/const_bitwise_shifts/{parity.cyt, run_matrix.py, compat.py}` | 新規作成 | 公開 API・通常/汎用経路・マルチモジュール/Unicode・32 構成 C 実行（パリティ＋トラップ＋ガイド抽出例＋負対照）・開始版互換比較 |
| `tests/result_errdefer/run_integration.py` | 無変更（既存再利用） | `digest` / `run` / `save` ユーティリティの再利用元 |
| `.github/workflows/ci.yml` | 変更対象 | Ubuntu CI へ `tests/const_bitwise_shifts/run_matrix.py` 実行を追加 |
| `docs/LANGUAGE_SPEC.md`, `.kiro/steering/roadmap.md` | 変更対象 | 仕様・`<!-- ctfe-bitwise-guide: registers -->` 掲載例・進捗記録の更新 |

## 要件との対応

| 要件 | 設計・実装箇所 | 検証手段 |
|---|---|---|
| 1.1, 1.2 | `check.rs` (`check_syntax`, `lower`), `typing.rs` | 全 6 演算 × 8 整数型の単体テスト・公開 API テスト |
| 1.3, 1.4, 1.5 | `check.rs` (`check_syntax`, `resolve_callee`), `typing.rs` | `bool`/型混在/符号なし `-`/範囲外/未選択枝/短絡右辺/未使用定数/非許可構文の拒否テスト |
| 2.1, 2.2, 2.3 | `ir.rs`, `evaluate.rs` (`unary`, `eval_bitwise`, `eval_shift`, `from_bits`) | `evaluate_tests.rs` での全 8 型・境界値（`~0`, `~MIN`, `1 << 63`, `MIN << 1`, `MIN >> 63`, `-5 >> 1`）検証 |
| 2.4 | `evaluate.rs` (`Action::BinaryLeft`, `eval_shift`) | `&`, `|` 非短絡・右辺エラー/左辺優先エラー検出単体テスト |
| 2.5, 2.6 | `typing.rs` (`report_shift_count`), `evaluate.rs` (`shift_count_out_of_range`, `overflow`) | 括弧付き静的違反 vs 複合式/引数の到達時/非到達時、`-(~2147483647i32)`, `-(~127i8)`, `1 / (~(-1i32))` テスト |
| 2.7 | `evaluate.rs` × `codegen/{bitwise.rs, arithmetic.rs}` | `parity.cyt` + `run_matrix.py` 32 構成（定数 vs 実行時一致・不正シフト時トラップ `97`・負対照） |
| 3.1, 3.2 | `const_eval.rs`, `check.rs` (`bitwise_plan_at`) | `length_tests.rs` & `const_bitwise_shifts.rs`（同値性・`Option<[u8; 8 >> 1]>`・`bool`/0/負/`i64::MAX`/サイズ超過） |
| 3.3, 3.4 | `const_eval.rs`, `codegen.rs`, `creserved.rs` | CLI/単一/複数モジュール API・`import std;`+? 経路・生成 C 検査（実行時初期化/VLA なし、`INT64_MIN`/`UINT64_C`、`#include` 制限）・32 構成警告ゼロ |
| 4.1, 4.2 | `compat.py`, `tests/compile_time_functions.rs:196` | 凍結済みベースライン CLI との全コーパス hosted/freestanding 差分 0 確認、`wrapping_add` 対照の未選択枝拒否 |
| 4.3, 4.4 | `docs/LANGUAGE_SPEC.md`, `run_matrix.py`, `.github/workflows/ci.yml` | `run_guide.py` 非破壊確認＋新アンカー抽出 32 構成＋負対照 5 種＋CI 接続 |

## 検証方法

1. **単体・公開 API テスト（RED → GREEN）**:
   - 実装前に `const MASK: u32 = 1u32 << 4;` が `"expression is not allowed in a constant context"` で拒否される RED を確認する。
   - 実装後に `cargo test --offline const_eval`、`cargo test --offline --test compile_time_functions --test compile_time_functions_guide --test const_bitwise_shifts` を全 PASS させる。
2. **32 構成 C 実行・負の対照・ガイド検証**:
   - `tests/const_bitwise_shifts/run_matrix.py` で `parity.cyt` および `docs/LANGUAGE_SPEC.md` 抽出コード（`<!-- ctfe-bitwise-guide: registers -->`）を hosted/`--freestanding` × GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2`（`-Wall -Wextra -Werror -Wvla -pedantic-errors`）の 32 構成でコンパイル・リンク・実行し、不正シフト時のトラップ（終了コード 97）・VLA/定数漏れ検査・負の対照 5 種（`value`, `vla`, `startup`, `trap`, `location`）を実測する。あわせて `tests/compile_time_functions/run_guide.py` を通過させる。
3. **ベースライン互換比較・標準検証・複雑度・独立監査**:
   - `tests/const_bitwise_shifts/compat.py` で凍結 `1d2ed3b0` バイナリとの全コーパス（`tests/e2e/cases/*.cyt` 等）両プロファイル比較（終了コード・stdout・stderr 差分 0）を確認する。
   - `cargo fmt --check`、`cargo clippy --all-targets --offline -- -D warnings`、`cccc` 変更前後比較、`tests/run_compact.ps1` 全 16 段通過、`kiro-validate-impl` 独立統合監査（2 観点並列 `GO`）を完了する。
