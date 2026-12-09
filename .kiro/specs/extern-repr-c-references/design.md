# 外部C関数への `#[repr(C)]` 構造体参照の設計

## 概要

C ライブラリの宣言にある `const S *` を `&S`、`S *` を `&mut S` で表す（ここで `S` は非ジェネリックかつ非 `#[move]` の `#[repr(C)]` 構造体）。本設計は、通常コンパイル経路（`src/semantic.rs`）および汎用型コンパイル経路（`src/semantic/generic_types/globals.rs`）における外部関数仮引数の検査入口だけを拡張し、`parameter_type_syntax` の既存署名および既存呼び出し元（`src/semantic/traits.rs:772`、`src/semantic/generic_types/uses.rs:302,603`）は無変更のまま維持する。通過した宣言には通常関数の参照仮引数と同じ `ParameterPassing::Reference(Shared | Mutable)`・借用検査・評価計画・C 出力経路（`generate_struct` と `format_signature`）を再利用する。

## Boundary Commitments

- 本仕様が所有する責務は、Cytlus から同期的に呼ぶ `extern "C" fn` の参照仮引数（`&S` / `&mut S`、`S` は非ジェネリック `#[repr(C)]` 構造体）の宣言検査、既存の借用・評価順・到達可能性・生成 C 出力との統合、および `docs/LANGUAGE_SPEC.md`・`.kiro/steering/{tech.md,roadmap.md}` の仕様反映と検証である。
- Cytlus 側は宣言の型・`#[repr(C)]` 要件・モジュール可視性・固定名重複/署名統合・到達可能性・呼び出し元の借用/可変性/重なり・評価順序・生成 C の `typedef struct S` と `const S *` / `S *` prototype を検査・保証する。
- 別翻訳単位の C 実装は生成 C と同じターゲット ABI でビルドし、同じタグ、同じメンバー名と宣言順、再帰的に互換なメンバー型を持つ構造体を定義する。アライメントを含むレイアウトと、関数の戻り値・仮引数の型および参照先の `const` 修飾も一致させる。`int32_t` と `uint32_t` はサイズやオフセットが同じでも互換型ではない。既存の `generate_struct` と `format_signature` が出力する `typedef struct S { ... } S;` と `const S *` / `S *` はこの型互換の契約に従う。 [WG14 N1570 §6.2.7・§6.7.3](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)
- 呼び出し先の C 実装は、非 NULL で生存中のオブジェクトを呼び出し中だけ借用する。`const S *` の共有借用中は、他のエイリアスを含むすべての経路から借用範囲への書き込みを禁止する。`S *` の可変借用中は、借用した場所とその部分オブジェクトに重なる範囲の読み書きを、渡されたポインターとそこから導出したポインターに限る。重ならない兄弟フィールドや配列要素は独立した借用範囲とする。`bool` は 0/1 を保ち、解放、借用範囲外のアクセス、呼び出し後のポインター保持を禁止する。C 実装側の遵守はコンパイラの検査対象外とし、これらの条件を `docs/LANGUAGE_SPEC.md` に記載する。
- 生成 C は到達可能な参照先の構造体本体を出力する。同一翻訳単位の prototype 照合で `-include` するヘッダーには、不完全型タグ前方宣言 `struct S;` と `const struct S *` / `struct S *` を使う prototype を置く。C 実装が使う独立した完全定義は別翻訳単位のヘッダーに置く。
- `docs/LANGUAGE_SPEC.md` への手順追記時は、既存テスト `tests/extern_scalar_references/run_guide.py`（`"#### 整数を参照で渡す\n"` 〜 `"#### C実装とリンクする\n"`）および `tests/references/docs.py`（`"### 関数引数の参照\n"` 〜 `"### 外部C関数の呼び出し"`）の抽出範囲を壊さない独立した見出しへ配置する。

### Out of Boundary

- 既存の 8 整数参照仮引数（`extern-scalar-references`）および通常関数の第二級参照意味論の変更。
- `pub extern "C" fn`、`#[export]` 関数の参照引数・参照戻り値、`extern "C" fn` の参照戻り値、非 `#[repr(C)]` 構造体（`#[move]` のみを含む）・`bool`・浮動小数・`str`・`Unit`・`enum`・固定長配列・タプル・関数型・スライス・二重参照・型引数付き型への参照、未定義モジュール・未定義型名への参照の外部 C 境界での受理。
- 生ポインター、`NULL`、未初期化の出力先、C ヘッダーの自動取り込み、`#[repr(C)]` への追加属性（`packed` / `align` 等）。
- 生成 C におけるヘッダー出力モード追加、`#ifndef` ガード挿入、型消去ラッパー生成、または C 実装側ポインタ安全性（非 NULL・生存期間・エイリアス遵守・`bool` 値域）の静的/動的検証。
- `src/semantic/traits.rs` および `src/semantic/generic_types/uses.rs`（`signature` の `abi = None` を含む）の既存検査契約の変更。

### Allowed Dependencies

- コンパイラ実装の変更は `src/semantic.rs`（`NamedTypeResolver`、`parameter_type_syntax_with`、`resolve_parameter_type`）と `src/semantic/generic_types/globals.rs`（`check_globals`）に限定する。
- 下流フェーズ（`src/semantic.rs` の `validate_and_merge_fixed_names`・`validate_abi_type`・`validate_repr_c_definitions`、`src/reachability.rs`、`src/semantic/typing.rs`、`src/semantic/references.rs`、`src/semantic/evaluation.rs`、`src/codegen.rs`）および汎用型収集（`src/semantic/generic_types/uses.rs`）・トレイト検査（`src/semantic/traits.rs`）は既存インターフェースのまま読み取り・再利用のみ行い、外部 C 参照専用の特別分岐や C ランタイム支援シンボルを追加しない。
- 標準ライブラリ・オフライン環境前提を維持し、検証は `cargo test`・システム GCC/Clang（hosted / `--freestanding` `<stdint.h>` `<stdbool.h>` のみ）・既存 `tests/` スイートのみに依存する。

### Revalidation Triggers

- `src/semantic.rs` の `parameter_type_syntax`・`NamedTypeResolver`・`validate_repr_c_definitions`・`validate_abi_type`・`validate_and_merge_fixed_names` の署名やエラー報告規則が変更された場合。
- `src/semantic/generic_types/globals.rs` または `uses.rs` におけるモジュール解決・可視性・`extern_functions` 収集規則が変更された場合。
- `src/codegen.rs` の `#[repr(C)]` 構造体出力形式（`typedef struct S { ... } S;`）やプロトタイプ出力（`const S *` / `S *`）、または `src/reachability.rs` の外部関数仮引数からの型到達走査が変更された場合。
- `src/parser.rs` における `#[repr(C)] pub struct` 属性順や `extern "C" fn` 構文規則、あるいは `docs/LANGUAGE_SPEC.md` 内の既存検証用見出しアンカーが変更された場合。
- 呼び出しの借用、可変性、重なりの規則、または引数・添字の評価順、境界検査による停止、後置 `?` による早期返却の規則が変更された場合。`typing.rs`・`references.rs`・`evaluation.rs` と `codegen/{sequencing,propagation}.rs` の接続も対象とする。

## 構成とインターフェース

### 1. 宣言の受理と境界判定（通常経路と汎用型経路の統一）

現在の `parameter_type_syntax`（`src/semantic.rs:2343`）は `abi == Some(FunctionAbi::External)` のときに `arguments.is_empty()` かつ無修飾の 8 組込み整数名だけを許可している。これを以下のように拡張し、通常経路と汎用型経路で同一の判定規則を用いる。

1. **判定問い合わせの明確な契約（既存 `parameter_type_syntax` 署名の維持）**:
   - `parameter_type_syntax(syntax, abi, diagnostics)` は `parameter_type_syntax_with(syntax, abi, is_external_repr_c_struct, diagnostics)` に `|_, _| false` を渡す。判定の型は `impl Fn(Option<&str>, &str) -> bool` とする。通常経路の `resolve_parameter_type` と汎用型経路の `check_globals` は、それぞれ宣言の `ModuleId` をクロージャに捕捉する。
   - `TypeSyntax::Reference { amp_span, mut_span, referent, .. }` について、`abi == Some(FunctionAbi::External)` のとき次のいずれかなら許可し、それ以外は従来どおり `amp_span` に `"slice parameters cannot be used at the external C boundary"`（`TypeSyntax::Slice`）または `"references cannot be used at the external C boundary"` を出す:
     1. 既存の無修飾・引数なしの 8 組込み整数名（`module: None, arguments: []`、`primitive_type(name).is_some_and(|ty| ty.is_integer())`）
     2. 引数なしの型名 `TypeSyntax::Named { module: qualifier, name, arguments, .. }` で、`is_external_repr_c_struct(qualifier.as_deref(), name)` が `true` を返す場合。判定には宣言元モジュールまたは修飾名が指すインポート先で名前の収集に通った非ジェネリック構造体と `#[repr(C)]` 属性を使う。可視性と構造体定義・ABI の妥当性は後続の既存検査で確かめる。
2. **両コンパイル経路への接続（`traits.rs` / `uses.rs` は無変更）**:
   - **通常経路（`src/semantic.rs`）**: `NamedTypeResolver` に `fn is_repr_c_struct(&self, _id: StructId) -> bool { false }` を追加する。`RawGlobalIndex` は `self.struct_repr_c[id.0].is_some()` を返し、`ResolvedGlobals` / テスト用スライスリゾルバ `&[(String, StructId)]` は既定値 `false` を返す。`resolve_parameter_type` は `parameter_type_syntax_with` を呼び出し、渡すクロージャ内で `resolver.resolve_import` + `resolver.lookup_named_type` + `resolver.is_repr_c_struct` により上記判定を行う。
   - **汎用型経路（`src/semantic/generic_types/globals.rs`）**:
     - `globals.rs:124` の `check_globals` が `parameter_type_syntax_with` を呼び出し、`declarations`（`TypeDeclarations`）と `program.structs` を参照して「指定された `(module, qualifier, name)` が非ジェネリックの受け入れ済み `#[repr(C)]` 構造体宣言へ解決されるか」を同一規則で判定する。
     - `uses.rs:168-182,302` は外部宣言の `FunctionTypeScope.module` に宣言元を設定し、`abi = None` で参照先を取り出す。`scoped_type` はこのモジュールで型を解決し、結果を `instances.source_uses` に記録する。`check_globals` は境界判定を通過した参照先について、その記録を使う。`traits.rs:772` と `uses.rs:603` も既存のラッパーを呼ぶ。
     - 通常経路と汎用型経路で受理・拒否、借用、署名統合の規則を揃える。通常経路では境界拒否で参照先の解決を打ち切る。汎用型経路では境界判定に先立つ型収集が独自に診断するため、その件数・位置・文言を含めて経路ごとに検証する。外部宣言の `is_public` は `false` であり、`&m.Secret` の可視性診断は公開署名の検査とは独立した修飾型解決で発生する。
     - `import std;` 単独、独自のジェネリック型、ジェネリック関数の実際のインスタンス化、後置 `?` を含む呼び出しを別々の入力群で検証する。各入力群で、宣言の受理・拒否、借用検査、署名統合を通常経路と照合する。`import std;` は同梱のジェネリック型を読み込み、ジェネリック関数宣言・明示型引数付き呼び出しは `requires_function_instances` から関数のインスタンス化経路に入る。後置 `?` のケースは同梱 `std` 型を使い、引数の伝播計画も通す。
   - **構文上の補足（公開構造体の属性順）**: Cytlus パーサーでは公開構造体への属性指定は `#[repr(C)] pub struct S { ... }` の順のみ許可される（`src/parser.rs:606`、`tests/modules.rs:277, 1827, 1873`）。テストフィクスチャ・検証例・`docs/LANGUAGE_SPEC.md` 記載例はこの順序で記述する。
3. **境界エッジケースの振る舞い表**:

表の境界診断は `amp_span` の `references cannot be used at the external C boundary` を指す。スライスでは同じ位置の `slice parameters cannot be used at the external C boundary` を指す。`&&` はパーサーが外側と内側に同じ `amp_span` を割り当てる。拒否するケースはいずれも生成 C を出力しない。

| 入力パターン | 通常経路 | 汎用型経路・関数インスタンス化経路 |
|---|---|---|
| `&S`, `&mut S`, `&m.S`。有効な `#[repr(C)]` で、修飾名は公開型 | `ReferenceTarget` を通し、`ResolvedType::Struct(id)` で ABI 検査を通過 | 型収集結果の `ResolvedType::Struct(id)` で同じ ABI 検査を通過 |
| `&m.Secret`。非公開の `#[repr(C)]` | `ReferenceTarget` を通し、`resolve_type` の修飾型解決が `m.Secret` に `` struct `Secret` is not public in module `m` `` 1 件 | `scoped_type` の修飾型解決が同じ位置・文言で 1 件。外部宣言自体は非公開 |
| 空構造体、不正フィールド型、循環、`#[move]` 含有、C 固定名違反の `#[repr(C)]` 構造体への参照 | 収集済みの非ジェネリック `#[repr(C)]` 名なら境界判定を通す。構造体定義、ABI 型、循環の既存検査が診断 | 同じ検査を適用し、それぞれの経路で件数・位置・文言を検証 |
| `&Missing`、`&missing.S` | 境界診断 1 件 | 境界診断に加え、`Missing` に `` undefined type name `Missing` ``、または `missing` に `` unknown module `missing` ``。各入力で計 2 件 |
| `&Hidden`、`&m.Hidden`。非 `#[repr(C)]` で `m.Hidden` は非公開 | 境界診断 1 件 | `&Hidden` は境界診断 1 件。`&m.Hidden` は境界診断と `m.Hidden` の `` struct `Hidden` is not public in module `m` `` の計 2 件 |
| `&S<i32>`。`S` は非ジェネリック | 型引数により汎用型経路へ進む | 境界診断と `S<i32>` の `` expected 0 type arguments for `S`, found 1 `` の計 2 件 |
| `&G<i32>`、`&G`。有効な `struct G<T>` | 型引数またはジェネリック宣言により汎用型経路へ進む | `&G<i32>` は型引数の個数が一致し、境界診断 1 件。`&G` は境界診断と `G` の `` expected 1 type argument for `G`, found 0 `` の計 2 件 |
| `#[repr(C)] struct G<T>` に対する `&G<i32>`、`&G` | ジェネリック宣言により汎用型経路へ進む | 上の境界診断と型引数の規則に加え、属性の位置に `` generic structs cannot have `#[repr(C)]` `` |
| `&bool`、`&f32`、`&Enum`、`&[S]`。参照先の型名と要素型は有効 | 各入力で境界診断 1 件 | 各入力で同じ境界診断 1 件 |
| `&Unit`、`&&S` | 境界診断 1 件 | 境界診断に加え、`Unit` に `` `Unit` holds no value, so it cannot be used here ``、または内側の `amp_span` に `references to references are not allowed`。各入力で計 2 件 |
| `#[export] fn f(p: &S)`、`extern "C" fn f() -> &S`、`pub extern "C" fn ...` | 順に `&` で境界診断、`&` で `reference types are only allowed as function parameter types`、`pub` で `` `pub` is not allowed before `extern` `` | 左記の診断を維持 |

### 2. 署名・固定名統合・到達可能性

- 同一モジュールで同名の外部関数を複数宣言すると、関数宣言の収集時に後出の関数名へ重複診断を出す。異なるモジュールの同一固定名は `validate_and_merge_fixed_names` で `FunctionSignature` を比較する。引数ごとの具体型・値渡しと参照の区別・参照の共有と可変の区別・戻り値型がすべて一致するときに代表宣言へ統合し、相違があれば署名衝突を診断する。
- **到達可能性（`src/reachability.rs:45-125`）**:
  - `ModuleId(0)` の `extern "C" fn` および構造体は従来どおり保持される。
  - インポート先モジュールの `extern "C" fn` は呼び出し元から到達したものの代表宣言だけ `extern_canon[id.0] = true` となり、`src/reachability.rs:106-112` がその `signature.params` の `param.ty`（すなわち `ResolvedType::Struct(id)`）を `type_worklist` へ積む。
  - `used_type_closure` は `type_worklist` から構造体の全フィールド型を再帰的にたどり、重複を除いた `Vec<ResolvedType>` を作る。参照先とその入れ子構造体を出力し、非 root モジュールの未到達外部関数と、その関数からだけ使われる構造体を出力から除く。宣言の型・可視性・署名衝突の検査は到達可能性解析より前に行う。

### 3. 呼び出し元検査・評価順序・コード生成

- **借用・可変性・重なり検査（`src/semantic/typing.rs`, `src/semantic/references.rs`）**: 通常の関数および既存の整数外部参照と同じ `ParameterPassing::Reference` を用いるため、場所性（ローカル・構造体フィールド・配列要素・既存 `&S`/`&mut S` 再借用）、権限不一致、不変場所からの `&mut` 禁止、兄弟フィールド独立（`&mut seg.start`, `&mut seg.end`）および親子フィールド競合（`&seg`, `&mut seg.start`）、値引数との併用（`c_step(pt, &mut pt)`）は既存実装で処理する。
- **評価計画とコード生成（`src/semantic/evaluation.rs`, `src/codegen.rs`）**:
  - 引数は左から右へ 1 回ずつ評価する。後続引数より先に参照先を確定する必要があるとき、`EvaluationPlan::OrderedValues` の `OperandCapture::ReferenceAddress` が場所のアドレスを一時変数へ退避する。通常の参照引数のアドレス生成は `sequencing.rs` の `render_reference_value` から `AccessRender::address` を使う。
  - 後置 `?` がある引数列は `propagation.rs` の伝播計画も通る。`evaluate_propagation_ordered` は引数を順に処理して必要な値やアドレスを保存し、すべて完了した経路で呼び出しを組み立てる。配列添字の境界検査による停止や `?` の早期返却時は、以降の引数・添字と外部呼び出しを実行しない。
  - `src/codegen.rs` は `type_definitions`（`generate_struct`: `typedef struct S { ... } S;`）を `// Function Prototypes` より前に出力する。
  - `format_signature` は `ParameterPassing::Reference(Shared)` に `const S *{name}`、`Mutable` に `S *{name}` を生成する。`c_base_type` が参照先の固定名 `S` を返す。呼び出しはその場所のアドレスを渡し、順序確保に必要な一時変数にもアドレスだけを保持する。動的確保や参照用外部シンボルは発生しない。

## File Structure Plan

| ファイル | 区分 | 役割 |
|---|---|---|
| `src/semantic.rs` | 変更対象 | `NamedTypeResolver::is_repr_c_struct` 追加、`parameter_type_syntax`（既存署名維持・委譲）＋`parameter_type_syntax_with` / `resolve_parameter_type` の非ジェネリック `#[repr(C)]` 構造体参照受理と境界維持、既存 `validate_and_merge_fixed_names`・`validate_abi_type`・`validate_repr_c_definitions` の再利用 |
| `src/semantic/generic_types/globals.rs` | 変更対象 | 汎用型コンパイル経路の `check_globals` から `parameter_type_syntax_with` を呼び出し、`declarations` と `program.structs` に基づく同一の `#[repr(C)]` 構造体参照判定を実行 |
| `src/semantic/traits.rs`, `src/semantic/generic_types/uses.rs` | 無変更（既存維持） | `parameter_type_syntax` の既存署名をそのまま呼び出し続ける既存呼び出し元（`uses.rs:302` の `abi = None` および `uses.rs:603`・`traits.rs:772` を無変更維持） |
| `src/reachability.rs`, `src/semantic/typing.rs`, `src/semantic/references.rs`, `src/semantic/evaluation.rs`, `src/codegen.rs`, `src/parser.rs` | 無変更（既存再利用） | 到達可能性走査・借用/重なり検査・評価計画・`generate_struct`/`format_signature` による C 出力・`#[repr(C)] pub struct` 構文規則を既存実装のまま再利用・参照 |
| `tests/extern_repr_c_references.rs` | 新規作成 | Rust 公開入口テスト（宣言受理・拒否・無効 `#[repr(C)]`・非公開/公開モジュール・統合・署名衝突・到達可能性・借用/競合・評価順・生成 C 形状） |
| `tests/extern_repr_c_references/` | 新規作成 | Cytlus 入力、不完全タグ前方宣言ヘッダー `forward.h` と負の対照、別翻訳単位の C ヘッダーと `vendor.c`、`run_abi.py`・`run_effects.py`・`run_guide.py`・互換比較 `compat.py` と開始版に紐づく入力一覧 |
| `.github/workflows/ci.yml` | 変更対象 | 外部 C 整数参照と同様に `run_abi.py`・`run_effects.py`・`run_guide.py` を個別に実行する検証ステップ |
| `docs/LANGUAGE_SPEC.md`, `.kiro/steering/{tech.md,roadmap.md}` | 変更対象 | 外部 C 関数における `&S` / `&mut S`（`#[repr(C)]` 構造体）仕様・別翻訳単位手順・C 側同期借用契約・`#[repr(C)] pub struct` 記述・対象外一覧の更新 |

## 要件との対応

| 要件 | 設計・実装箇所 | 検証手段 |
|---|---|---|
| 1.1, 1.2, 1.3, 1.4, 1.5 | `src/semantic.rs`, `src/semantic/generic_types/globals.rs` | Rust 結合テストで受理（同じ宣言に共有・可変の構造体参照、整数値、構造体値、整数参照を混在させ、生成プロトタイプの各仮引数の型と順序まで照合する例を含む）・欠陥 `#[repr(C)]`・非 `#[repr(C)]`・型引数・`&m.Secret`・`#[export]`・戻り値・`pub extern` を検査し、拒否時の件数・位置・文言と生成 C が空であることを経路ごとに確認 |
| 1.6, 1.7 | 宣言収集、`validate_and_merge_fixed_names`、`src/reachability.rs` | 同一モジュール内重複、モジュール間の統合・署名衝突、root 保持、到達先の入れ子型出力、未到達の外部宣言とその専用型の除外を確認。非 root の未到達な外部宣言でも、型不正・修飾名の可視性違反・署名衝突を別々の負例で診断する |
| 2.1, 2.2, 2.3, 2.4, 2.5 | `globals.rs`、`typing.rs`、`references.rs` | 借用・再借用・兄弟フィールド・配列要素・値との併用・親子競合を通常関数と比較。`import std;` 単独、独自ジェネリック型、ジェネリック関数のインスタンス化、後置 `?` を個別に検証 |
| 2.6, 3.2, 3.3, 4.1 | `evaluation.rs`, `codegen.rs` | GCC/Clang × hosted/freestanding で副作用順・境界停止・`?` 退出・アドレス同値/非同値・入れ子/配列書き戻し・隣接保持・`nm` 未定義シンボル比較・freestanding `#include` 確認 |
| 3.1, 4.2, 4.3 | `codegen.rs`, `tests/extern_repr_c_references/` | GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2` の 16 構成で同一翻訳単位を照合し、正例と負の対照 4 件を各構成で確認。別翻訳単位は hosted/freestanding を加えた 32 構成でリンク・実行 |
| 3.4 | `docs/LANGUAGE_SPEC.md`, `tech.md`, `roadmap.md` | 既存抽出範囲（`run_guide.py` / `references/docs.py`）の非破壊確認＋新ガイド節からの機械抽出ビルド実行 |
| 4.4 | 開始版 `1d2ed3b0` に紐づく入力一覧と CLI 互換比較 | Rust テスト埋め込み・複数モジュールを含む入力一覧を固定し、除外理由を記録。両プロファイルで同じ入力パスから実行し、終了コードと stdout/stderr の生バイト列を照合 |

## 検証方法

1. Rust 公開 API 結合テストでは `TargetProfile::Hosted` と `TargetProfile::Freestanding` を各ケースに適用する。新規の `extern_repr_c_references` と既存の `extern_scalar_references`・`second_class_references`・`repr_c_structs`・`modules` を含む `cargo test` を通す。通常経路、汎用型経路、関数インスタンス化経路では診断件数、順序、ファイルとソース範囲、文言を検証する。

2. `run_abi.py` は GCC と Clang、`-std=c99` / `-std=c11` / `-std=c17` / `-std=c23`、`-O0` / `-O2` の直積 16 構成で同一翻訳単位を照合する。正例の `forward.h` は `struct Point; struct Segment; void inspect(const struct Point *, struct Segment *);` を独立に宣言する。負の対照では正例から仮引数を一つずつ置き換える。`struct Point *` で `const` 欠落、`const struct Segment *` で `const` 過剰、`const struct Other *` でタグ変更、`struct Point` で値渡しを検証する。別タグもファイルスコープで前方宣言する。各構成で正例の成功と、負の対照 4 件がいずれも `inspect` の prototype の型衝突で失敗することをコンパイラの診断で確認する。

   コマンド例の `CYTLUSC` は検証対象 CLI、`CC`・`STD`・`OPT` は各構成の C コンパイラ・規格名・最適化オプション、`OUT` は当該構成の出力先とする。`HEADER` は正例と各負の対照のヘッダーに切り替える。

   ```sh
   "$CYTLUSC" tests/extern_repr_c_references/abi.cyt > "$OUT/abi.c"
   "$CC" "-std=$STD" "$OPT" -pedantic-errors -Wall -Wextra -Werror -include "$HEADER" -c "$OUT/abi.c" -o "$OUT/abi.o"
   ```

3. `run_effects.py` は上記 16 構成に hosted と freestanding を加えた 32 構成で、生成 C と `vendor.c` を別々にコンパイルしてリンク・実行する。C 実装側の完全定義には境界契約どおりの型を使い、レイアウトも照合する。照合は `tests/repr_c/layout.c` を手本にした `layout.c` で行う。`layout.c` は生成 C を `#include` し、`vendor.c` と同じメンバー列を別タグで写した型を並べ、各型について `sizeof` と全フィールドの `offsetof` が一致することを検査する。各構成でこれをコンパイル・実行し、終了コード0と空の標準エラー出力を成功とする。不一致は検査行から決まる非0の終了コードと、標準エラー出力の不一致項目で報告される。全フィールドの読み取り、同一オブジェクトでの `a == b` と別オブジェクトでの `a != b`、入れ子・配列要素の書き戻しと隣接部分の保持、引数の評価順を実行で確認する。

   hosted の生成と C オブジェクトのコンパイルを次の引数で行う。`FIXTURES` は `tests/extern_repr_c_references`、`MODE` は実行するケース番号とする。

   ```sh
   "$CYTLUSC" "$FIXTURES/effects.cyt" > "$OUT/generated.c"
   "$CC" "-std=$STD" "$OPT" -pedantic-errors -Wall -Wextra -Werror -c "$OUT/generated.c" -o "$OUT/generated.o"
   ```

   freestanding では生成時と生成 C のコンパイル時に次の引数を使う。

   ```sh
   "$CYTLUSC" --freestanding "$FIXTURES/effects.cyt" > "$OUT/generated.c"
   "$CC" "-std=$STD" "$OPT" -pedantic-errors -Wall -Wextra -Werror -ffreestanding -fno-builtin -c "$OUT/generated.c" -o "$OUT/generated.o"
   ```

   両プロファイルで `vendor.c` はホスト用としてコンパイルし、同じ C コンパイラと ABI でリンクする。Windows では実行ファイル名に `.exe` を付ける。

   ```sh
   "$CC" "-std=$STD" "$OPT" -pedantic-errors -Wall -Wextra -Werror -c "$FIXTURES/vendor.c" -o "$OUT/vendor.o"
   "$CC" "-std=$STD" "$OPT" "$OUT/generated.o" "$OUT/vendor.o" -o "$OUT/effects"
   "$OUT/effects" "$MODE"
   ```

   ホスト側の観測コードは副作用ログを都度 `fflush(stdout)` する。境界停止では hosted の `abort()` を `SIGABRT` ハンドラーで観測して `_Exit(43)`、freestanding の `cytlus_trap_handler` で `_Exit(42)` とする。各停止コードと停止までのログを照合し、以降の評価と外部呼び出しが実行されないことを確認する。後置 `?` は戻り値と早期返却までのログを照合する。`nm -u` または `llvm-nm -u` で同じプロファイル・構成の値渡し対照と生成オブジェクトの未定義シンボルを比較し、参照渡しによる追加依存がないことを確かめる。freestanding の生成 C の `#include` は `<stdint.h>` と `<stdbool.h>` のみとする。

4. `compat.py` は開始コミット `1d2ed3b00c85f772806dc24e3e63954eeec40bfb` にある現行コーパスを入力一覧に固定する。リポジトリに保存された `.cyt` と掲載例に加え、`extern_scalar_references.rs`・`second_class_references.rs`・`repr_c_structs.rs` などの Rust テストに埋め込まれた文字列を、テンプレートの展開結果も含めてファイルに復元する。`compile_program` 向けの複数モジュール入力はエントリと全モジュールを相対パスごとに復元し、エントリ単位で比較する。既存のハーネスが実行時に組み立てる入力も採取元に含める。例として、`tests/extern_scalar_references/run_abi.py` が型の組み合わせから生成する `.cyt` と、`tests/result_errdefer/run_integration.py` が JSON から復元する拒否例がある。開始版のスクリプトとデータで生成した CLI 入力をファイルに書き出し、生成元のスクリプトとケースを由来として記録する。

   一覧には開始コミット、入力の由来、エントリパス、構成ファイルのパスと SHA-256、比較対象か除外かの判定、除外理由を保存する。エントリとして使わない補助モジュールは所属ケースの構成ファイルとして載せ、CLI 入力にならない断片は元のテストと除外理由を記録する。要件 4.4 の比較から除外する既存入力は、外部関数の仮引数に解決可能な `#[repr(C)]` 構造体参照を含むものとし、無効な定義とインポート先の非公開型も含める。これらの差分は入力ごとに理由と期待結果を別の検証で固定する。

   新旧 CLI の実行ファイルと SHA-256 を記録する。両者を同じ作業ディレクトリで、同じエントリパス・同じファイル内容・同じ引数に対して実行する。hosted は通常の CLI、freestanding は `--freestanding` を使う。各入力・各プロファイルについて終了コードを数値で比較し、標準出力と標準エラー出力を改行も含む生バイト列で比較する。

5. `run_guide.py` は `docs/LANGUAGE_SPEC.md` の新しい節から掲載例を自動抽出し、GCC/Clang と両プロファイルでビルド・実行する。既存の `tests/extern_scalar_references/run_guide.py` と `tests/references/docs.py` も実行して既存見出しからの抽出を確認する。

6. 完了ゲートでは `pwsh -NoProfile -File tests/run_compact.ps1` の全 16 段、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、変更ファイルの `cccc` 計測、`kiro-validate-impl` 独立監査に加えて、次のコマンドを個別に実行する。`START_CYTLUSC` は開始コミットでビルドした CLI とする。CI の外部 C 参照検証ステップでも、整数参照と同じ方式で ABI・実行・ガイドの三つを個別に起動する。

   ```sh
   python3 -B tests/extern_repr_c_references/run_abi.py "$CYTLUSC"
   python3 -B tests/extern_repr_c_references/run_effects.py "$CYTLUSC"
   python3 -B tests/extern_repr_c_references/run_guide.py "$CYTLUSC"
   python3 -B tests/extern_repr_c_references/compat.py "$START_CYTLUSC" "$CYTLUSC"
   ```
