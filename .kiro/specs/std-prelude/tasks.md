# Implementation Plan

## Tasks

- [x] 1. 構文解析とモジュールローダーの std 自動読み込み・予約実装
- [x] 1.1 Parser と AST 需要判定（`IMPLICIT_STD_MODULE`・`program_needs_bundled_std`）を実装する
  - `src/parser.rs` に `pub(crate) const IMPLICIT_STD_MODULE: &str = "std";` を定義し、`Parser::new` で `import_names` に `"std"` を初期登録するとともに、`<cytlus:std>` 専用の `Parser::new_without_implicit_std` を用意する。`src/parser/traits.rs` の先読みプローブ継承と `src/checked_operations.rs` の合成 `"import std;\n..."` は既存どおり共存させる。
  - `src/modules.rs` に純粋 AST 判定関数 `program_needs_bundled_std(program: &ast::Program) -> bool` を実装し、`const_syntax`（定数宣言の型・初期値・配列長式）、`functions`（境界 `TraitRef`・仮引数・戻り値・本体）、`extern_functions`、`structs`、`enums`、`traits`、`impls`、ならびに再帰的に `TypeSyntax`・`Pattern`（`MatchArm::pattern` 含む）・`Statement`・`Expression`（`QualifiedName { module: "std" }`・`StructLiteral`・`Constructor`・`TraitFunction`・`AssociatedFunction`・`Call` の `CheckedOperation::named`）を網羅判定する。`modules` から意味解析への逆依存は持たせない。
  - 既存の `bundled_functions_referenced` と `BundledStd::omit_unused_functions` が未使用の同梱汎用関数 11 個を除外し続ける構成を整え、非修飾名解決（`Some(1)` 等）の追加や `src/stdlib/std.cyt` への新規 API 追加は行わない。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.3, 4.1, 4.2_
  - _Boundary: ImplicitStdParser, StdUsageScanner_

- [x] 1.2 Loader と反復構文解決にローカル `std.cyt` 予約・`import std;` 無操作化・DFS 後遅延結合を実装する
  - `src/modules.rs` の `Loader` に `check_local_std: bool`（`Loader::new` 系は `true`、`load_provisional_iterators_without_local_std_check` のみ `false`）、`root_import_std_span`、`user_import_std_span`、`std_blocked` を追加する。
  - `load_file` では `ModuleInput::BundledStd` を `Parser::new_without_implicit_std` で解析する。import ループでは重複 `import` 検査（``duplicate import `std` ``）と `validate_module_name` 後に `name == "std"` のファイル読込をスキップし、`matches!(input, ModuleInput::File(_))` の場合に限り `root_import_std_span`（`ModuleId(0)` 優先）または `user_import_std_span` を記録する（`ModuleInput::BundledBytes` 由来の `import std;` は記録しない）。`bytes` の探索・ローカル `bytes.cyt` 優先規則は変更しない。
  - root 読込成功かつ `check_local_std` が真のときのみ `enforce_local_std_reservation` で `try_exists_exact(root_dir, "std.cyt")` を 1 回検査し、`Ok(true)` なら予約エラー、`Err(e)` なら検査エラーを `root_import_std_span.or(user_import_std_span).unwrap_or(Span::new(0, 0))` に 1 件のみ記録して `std_blocked = true` とする（root `std.cyt` 読込不能時は root エラーのみ、大文字小文字不一致 `Std.cyt` 時は継続）。
  - `!std_blocked && programs.iter().any(program_needs_bundled_std)` のときのみ `attach_bundled_std_if_needed` で `<cytlus:std>` を末尾 `ModuleId(N)` として読み込み、全非 `std` モジュール（`bytes` を含む）へ先頭非重複 `import std;` の接続または合成 `Import`（`Span::new(0, 0)`）の付与および `recovery.direct_imports` 登録を行い、`bundled_std` を返す。未使用時は `bundled_std = None` とし既存 `program.imports.retain` により明示 `import std;` を除去する。下流 `semantic`・`reachability` へ暗黙 prelude 用の別経路は持ち込まない。
  - `src/iterator_syntax.rs` の `parse_single` で `!program.imports.is_empty() || modules::program_needs_bundled_std(&program)` のとき `load_provisional_iterators_without_local_std_check` へ委譲し、単一ファイル API での `source_name: "std.cyt"` 非衝突・`offline-package-resolution` の 3 不変条件維持・`ModuleSource` トレイト無変更を保つ。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 3.1, 3.2, 3.3, 3.4, 3.5, 3.7, 4.1, 4.2_
  - _Boundary: StdPreludeLoader_

- [x] 2. 意味解析・定数評価の識別子 `std` 予約衝突検査の実装
- [x] 2.1 定数・型・トレイトのトップレベル宣言で識別子 `std` を常時予約する
  - `src/semantic/const_eval/index.rs`（`ConstIndex::collect_conflicts`）で、`declarations` ループ前に出現する各 `ModuleId` へ `seen.insert((module, "std"), "imported module")` を登録し、`const std` を `import std;` 有無に関わらず同一診断で拒否する（先頭 `import std;` 併記時も重複・誤診断しない）。
  - `src/semantic/type_names.rs`（`TypeNames::collect`）の `imports` / `accepted_imports` へ全出現 `ModuleId` の `"std"` を追加し、`struct std` / `enum std` を Concrete / Generic 両経路で常時拒否する。
  - `src/semantic/traits.rs`（`traits::collect_names`）の衝突判定へ `name.value == "std"` を含め、`import`/`fn` を持たないモジュールの `trait std` も確実に拒否する。
  - Out-of-scope 位置（`struct` フィールド、`enum` 列挙子、`struct`/`enum` 型仮引数）には新規の `std` 禁止を追加せず、semantic 関数群のシグネチャへ `BundledStd` を伝播させない。
  - _Requirements: 2.1, 3.6, 4.1_
  - _Boundary: StdNameReservation_

- [x] 2.2 関数・仮引数・ローカル束縛・汎用型仮引数での識別子 `std` 予約と `<cytlus:std>` 不変条件テストを実装する
  - `src/semantic.rs` の `collect_functions_with_constants` と `analyze_body_group` で `module_imports` 全集合へ `"std"` を注入し、`empty_import_set` を `"std"` 入り既定集合へ置き換えるとともに、`type_constant_expression` の `import_names` へも `"std"` を常時挿入する（`src/semantic/generic_types/globals.rs` は `collect_functions_with_constants` へ委譲済みのため変更不要）。
  - これにより通常 `fn`・`const fn`・`#[export] extern "C" fn`・`extern "C" fn` の関数名、通常関数/`impl` メソッド/クロージャ/パターン分割の仮引数、`let`/パターン/`for` ループ変数、定数 `let .. in ..`、`fn f<std>()` 汎用型仮引数のすべてで `std` を既存の `conflicts with imported module` 系診断で拒否する。
  - Out-of-scope 位置（`trait`/`impl` メソッド名、`trait` シグネチャ内仮引数名）は変更せず、`src/stdlib/std.cyt` 自体に `"std"` 名宣言・束縛が存在しない不変条件と 6 箇所＋Out-of-scope 許可位置を検証する単体テストを `src/semantic.rs` 等へ追加する。
  - _Requirements: 2.1, 3.6, 4.1_
  - _Boundary: StdNameReservation_

- [x] 3. 単体・結合・互換ベースラインテストの更新と新設
- [x] 3.1 ローカル `std.cyt` 上書き・`import std;` 必須前提に依存する既存単体・結合テストを更新する
  - `src/modules.rs`（`bundled_std_respects_exact_local_imports`, `bundled_std_keeps_bytes_import_transitive`）、`src/stdlib_tests.rs:381-384`、`src/semantic/iterator_for/tests.rs:450-466` を新仕様（予約エラー、`Std.cyt` 継続、`bytes` 併用時双方の `<cytlus:std>` 共有、`import std;` 無し受理と非修飾拒否維持、別ユーザーモジュールでの同名 `Option` 拒否維持）へ更新する。
  - `tests/modules_cli.rs:139-197, 470-605`、`tests/standard_option_result.rs:1-201`、`tests/checked_{addition,subtraction_negation,multiplication,division,remainder}.rs`、`tests/checked_shifts.rs:233-305`、`tests/checked_shifts/cases.json`、`tests/postfix_propagation.rs:268`、`tests/postfix_option_propagation.rs:90-110`、`tests/result_errdefer.rs:50-70`、`tests/result_errdefer/rejection-cases.json:113-127` を設計書 Inventory どおり更新する（`tests/checked_shifts/cases.json` 更新時は `tests/checked_shifts/run_matrix.py:485` が検査する 24 件診断インベントリとの整合を維持する）。別モジュール名で既存の語彙エラー・origin・逆スラッシュ検査回帰を保全する。
  - `tests/std_core_functions/compat/*`、`tests/checked_shifts/{freeze_inventory.py,compat/inventory.json}`、`tests/extern_repr_c_references/compat/inventory.json` 等および過去 14 仕様本文は改変しない。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 3.1, 3.2, 3.3, 3.4, 3.5, 4.3_
  - _Boundary: Testing Strategy_
  - _Depends: 1.2, 2.1, 2.2_

- [x] 3.2 `program_needs_bundled_std` 単体テストと `tests/std_prelude.rs` 結合テストを新設する
  - `src/modules.rs` へ `program_needs_bundled_std` の全 AST 経路（`TypeSyntax`・`MatchArm::pattern`・`StructLiteral`・`Constructor`・`TraitRef`・`CheckedOperation`・配列長定数式・`import std;` のみで偽かつ `<cytlus:std>` 無負荷）を検証する単体テストを追加する。
  - `tests/std_prelude.rs` を新設し、Req 1.1–1.5（`import std;` 無しでの型・11 関数・`bytes.find` + `match`/`let-else`/`?`・`checked_*`・`errdefer`・別モジュール `next` イテレータ `for`・モジュール間型共有・非修飾 `Some(1)`/`Option<i32>`/`min::<i32>` 拒否）、Req 2.1–2.3（先頭 1 回互換の C 出力/診断一致、重複 `duplicate import`、宣言後構文エラー）、Req 3.1–3.7（ローカル通常/ディレクトリ/読込不能/root `std.cyt`、root 読込不能優先、`import std;` + ローカル `std.cyt` 非重複、I/O エラー非重複、`import bytes;` + ローカル `std.cyt` で `<cytlus:bytes>` を指さない回帰、`Std.cyt` 継続、単一ファイル `compile()` `source_name: "std.cyt"` 非衝突、`bytes.cyt` 上書き維持）を hosted と `--freestanding` 両方で検証し、主要受理例を C コンパイル・実行確認する。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 4.1, 4.2_
  - _Boundary: Testing Strategy_
  - _Depends: 1.2, 2.1, 2.2_

- [x] 3.3 コミット `37c76e20` ベースライン比較（Req 4.1・4.2）の差分化検証を実行する
  - 一時 git worktree（作業ツリー外・検証後削除）等で導入前コミット `37c76e204906dd25f59f566096badf4379c28f28` の `cytlusc` バイナリをビルドし、現在の実装ビルド `cytlusc` との差分比較を行う。
  - Req 4.1（`std.`・`import std;`・`checked_*`・`std` 宣言を含まない基準入力群および `import std;` のみ追加版）について、hosted と `--freestanding` の両プロファイルで終了コード・診断（件数・順序・文面・相対範囲）・生成 C バイト列の完全一致を確認する。
  - Req 4.2（`std.Option`/`std.Result`/`checked_*`/`bytes.find` のみを用い 11 汎用関数を呼ばない入力群）について、(a) 生成 C へ 11 関数定義が一切出力されないこと、(b) `import std;` 有無で生成 C バイト列が完全一致すること、(c) 導入前 `37c76e20` に `import std;` を付けた場合と同等（同一診断・`ModuleId(N)` 末尾相当の正規 C 出力）であることを検証する。
  - _Requirements: 2.1, 4.1, 4.2, 4.5_
  - _Boundary: Testing Strategy_
  - _Depends: 1.2, 2.1, 2.2_

- [x] 4. 公式文書・README・Steering 更新と文書例・全体回帰検証
- [x] 4.1 公式文書・README・Steering・Superseded Ownership 表・doc テストマニフェストを更新する
  - `docs/LANGUAGE_SPEC.md`、`docs/STD.md`、`docs/TRAITS.md`、`docs/GENERIC_TYPES.md`、`README.md`、`README.ja.md`、`.kiro/steering/product.md`、`.kiro/steering/tech.md` を更新し、`import std;` なしで `std.` が使えること、明示的 `import std;` が互換用 no-op であること、ローカル `std.cyt` と対象宣言位置の `std` が予約禁止であることを明記する。
  - 更新対象文書へ `import std;` を省略した代表受理例および識別子 `std` 衝突等の単一ファイル拒否例を掲載し、既存の `<!-- traits-example: ... -->` / `<!-- gt-example: ... -->` マーカーや `tests/std_core_functions/docs/expected-diagnostics.json`・`tests/generic_types/examples.json`・`tests/postfix_propagation/docs.py` の期待行・バイト位置を同期する。
  - 過去 14 仕様の原文ファイルは書き換えずに保持し、`.kiro/steering/roadmap.md` の Superseded Ownership 表へ本仕様 `std-prelude` の置き換え関係を記録する。
  - _Requirements: 4.3, 4.4_
  - _Boundary: Docs / Steering / Tests_
  - _Depends: 1.2, 2.1, 2.2_

- [x] 4.2 文書掲載例の 32 構成検証・単一/複数ファイル拒否検証および全体回帰スイートを実行する
  - 文書掲載の単一ファイル代表受理例（`import std;` 省略の `std.`・`bytes.find`・`checked_*` 等）を GCC と Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding の 32 構成で警告なくコンパイル・実行し、文書掲載の単一ファイル拒否例および複数ファイルディレクトリ拒否例（ローカル `std.cyt`、I/O エラー、識別子 `std` 衝突、非修飾 `Some(1)` 等）の終了コード 1・空 stdout・診断件数/順序/文面/範囲を両プロファイルで確認する。
  - 関連 doc 検証スクリプトをすべて実行する：`tests/traits/docs.py`（既定 `docs/TRAITS.md` と `--document docs/STD.md --compiler <cli> --diagnostics <observer>` の両方）、`tests/generic_types/docs.py`、`tests/postfix_propagation/docs.py`、`tests/checked_shifts/run_matrix.py --check-negative-controls`。
  - `cargo build --locked`、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --quiet`、`pwsh -NoProfile -File tests/run_compact.ps1` を実行し、全合格を確認する。
  - _Requirements: 4.1, 4.2, 4.3, 4.4, 4.5_
  - _Boundary: Docs / Steering / Tests_
  - _Depends: 3.1, 3.2, 3.3_
