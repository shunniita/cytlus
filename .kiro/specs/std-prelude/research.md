# Research Summary: `std-prelude`

## Codebase Inspection Findings

1. **パーサーと修飾名解決 (`src/parser.rs`, `src/parser/traits.rs`, `src/parser/tagged_unions.rs`, `src/parser/patterns.rs`)**:
   - `Parser::parse_prefix` (`src/parser.rs:1624-1627`) は `self.peek_token_is(&TokenType::Dot) && self.import_names.contains(&self.cur_token.literal)` により `module.name` と `module.Struct { ... }` を `MethodCall`/`MemberAccess` と区別している。`src/parser/traits.rs:82` は先読みプローブへ `import_names` を複製済み。
   - 一方 `is_constructor_start` / `parse_named_path` (`src/parser/tagged_unions.rs:113-142`) と `parse_path_pattern` (`src/parser/patterns.rs:199-235`) は構文上の `.` 先読みで `TypeSyntax::Named { module: Some(..), .. }` と `Expression::QualifiedName`（`std.min::<i32>(...)` 等）を構築できる。
   - `Parser::new` で `"std"` を初期投入する方式により `std.<name>` 全般が `import std;` 無しで正しく解析でき、`src/checked_operations.rs:113` の合成 `"import std;\n..."` は `Parser` が重複を拒否しないため無害に共存する。

2. **ローダー・遅延結合・単一/複数ファイル境界 (`src/modules.rs`, `src/iterator_syntax.rs`, `src/lib.rs`)**:
   - `src/stdlib/bytes.cyt:1` は明示的に `import std;` を持つ。DFS 中に `ModuleInput::BundledBytes` 由来の `import std;` から span を記録しないよう `matches!(input, ModuleInput::File(_))` で限定する必要がある。
   - root ファイルが読込不能/ディレクトリの場合にローカル `std.cyt` 予約診断を誤爆しないため、チェックは `check_local_std && !loaded_order.is_empty()` に限定する必要がある（`tests/standard_option_result.rs:128` 維持）。
   - `BundledStd` を常にユーザーモジュール・`bytes` 読み込み後の末尾 `ModuleId(N)` として遅延追加し、全非 `std` モジュールに `"std" -> std_mod_id` を接続することで、`ModuleId` 採番順が `import std;` の有無で不変となり、`bundled_functions_referenced` / `BundledStd::omit_unused_functions` / `recover_self_paths` / `checked_operations` / `visible_name` / `const_eval::index` が二経路なしで統一動作する。
   - `std.` / `checked_*` を一切使わない入力（`import std;` のみを書いた場合を含む）では `BundledStd` を読み込まず、`program.imports.retain` により不要 `import std;` も除去されるため、`src/lib.rs:139` の `module_input` 分岐・`KeepSet::All` 系・`validate_fixed_name` / `validate_repr_c_structs` の `program.imports.is_empty()` 分岐を含めて導入前と完全互換を保てる。

3. **識別子 `std` の宣言・束縛・汎用型仮引数予約 (`src/semantic/**`)**:
   - 衝突検査は `ConstIndex::collect_conflicts` (`src/semantic/const_eval/index.rs:175-228`), `TypeNames::collect` (`src/semantic/type_names.rs:42-86`), `traits::collect_names` (`src/semantic/traits.rs:389-440`), `collect_functions_with_constants` & `collect_params` (`src/semantic.rs:271-415, 517-560`, `generic_types/globals.rs:72-89` もここへ委譲), `analyze_body_group` (`src/semantic.rs:3870-3955`), `type_constant_expression` (`src/semantic.rs:4134`) の 6 箇所で完結する。
   - `traits::collect_names` や `collect_functions_with_constants` / `analyze_body_group` では `program.imports` が空のモジュールが `empty_import_set` に落ちるため、明示的に `"std"` を既定導入済み扱いとする設計が不可欠。

4. **互換性・文書テスト・既存テスト監査**:
   - `.kiro/specs/offline-package-resolution/design.md` の 3 不変条件（名前一意性、パス非依存仮想 ID、`ModuleSource::try_exists_exact` 契約）と完全整合することを確認した。
   - 文書テストスクリプト群（`tests/traits/docs.py`, `tests/generic_types/docs.py`, `tests/postfix_propagation/docs.py`）が特定マーカーや行/バイト範囲を参照しているため、文書更新時は該当マニフェスト（`tests/std_core_functions/docs/expected-diagnostics.json`, `tests/generic_types/examples.json` 等）と合わせて同期する必要がある。
