# Technical Design Document

## Overview

本設計は、Cytlus コンパイラの同梱標準モジュール `std` を全 `.cyt` ファイルで `import std;` なしに `std.` 修飾参照で利用可能にし、同時に `std` を予約モジュール名としてローカル `std.cyt` 上書きと宣言・束縛名 `std` の衝突を禁止する。先頭 1 回の `import std;` は互換用 no-op として受理し、重複・位置誤りの既存診断は維持する。

核となる設計は、**(A) 常時有効な構文・識別子予約層** と、**(B) DFS 完了後に必要時のみ末尾 `ModuleId(N)` へ接続する遅延 `BundledStd` 結合層** の二層分離である。これにより、非 `std` 入力（`import std;` のみを含む入力を含む）は `<cytlus:std>` 無負荷のまま生成 C・診断を完全維持し、`std` 使用入力では `import std;` の有無や位置に依存せずユーザーモジュール・`bytes` の `ModuleId` 順を固定し、未使用 11 関数の生成 C 除外も維持できる。

### Boundary Commitments

- **守る境界**:
  - 構文・識別子予約層（`Parser::new`, `ConstIndex`, `TypeNames`, `traits::collect_names`, `semantic`）は `std.` や `BundledStd` の有無にかかわらず非 `std` モジュールへ一律適用し、`import std;` 有無による診断差を防ぐ。
  - ディレクトリ入口（`compile_program`, `load_program`, `load_for_compilation`, `resolve_modules`, `load_with_recovery`）と単一ファイル文字列入口（`compile`, `compile_with_profile`, `resolve_single`）を `Loader::check_local_std: bool` で分離し、単一ファイル API での `source_name: "std.cyt"` をローカルファイル衝突にしない。
  - 遅延 `<cytlus:std>` 結合・全非 `std` モジュール配線は `src/modules.rs` 内で完結させ、下流（`semantic`, `checked_operations`, `reachability`, `codegen`）に暗黙 prelude 用の別経路を持ち込まない。
- **Out of Boundary**:
  - 非修飾 `Some(1)`・`Option<i32>`・`min::<i32>(1, 2)` 導入、`bytes`/一般モジュールの自動読込や `bytes.cyt` 規則変更、同梱 `std.cyt` への型/関数追加や各機能意味論変更、`struct` フィールド / `enum` 列挙子 / `trait`・`impl` メソッド名 / `struct`・`enum` 型仮引数 / `trait` シグネチャ仮引数への新規 `std` 禁止、過去仕様本文の書換え（`roadmap.md` Superseded Ownership 表へ記録）。
- **許可する依存**:
  - `modules` の `program_needs_bundled_std` は AST 走査と `checked_operations::CheckedOperation::named` のみを参照し意味解析へ逆依存しない。
  - `iterator_syntax::parse_single` は `!program.imports.is_empty() || modules::program_needs_bundled_std(&program)` 時に `modules::load_provisional_iterators_without_local_std_check` へ委譲する。
- **再検証トリガ**:
  - `src/ast.rs` / `src/types.rs` への新修飾構文追加時、`std` 識別子導入構文追加時、下流への `resolve_import(..., "std")` 以外の参照契約追加時。

## Architecture & System Flows

```mermaid
flowchart TD
    Entry["Compile Entry"] --> Kind{Entry Kind?}
    Kind -->|Single-file| PS["parse_single(): Parser(import_names=['std'])"]
    PS -->|"!imports.is_empty() || program_needs_bundled_std"| LoadNoCheck["Loader(check_local_std=false)"]
    PS -->|No imports & No std/checked| NoStd["bundled_std=None -> Non-std path (Req 4.1)"]
    Kind -->|Directory / Multi-file| LoadCheck["Loader(check_local_std=true)"]
    LoadNoCheck --> RootLoad
    LoadCheck --> RootLoad["load_root(root_file_name)"]
    RootLoad -->|Root read fails| RootErr["Emit root read error only (Req 3.2)"]
    RootLoad -->|Root loaded| DFS["DFS non-std imports; ignore 'std' load after dup-check; record user import std span"]
    DFS --> CheckDir{"check_local_std?"}
    CheckDir -->|Yes| TryExists["try_exists_exact(root_dir, 'std.cyt') ONCE"]
    TryExists -->|"Ok(true)"| BlockReserved["Emit reserved error ONCE; std_blocked=true"]
    TryExists -->|"Err(e)"| BlockErr["Emit inspect error ONCE; std_blocked=true"]
    TryExists -->|"Ok(false)"| Decide
    CheckDir -->|No| Decide{"std_blocked || !any(program_needs_bundled_std)?"}
    Decide -->|Yes| Strip["Retain only resolved direct_imports; bundled_std=None"]
    Decide -->|No| Attach["Load <cytlus:std> as ModuleId(N); wire every non-std module -> std; compute functions_referenced"]
    Attach --> Downstream["merge_programs + recover_self_paths + semantic(std reserved everywhere)"]
    Strip --> Downstream
```

1. **フェーズ 1**: `Parser::new` は `import_names` へ `"std"`（定数 `IMPLICIT_STD_MODULE`）を初期投入する（`<cytlus:std>` 自体は `Parser::new_without_implicit_std` で初期化し、`checked_operations::attach` が合成する `"import std;\n..."` は `Parser` が重複を弾かず `Loader` のみで重複検査するため無害）。`load_root` 失敗時は `!loaded_order.is_empty()` が偽のためローカル `std.cyt` 予約検査を行わず root 読込失敗のみ出力する（Req 3.2）。DFS 中の `name == "std"` は `seen_in_file` 重複検査（Req 2.2）と `validate_module_name` 後にファイル読込をスキップし、`ModuleInput::File` 由来に限り `import std;` の span を記録する（`ModuleInput::BundledBytes` 等同梱モジュールの `import std;` は対象外）。DFS 後 `check_local_std && !loaded_order.is_empty()` なら `try_exists_exact(root_dir, "std.cyt")` を 1 回呼び、存在または I/O エラー時は `root_import_std_span.or(user_import_std_span).unwrap_or(Span::new(0, 0))` へ 1 件のみ診断し `std_blocked = true` とする（Req 3.1, 3.3, 3.4）。
2. **フェーズ 2**: `!std_blocked && programs.iter().any(program_needs_bundled_std)` の場合のみ `<cytlus:std>` を `ModuleId(N)` として末尾読み込みし、全非 `std` モジュール（`0..std_mod_id.0`）を `std_mod_id` へ接続する（単一/複数ファイルを問わず `ModuleId` 割当順が `import std;` 有無で揺れない）。未使用時は `bundled_std = None` かつ既存 `program.imports.retain` により明示 `import std;` を除去する。なお、単一ファイル入口 (`src/lib.rs:139`) の `module_input = !loaded.program.imports.is_empty()` は非使用時に `false`（`KeepSet::All` 系）、使用時に `true`（`KeepSet::compute`）となり Req 2.1 / 4.1 と整合する。また他モジュールが構造体を持つ複数ファイルで以前 `import std; import other;` と書いていた場合、`ModuleId(N)` 末尾配置により `StructGraph` 上のモジュール出現順が `import other; import std;` 相当になるが、Req 4.2 の「同等維持」および Req 2.1 の同一性保証と整合する。

## Requirements Traceability

| Req | Components | Interfaces / State |
|---|---|---|
| 1.1 | `ImplicitStdParser`, `StdUsageScanner`, `StdPreludeLoader` | `IMPLICIT_STD_MODULE`, `program_needs_bundled_std`, 末尾配線 |
| 1.2 | `StdUsageScanner`, `StdPreludeLoader` | `bytes.cyt` 内 `std.Option` 検知による遅延付与 |
| 1.3 | `StdUsageScanner`, `StdPreludeLoader`, `typing.rs` | `CheckedOperation::named`, 全モジュール `std` 配線 |
| 1.4 | `StdPreludeLoader` | 単一 `<cytlus:std>` (`ModuleId(N)`) 共有接続 |
| 1.5 | `ImplicitStdParser`, `semantic` | 非修飾スコープ無改変 |
| 2.1 | `ImplicitStdParser`, `StdPreludeLoader`, `StdNameReservation` | 末尾配置・未使用 `retain` 除去・常時 `std` 予約 |
| 2.2 | `StdPreludeLoader` | DFS 内 `seen_in_file` 重複検査（`std` スキップ前） |
| 2.3 | `Parser` | 宣言後 `TokenType::Import` 既存構文診断維持 |
| 3.1–3.5 | `StdPreludeLoader`, `ModuleSource` | `!loaded_order.is_empty()`, `check_local_std`, `try_exists_exact` (`root_import_std_span.or(user_import_std_span)`), `std_blocked` |
| 3.6 | `StdNameReservation` | 6 箇所の宣言・束縛・汎用型仮引数 `"std"` 衝突検査 |
| 3.7 | `StdPreludeLoader` | `ModuleInput::BundledBytes` 経路無変更 |
| 4.1 | `StdPreludeLoader`, `iterator_syntax`, `Reachability` | 非使用時 `bundled_std = None` & `imports` 空保持 |
| 4.2 | `BundledStd`, `StdPreludeLoader` | `bundled_functions_referenced` + `omit_unused_functions` |
| 4.3–4.5 | Docs / Steering / Tests | `roadmap.md` Superseded 表, 8 文書更新, 32 構成 & 拒否例検証 |

## Components and Interfaces

| Component | Module / Files | Intent | Key Dependencies | Contracts |
|---|---|---|---|---|
| `ImplicitStdParser` | `src/parser.rs`（`src/parser/traits.rs:82` は無変更で `import_names` 継承済、`src/parser/tagged_unions.rs`・`patterns.rs` 無変更） | 非 `std` 解析時 `import_names` へ `"std"` 初期設定 | なし | State |
| `StdUsageScanner` | `src/modules.rs` | `program_needs_bundled_std`・`bundled_functions_referenced` 判定 | `ast`, `types`, `CheckedOperation::named` | Service |
| `StdPreludeLoader` | `src/modules.rs`, `src/iterator_syntax.rs` | `check_local_std` 検査、`import std;` 無操作、遅延 `<cytlus:std>` 配線 | `ModuleSource`, `associated_paths` | Service, State |
| `StdNameReservation` | `src/semantic/const_eval/index.rs`, `src/semantic/type_names.rs`, `src/semantic/traits.rs`, `src/semantic.rs`（`generic_types/globals.rs:72-89` は `collect_functions_with_constants` へ委譲済のため無変更） | 全非 `std` モジュールで識別子 `std` の対象宣言・束縛を拒否 | `Program`, `ConstIndex` | Service |

### `StdUsageScanner` 走査仕様 (`program_needs_bundled_std(program: &Program) -> bool`)

- `type_syntax_mentions_std(ty)`: `Named { module, arguments }`（`module.as_deref() == Some("std")` または `arguments`）、`Array { element, .. }`・`Slice { element, .. }`・`Reference { referent, .. }`・`Tuple { elements, .. }`・`Function { parameters, return_type, .. }` を再帰走査。
- `trait_ref_mentions_std(r)`: `r.module.as_ref().is_some_and(|id| id.value == "std")`。
- `pattern_mentions_std(pat)`: `Variant { type_name, payload, .. }`・`Struct { type_name, fields, .. }` の `type_name` と子パターン、および `Tuple`・`Array`・`Or` を再帰走査。
- `statement_needs_bundled_std` / `block_needs_bundled_std`: `Let`, `PatternLet`, `LetElse`（`pattern`, `value_type`, `value`, `alternative`）, `TupleLet`, `TupleAssign`, `Return`, `While`, `For`, `ForEach`（`binding`, `source`, `body`）, `Defer`, `Expression`, `Match { scrutinee, arms }`（全 arm の `arm.pattern`・`arm.guard`・`arm.body`）を網羅走査。
- `expression_needs_bundled_std`: `QualifiedName { module, .. }` (`module.value == "std"`)、`StructLiteral { module, type_arguments, fields }`、`Constructor { type_name, arguments }`、`TraitFunction { trait_ref, type_arguments }`、`AssociatedFunction { module, .. }`、`Call { function, type_arguments, arguments }`（`Identifier(id)` が `CheckedOperation::named(&id.value).is_some()` なら即 `true`、他は再帰）、および `Match { scrutinee, arms }`（全 arm の `arm.pattern`・`arm.guard`・`arm.body` を走査）、`FunctionLiteral { params, return_type, body }`、`Cast { operand, target }`、他全複合式を再帰走査。
- トップレベル: `program.const_syntax`（`constants` の `declared_type` / `initializer`、`array_length_expressions`）、`functions`（`bounds`, `params`, `return_type`, `body`）、`extern_functions`、`structs`、`enums`、`traits`、`impls`。

### `StdPreludeLoader` 詳細契約 (`src/modules.rs`, `src/iterator_syntax.rs`)

- `Loader`: `check_local_std: bool`（`Loader::new` は `true` で `load_for_compilation`/`load_provisional_iterators`/`load_with_recovery` を共有、単一ファイル用 `load_provisional_iterators_without_local_std_check` のみ `false`）、`root_import_std_span: Option<Span>`、`user_import_std_span: Option<Span>`、`std_blocked: bool`。
- **DFS 中の記録制約**: `load_file` の `imports` ループで `name == "std"` を見つけた際、`matches!(input, ModuleInput::File(_))` の場合に限り `if mod_id == ModuleId(0) { self.root_import_std_span.get_or_insert(span); } else { self.user_import_std_span.get_or_insert(span); }` を記録する。`ModuleInput::BundledBytes`（`src/stdlib/bytes.cyt:1` の `import std;`）および `ModuleInput::BundledStd` の Span は絶対に記録しない。
- **ローカル `std.cyt` 検査 (`enforce_local_std_reservation`)**: `check_local_std && !loaded_order.is_empty()` 時に 1 回のみ `try_exists_exact(root_dir, "std.cyt")` を呼び、診断位置は `self.root_import_std_span.or(self.user_import_std_span).unwrap_or(Span::new(0, 0))` とする。`Ok(true)` なら ``module name `std` is reserved and cannot be defined by local file `{path}` ``、`Err(e)` なら ``could not inspect module file `{path}`: {e}` `` を 1 件記録し `std_blocked = true`。
- **遅延配線 (`attach_bundled_std_if_needed`)**: `!std_blocked && programs.iter().any(program_needs_bundled_std)` のとき `<cytlus:std>` を `ModuleId(N)` として読み込み、`0..std_mod_id.0` の各モジュール `m` について先頭非重複 `import std;` の `target_module` を設定するか、未記述なら合成 `Import`（`Identifier { token: Token { token_type: TokenType::Ident("std".to_owned()), literal: "std".to_owned(), span: Span::new(0, 0) }, value: "std".to_owned() }`、`module: m`, `target_module: std_mod_id`）を追加し、`recovery.direct_imports` へ登録する。`BundledBytes` も `0..std_mod_id.0` 内の 1 モジュールとして既存 `import std;` が配線される。
- `parse_single`（`src/iterator_syntax.rs`）は `!program.imports.is_empty() || modules::program_needs_bundled_std(&program)` 時に `load_provisional_iterators_without_local_std_check` へ委譲する。

### `StdNameReservation` 6 箇所の具体仕様と `<cytlus:std>` 扱い

- **設計選択（固定）**: `<cytlus:std>` 自身（`src/stdlib/std.cyt`）は `"std"` 名の宣言・束縛・汎用型仮引数を一切持たない構造不変条件に依拠し、semantic 5 関数の引数へ `BundledStd` を伝播させない（不変条件を保証する単体テストを追加）。
1. `ConstIndex::collect_conflicts` (`src/semantic/const_eval/index.rs:175-228`): `declarations` に出現する各 `ModuleId` についてループ前に `seen.insert((module, "std"), "imported module")` を登録。
2. `TypeNames::collect` (`src/semantic/type_names.rs:42-86`): `imports` と `accepted_imports` へ各出現 `ModuleId` の `(module, "std")` を常時含める。
3. `traits::collect_names` (`src/semantic/traits.rs:389-440`): 衝突条件を `(name.value == "std" || module_imports.get(&definition.module).is_some_and(|imports| imports.contains(name.value.as_str())))` に変更（`import` も `fn` も無い `trait std {}` のみのモジュールでも確実に拒否）。
4. `collect_functions_with_constants` (`src/semantic.rs:271-410`): `module_imports` 登録済みの全セットへ `"std"` を加え、未登録モジュール用の `empty_import_set` を `"std"` 入り `default_import_set` へ置換（`fn`/`const fn`/`#[export] extern "C" fn`/`extern "C" fn` 本体名、`collect_params` 経由の全仮引数/分割パターン/impl メソッド仮引数、`generic_types::check_function_parameters` 経由の `fn f<std>()` を網羅）。
5. `analyze_body_group` (`src/semantic.rs:3870-3955`): 同様に全セットへ `"std"` を入れ、`empty_import_set` を `default_import_set` へ置換（`let` / パターン束縛 / `for` 変数 / クロージャ仮引数）。
6. `type_constant_expression` (`src/semantic.rs:4134`): `import_names` へ `"std"` を常時挿入（定数 `let std = ... in ...`）。

## Compatibility with Parked `offline-package-resolution`

`.kiro/specs/offline-package-resolution/design.md` の 3 不変条件と整合する：(1) `std` 予約により app / package / bundled 間の `std` 名衝突が構造的に消滅し（`bytes` 規則は無変更）、(2) `<cytlus:std>` は仮想キー `"/stdlib/std.cyt"`・末尾 `ModuleId(N)` でパス非依存を保ち、(3) `ModuleSource` トレイトを変更せず `try_exists_exact` のみを用いるため将来の `PackageAwareSource` 等を阻害しない。

## Error Handling

| Condition | Point | Message / Behavior | Span / Non-Duplication |
|---|---|---|---|
| `std.cyt` 自身が root で読込不可/ディレクトリ | `load_root` | `could not read module file \`{path}\`: {err}` | `0..0`; `!loaded_order.is_empty()` で予約検査スキップ (Req 3.2) |
| root 成功 & `try_exists_exact("std.cyt") == Ok(true)` | `enforce_local_std_reservation` | `module name \`std\` is reserved and cannot be defined by local file \`{path}\`` | `root_import_std_span.or(user_import_std_span).unwrap_or(0..0)` へ 1 件のみ・非フォールバック (Req 3.1, 3.3) |
| root 成功 & `try_exists_exact("std.cyt") == Err(e)` | `enforce_local_std_reservation` | `could not inspect module file \`{path}\`: {e}` | 同上・1 件のみ・非フォールバック (Req 3.4) |
| 2 回目以降 `import std;` / 宣言後 `import std;` | `load_file` / `Parser` | ``duplicate import `std` `` / 既存構文エラー | 既存どおり (Req 2.2, 2.3) |
| 識別子 `std` 衝突 / 非修飾 `Some(1)` 等 | `StdNameReservation` / `semantic` | 既存 `conflicts with imported module` 系 / 未定義診断 | 既存どおり (Req 1.5, 3.6) |

## File Structure Plan

- **実装**: `src/parser.rs`, `src/modules.rs`, `src/iterator_syntax.rs`, `src/semantic/const_eval/index.rs`, `src/semantic/type_names.rs`, `src/semantic/traits.rs`, `src/semantic.rs`
- **テスト・検証**: `tests/std_prelude.rs`（新設）、下節記載の既存テスト群、32 構成＋拒否例検証
- **文書・Steering**: `docs/{LANGUAGE_SPEC.md,STD.md,TRAITS.md,GENERIC_TYPES.md}`, `README.md`, `README.ja.md`, `.kiro/steering/{product.md,tech.md,roadmap.md}`

## Inventory of Affected Existing Tests & Docs

- `src/modules.rs` (`bundled_std_respects_exact_local_imports`, `bundled_std_keeps_bytes_import_transitive`): ローカル `std.cyt` 予約エラー・`Std.cyt` 継続・`bytes` 併用時 `main`/`bytes` 双方の `<cytlus:std>` 共有へ更新＋新規単体テスト追加。
- `src/stdlib_tests.rs:381-384` (`comparison_calls_preserve_name_and_bound_diagnostics`): `import bytes;` 環境での `std.min::<i32>` 拒否を「`import std;` 無し受理」へ変更し非修飾 `min::<i32>` 拒否を維持。
- `src/semantic/iterator_for/tests.rs:450-466`: `std.cyt` 読込テストを予約エラー確認へ更新し、別名ユーザーモジュールでの同名 `Option` 拒否を維持。
- `tests/modules_cli.rs:139-197, 470-605`: `std.cyt` 上書き・`std.cyt` への `"@"` 書込後の語彙エラー (`local_std:1:1`)・`std.cyt` エントリ関連試験を更新（通常/ディレクトリ/読込不能 `std.cyt` で予約エラー、root 読込不能時 root 診断優先、別ファイル名でパス・語彙回帰を維持）。
- `tests/standard_option_result.rs:1-201`（`importing_std_in_a_dependency_does_not_make_it_visible_to_the_root` lines 182–201 を含む）: `std.cyt` 上書きと間接 import 時 `unknown module std` の期待を、予約エラー・自動 prelude 受理・I/O エラー非重複・`Std.cyt` 継続・missing root `std.cyt` 維持へ更新。
- `tests/checked_{addition,subtraction_negation,multiplication,division,remainder}.rs` 各直接 import テスト・`tests/checked_shifts.rs:233-305`・`tests/checked_shifts/cases.json` (`no_import`, `indirect_import`, `local_std`, `qualified_no_import`, `const_function_no_import`): `import std;` 無し動作・`std.cyt` 予約・`std.checked_shl` の ``undefined function `checked_shl` ``・const 文脈単一診断へ更新。
- `tests/postfix_propagation.rs:268`, `tests/postfix_option_propagation.rs:90-110`, `tests/result_errdefer.rs:50-70`, `tests/result_errdefer/rejection-cases.json:113-127`: ローカル `std.cyt` ケースを予約エラー確認と別ユーザーモジュール名での lookalike 拒否へ移行。
- `tests/std_core_functions/compat/*`, `tests/checked_shifts/{freeze_inventory.py,compat/inventory.json}`, `tests/extern_repr_c_references/compat/inventory.json`, 過去 spec 群: 過去履歴資料として原文不改変（Req 4.3）。
- **文書・Steering と既存 doc 検証マニフェスト**:
  - 8 文書更新＋受理/単一ファイル拒否例追加＋`.kiro/steering/roadmap.md` Superseded Ownership 表記録。
  - 既存 doc 検証スクリプトとの同期対象: `tests/traits/docs.py`・`tests/std_core_functions/docs/expected-diagnostics.json`（`docs/STD.md` の `<!-- traits-example: std-core-... -->` マーカーとバイトオフセット）、`tests/generic_types/docs.py`・`tests/generic_types/examples.json`（`docs/GENERIC_TYPES.md` の `<!-- gt-example: ... -->` と行・列診断期待値）、`tests/postfix_propagation/docs.py`（`docs/LANGUAGE_SPEC.md` `## 後置?によるResultの早期返却` 配下の行番号期待）。文書更新時にマーカー・期待値マニフェストも整合させる。

## Testing Strategy

1. **比較ベースライン（Req 4.1・4.2）**:
   - **Req 4.1**: `std.`・`import std;`・`checked_*`・`std` 宣言を含まない基準入力（例: `tests/std_core_functions/compat/{switch_accepted.cyt, switch_rejected.cyt, after_std/main.cyt, bare_names.cyt, declaration_errors/*}` 等の `import std;` を除いた入力および既存非 `std` 統合ケース）で、導入前コミット `37c76e20` 相当の診断（件数・順序・文面・相対範囲）・終了コード・hosted/freestanding 両生成 C バイト列との完全一致を確認する。またそれらに先頭 `import std;` を 1 行足した場合も同一結果になること（行ずれ除く）を確認する。
   - **Req 4.2**: `std.Option`/`std.Result`/`checked_*`/`bytes.find` のみを使用し 11 汎用関数を呼ばないプログラムで、(a) 生成 C に 11 関数の定義が含まれないこと、(b) `import std;` 有無で両プロファイルの生成 C バイト列が完全一致すること、(c) 導入前に `import std;` を書いた版と同等（`ModuleId(N)` 末尾配置相当の正規出力・同一診断）であることを検証する。
2. **単体・結合テスト (`tests/std_prelude.rs`＋モジュール単体テスト)**:
   - `program_needs_bundled_std` の全 AST 経路（`MatchArm::pattern` 含む）および `src/stdlib/std.cyt` に `std` 名宣言が無い不変条件のテスト。
   - 識別子 `std` 予約 6 箇所（`fn`, `const fn`, `#[export] extern "C" fn`, `extern "C" fn`, `struct`, `enum`, `trait`, `const`, 全仮引数, `let`/pattern/`for`/クロージャ, `const let..in`, `fn f<std>`）と Out-of-scope 許可位置。
   - `import std;` 無しでの `std.Option`/`std.Result`/11 関数/`bytes.find` + `match`・`let-else`・`?`/`checked_*`/`errdefer`/別モジュール `next` イテレータ `for`/モジュール間型共有（hosted/freestanding、C99–C23 実行確認）。
   - `import std;` 先頭 1 回互換、重複・宣言後構文エラー、非修飾 `Some(1)`/`Option<i32>`/`min::<i32>` 拒否、`bytes.cyt` 規則維持、`std.cyt` 通常ファイル/ディレクトリ/読込不能/root 指定時分岐/`Std.cyt`/I/O エラー非重複/単一ファイル `source_name: "std.cyt"` 非衝突、複数モジュール＋`import bytes;`＋ローカル `std.cyt` 時の誤 span 回帰テスト（`<cytlus:bytes>` を指さないこと）。
3. **文書掲載例・32 構成・全体回帰検証（Req 4.4, 4.5）**:
   - 更新後の公式文書・README・steering に記載した単一ファイル代表受理例（`import std;` 省略）を GCC と Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding の 32 構成で警告なしコンパイル・実行検証し、文書掲載の単一ファイル拒否例および複数ファイル拒否例の終了コード 1・空 stdout・診断件数・順序・文面・範囲を両プロファイルで確認する。さらに既存 doc 検証スクリプト（`tests/traits/docs.py`・`tests/generic_types/docs.py`・`tests/postfix_propagation/docs.py` 等）、`cargo build --locked`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --quiet`, `pwsh -NoProfile -File tests/run_compact.ps1` で完了確認する。
