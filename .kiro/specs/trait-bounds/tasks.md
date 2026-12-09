# 実装計画 (Implementation Plan)

要件（`requirements.md`）と設計（`design.md`）に対応する。対象版のハッシュは `spec.json` に記録する。工程の進行許可は `workflow-delegation.md` による仮決定で、正式なhuman承認は保留する。

## 共通の規則

- 記載順に直列で実装する。各sub-taskの完了時に `cargo build`（警告なし）、`cargo clippy --all-targets -- -D warnings`、`cargo test` が通り、Task 1 の互換比較 `tests/traits/compat.ps1` が通る状態を保つ（要件6.1）。
- C生成が入るまで（Task 5.2 まで）は、トップレベルに `trait` 宣言、`impl` 宣言、関数の境界、トレイト関数の呼び出しのいずれかを含み、ほかの診断がないプログラムを、最初にそれが現れた位置で1件の暫定診断 `traits code generation is not yet supported` で止める。ほかの診断が1件でもあれば暫定診断は出さない。診断を文言で絞り込む処理は書かない。
- 開始版は `76b9be6`（PR #104 を merge した main の先端）。
- 生成Cのビルドに使うフラグは、既存のE2Eのフラグ（`tests/let_else.rs` の `run_c` が使うもの）とする。

- [x] 1. 開始版の互換比較の基準を作る
  - `tests/let_else/compat.ps1`、`tests/let_else/compat/inventory.json`、`tests/let_else/compat/embedded/` を `tests/traits/` に写す。開始版を `76b9be6`、worktree を `target/wt-traits-base`、inventory のパスを `tests/traits/compat/inventory.json`、基準の出力先を `target/test-logs/traits/compat-baseline/` に変え、let-else 固有の入力は外す。比較対象は既存の全 `.cyt` と、Rustテスト中のインラインのソースとする。
  - `trait`・`impl`・`Self` を識別子として使う入力（`fn trait(x: i32)`、`let impl = 2;`、`struct Self { x: i32 }`、`fn f() { let x = ; trait(1); }`）を足す。`impl Box<i32> {}` と `struct Box<T: A> {}` は本featureで診断が変わりうる入力なので、比較対象に入れない（Task 6 で文書の oracle として扱う）。
  - 未変更のツリーとの比較がすべて一致し、生成Cを1文字変えた負対照が失敗することを確かめる。
  - _Requirements: 6.1_

- [x] 2. 構文と書き換え
- [x] 2.1 AST と構文解析
  - `src/ast.rs`: 設計の `TraitRef`、`TraitSignature`、`TraitDef`、`ImplDef`、`FunctionOwner`、`Expression::TraitFunction`、`Program.traits/impls`、`FunctionDef.owner/bounds` を足し、`FunctionDef` を作るすべての箇所を更新する。
  - 網羅的な `match` がコンパイルを通るよう、設計「`Expression::TraitFunction` の分岐」の全箇所（ast.rs、cnames.rs、codegen.rs、parser/const_syntax.rs、const_eval/check.rs、const_eval/uses.rs、evaluation.rs の3か所と :786-792 の assert、references.rs）に、`QualifiedName` と同じ扱いの分岐を足す。codegen.rs の呼び出しの出力は Task 5.2 で行う。
  - `src/parser.rs`、`src/parser/traits.rs`、`src/parser/generic_types.rs`、`src/parser/tagged_unions.rs`: トップレベルの分岐、回復点、`pub` / 属性、`parse_trait`、`parse_impl`、`Self` の置き換えと型の位置以外の `Self` の診断、関数の型仮引数の境界。
  - `docs/GENERIC_TYPES.md` の `trait` の例を、型仮引数を持つトレイトなど本featureでも拒否する形に替え、`specialization`（`impl Box<i32> {}`）の例と合わせて `tests/generic_types/examples.json` の oracle を記録し直す。`bound`（`struct Box<T: Total>`）は診断の文が変わった場合だけ記録し直す。`tests/generic_types/docs.py` が通ること。
  - パーサの単体テスト: 各宣言のAST（要件1.1、2.1の形）、要件1.5・1.6・1.9・2.5・6.2の診断と回復、`Self` の置き換えのspan、`impl` の中の `Self { .. }` の診断、境界のAST（要件4.1の形）。
  - _Requirements: 1.1, 1.5, 1.6, 1.7, 1.9, 2.5, 2.6, 6.2_
  - _Boundary: AST, Parser_

- [x] 2.2 モジュールの連結と書き換えの段
  - `src/modules.rs`: `traits` / `impls` の連結と `ImplId` の付け直し。
  - `src/trait_paths.rs` を作り、`src/lib.rs` の2つのコンパイル経路の両方で、意味解析の前に呼ぶ。関数本体と `const` の初期化式を書き換える。
  - 単体テスト: 書き換えの前後でspanが同じこと、import のあるプログラムとないプログラムの両方で書き換わること、`support.Score::<T>::score(a)` が書き換わること、パターンと括弧なしの形は書き換わらないこと、トレイトがなければ `Program` が変わらないこと。
  - _Requirements: 4.3, 6.1_
  - _Boundary: Modules, TraitPathRewrite_
  - _Depends: 2.1_

- [x] 2.3 暫定診断
  - `src/semantic.rs`: 共通の規則の暫定診断を出す。
  - テスト: 導入例が暫定診断1件だけで止まること。境界だけを持つプログラム、`impl` のないプログラムでも止まること。
  - 互換比較が通ること。
  - _Requirements: 6.1_
  - _Depends: 2.2_

- [x] 3. トレイト表・名前・入口関数
  - `src/semantic/traits.rs`: `TraitTable` を設計どおりに作り、`ResolvedGlobals` と一緒に作る。署名の解決、実装の解決、配置、一意性、登録規則、`lookup`、`resolve_trait_ref`。
  - `src/semantic.rs`: トレイト名の衝突表、`declaration_position` の `"trait"`、`impl` 関数の名前の検査・`main` の規則・31文字の検査からの除外、`raw_signatures` への追加。
  - `src/entry_point.rs`: 入口関数の検索から `impl` 関数を除く。
  - `impl` 関数の本体の検査は、型仮引数を持たない通常関数として既存の `Worklist::new` の起点から行われる。新しい処理は足さず、テストで確かめる。
  - テスト（`tests/traits.rs`、`rejects` は `tests/let_else.rs` から写す。本体にトレイト関数の呼び出しを含めない。各拒否のテストは、プログラム全体で診断がちょうど1件であることを期待する）: 要件1.2〜1.4、1.8、2.1〜2.4、2.8、2.9、3.1〜3.3の各診断を件数と位置で固定する。トレイトのモジュールと型のモジュールの2モジュール構成で、配置規則の両方向を確かめる。`impl` の誤りから「実装がない」の二次診断が出ないこと。`impl` 関数の本体の型の誤りが、呼ばれなくても報告されること。モジュールに `struct Self` があっても、`impl` の中の `Self` が実装する型を指すこと（要件1.7）。
  - _Requirements: 1.2, 1.3, 1.4, 1.7, 1.8, 2.1, 2.2, 2.3, 2.4, 2.7, 2.8, 2.9, 3.1, 3.2, 3.3_
  - _Boundary: TraitTable, GlobalNames, EntryPoint_
  - _Depends: 2.3_

- [x] 4. 呼び出しと境界の型検査、具体化
  - `src/semantic.rs`: `resolve_globals` で境界を解決し、重複と公開性を検査する。
  - `src/semantic/typing.rs`: `type_trait_call` と、汎用関数の呼び出しでの型仮引数の境界の検査。
  - `src/semantic/generic_types/uses.rs`: 型引数の使用の記録、汎用型の使用の検出、`prepare_call` での具体型の境界の検査と印。
  - `src/semantic/generic_types/functions/worklist.rs`: 境界違反の呼び出しを予約しないこと、具体化ごとの辺、経路の表示。
  - `src/semantic/tagged_unions.rs`: パターン中のトレイトのパスの診断。
  - テスト: 要件4.1〜4.8、5.1、5.2、5.4。宣言時の診断が具体化しない関数でも出ること、具体化の中の診断に経路が付くこと、境界違反が1件だけであること、`&Self` と `&mut Self` に `&a` と `&mut a` を渡せること、型引数のない・2つ以上の呼び出し、`const` の初期化式の中の呼び出し、括弧なしの形の診断、再入の経路に `Score::<W>::score` が出ること、`impl` 関数の本体の中のトレイト関数の呼び出しが検査されること。正しいプログラムは暫定診断1件だけで止まること。
  - _Requirements: 2.7, 3.4, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.8, 5.1, 5.2, 5.4_
  - _Boundary: Typing, GenericUses, Worklist_
  - _Depends: 3_

- [x] 5. C生成
- [x] 5.1 到達可能性と C 名
  - `src/validated.rs`: `is_impl`。`src/reachability.rs`: 起点からの除外と早期 `All` の条件。`src/cnames.rs`: `cytlus_impl_fn_{n}` と3か所での除外。
  - 単体テスト: 到達しない `impl` 関数が `KeepSet` に入らないこと（rootモジュールを含む）。`A_B`/`C` と `A`/`B_C`、Cキーワード名、同じモジュールの2つの `score` の `impl` 関数にそれぞれ別のC名が付くこと。
  - _Requirements: 5.6, 5.7_
  - _Boundary: Reachability, CNames_
  - _Depends: 4_

- [x] 5.2 呼び出しの出力と実行
  - `src/codegen.rs`: `TraitFunction` を呼び出し先とする呼び出しの出力。暫定診断とそのテストを消す。
  - テスト（`run_c` は `tests/let_else.rs` から写す）: 導入例が終了値42、モジュールをまたぐ具体化、move型への `impl`、`impl` 関数からのトレイト関数の呼び出し、rootモジュールの `impl` の `fn main` が入口にならないこと。生成Cに関数pointerの型や表がないこと。
  - `tests/traits/matrix.ps1`: 受理例を GCC/Clang × C99/C11/C17/C23 × hosted/freestanding × O0/O2 で警告なしにビルドし、終了値を確かめる。
  - 互換比較が通ること。
  - _Requirements: 5.3, 5.5, 6.1, 6.3_
  - _Boundary: Codegen_
  - _Depends: 5.1_

- [x] 6. 文書
  - `docs/TRAITS.md` を新設する（宣言、`impl`、境界、呼び出し、対象外の項目、拒否される形と正確な診断）。例には `<!-- traits-example: name -->` を付ける。現行の仕様だけを書き、変更履歴は書かない。
  - `docs/GENERIC_FUNCTIONS.md`、`docs/GENERIC_TYPES.md`、`docs/LANGUAGE_SPEC.md`（汎用関数の節と生成Cに含まれる宣言の節）の本文を更新する（例の oracle は Task 2.1 で記録し直し済み）。
  - `tests/traits/docs.py` を `tests/let_else/docs.py` から写し、let-else 固有の例の目印と検査を外して、`docs/TRAITS.md` のすべての例を検査する。期待する診断を1文字変えると失敗することを確かめてから戻す。
  - _Requirements: 6.2, 6.4_
  - _Depends: 5.2_

- [x] 7. 統合検証
  - 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` の全段、`tests/traits/compat.ps1`、`tests/traits/matrix.ps1`、`tests/traits/docs.py`、`tests/generic_types/docs.py` を最終版で通す。
  - 要件ごとの確認結果を `.kiro/specs/trait-bounds/validation.md` に記録する。設計と実装の食い違いがあれば、そこに挙げる。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 3.1, 3.2, 3.3, 3.4, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.8, 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.7, 6.1, 6.2, 6.3, 6.4_
  - _Depends: 6_
