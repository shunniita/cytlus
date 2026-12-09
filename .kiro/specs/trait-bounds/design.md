# Design Document: trait-bounds

## Overview

トレイト宣言・`impl トレイト for 型`・汎用関数の型仮引数への境界・`トレイト::<型>::関数(引数)` を、既存の汎用関数と関数呼び出しの仕組みに載せて実装する。新しい実行時の仕組みは作らない。

- 構文: トップレベルの `trait` と `impl` を、`pub` と同じく文脈で判断するキーワードとして読む。`Score::<T>::score(a)` は今の構文解析でも enum の値 `Expression::Constructor` として読まれる。
- 書き換え: モジュールを1つの `Program` へまとめた直後に、新しい段 `src/trait_paths.rs` が、型名がトレイトを指す `Constructor` を `Expression::Call { function: TraitFunction { .. } }` へ書き換える。トレイト名と enum 名は同じ衝突表にあるので、名前だけで判定できる。これで型検査・評価順序・move・参照・C生成は、呼び出しの既存の経路を通る。`Constructor` を enum の値と仮定する十数か所（codegen、sequencing、evaluation、moves/flow、references、const_eval、cnames）は変えずに済む。
- `impl` の関数: 通常の `FunctionDef` として `program.functions` へ追加し、所属を `FunctionOwner::Impl(ImplId)` で示す。本体の検査、具体化、`CallTarget::Direct` による直接呼び出し、到達可能性の走査は既存の経路を使う。名前の検査、`main` の扱い、到達可能性の起点、C名の割り当てからは除外する。
- 意味解析: 新しい `src/semantic/traits.rs` がトレイト表と実装表を作る。境界の検査は、汎用関数の具体化を予約する前に行う。

トレイトを使わないプログラムでは、どの段の出力も変えない（要件6.1）。書き換えの段は、トレイトが1つもなければ何もしない。

## Architecture

```mermaid
flowchart LR
  P[parser.rs / parser/traits.rs<br/>trait, impl, bounds] --> M[modules.rs<br/>merge, re-index ImplId]
  M --> RW[trait_paths.rs<br/>Constructor -> Call TraitFunction]
  RW --> G[semantic.rs<br/>globals, names, bounds]
  G --> T[semantic/traits.rs<br/>TraitTable]
  T --> TY[semantic/typing.rs<br/>type_call: TraitFunction callee]
  TY --> W[worklist.rs<br/>bound check before reserve,<br/>instance-dependent edges]
  W --> V[validated.rs<br/>is_impl]
  V --> R[reachability.rs / entry_point.rs]
  V --> C[cnames.rs]
  C --> CG[codegen.rs<br/>direct call]
```

## Boundary Commitments

- 本specが持つもの: トレイト・`impl`・境界の構文、トレイトのパスから呼び出しへの書き換え、トレイト表と実装表、トレイト関数の呼び出しの型付けと解決、具体化時の境界検査、`impl` 関数の名前空間・入口関数・到達可能性・C名、利用者向けの文書と検査スクリプト。
- `impl` 関数の本体と、書き換え後のトレイト関数の呼び出しには、copy/move、参照仮引数、評価順序、defer、検査付き算術の既存の規則がそのまま適用される。本specはそれらの規則を変えない。

## Out of Boundary

- メソッド構文、組み込み境界、既定の関数本体、関連型・関連定数、型仮引数を持つトレイト・トレイト関数・`impl`、`where` 節、型引数付きstruct/enumの型仮引数への境界、型を指定しない `impl`、動的dispatch、型引数の推論、トレイトの継承、タプル型への `impl`、`impl` 内の `const fn`。いずれも要件のとおり拒否または対象外とする。
- 汎用関数の具体化アルゴリズムと再入の判定規則そのもの（generic-functions の所有）。本specは辺の入力を足すだけである。

## Allowed Dependencies

- 既存の `parse_function_header`、`parse_function`、`parse_type_parameters`、`parse_named_path`、`resolve_type`、`resolve_import`、`report_duplicate`、`contains_non_pub_type_of`、`type_call` / `call_signature`、`Worklist`、`NameRegistry`、`KeepSet`。
- 新しい外部crateは追加しない（steering `tech.md`）。

## Revalidation Triggers

- `lib.rs` のコンパイル経路（import の有無による `compile_program` と `compile_with_profile` の分岐）を変える変更。書き換えの段を両方の経路で呼ぶ前提が崩れる。
- `Expression` に variant を足す変更、または `Call` の呼び出し先の形を仮定する箇所を増やす変更。`TraitFunction` の分岐を足す箇所が増える。
- `Expression::Constructor` の構文解析や、トレイト名と enum 名の衝突表を変える変更。書き換えの判定が変わる。
- 再入検査の辺の作り方（worklist.rs:84-133）や経路の表示（:194-215）を変える変更。要件5.4の検出と表示が変わる。
- トップレベルの回復点（`at_declaration_start`）を変える変更。要件1.6と6.1を再確認する。

## Components

### AST (`src/ast.rs`)

```rust
pub struct TraitRef {
    pub module: Option<Identifier>,   // `support.Score` の `support`
    pub name: Identifier,
    pub span: Span,
}

pub struct TraitSignature {
    pub token: Token,                 // `fn`
    pub name: Identifier,
    pub params: Vec<Parameter>,       // `Self` は TypeSyntax::Named { name: "Self" } のまま
    pub return_type: Option<TypeSyntax>,
}

pub struct TraitDef {
    pub token: Token,                 // `trait`
    pub module: ModuleId,
    pub public: Option<Span>,
    pub name: Identifier,
    pub signatures: Vec<TraitSignature>,
}

pub struct ImplDef {
    pub token: Token,                 // `impl`
    pub module: ModuleId,
    pub trait_ref: TraitRef,
    pub self_type: TypeSyntax,
    pub header_span: Span,            // `impl` から型の終わりまで
}

pub enum FunctionOwner { TopLevel, Impl(ImplId) }

// Expression に追加する呼び出し先。書き換えの段だけが作る。
TraitFunction {
    trait_ref: TraitRef,
    type_arguments: Vec<TypeSyntax>,  // `::<T>` の中身。正しい形では1つ
    type_arguments_span: Option<Span>,// `::<T>` 全体。書かれていなければ None
    name: Identifier,                 // `score`
    span: Span,                       // `Score`（または `support`）から `score` まで
}
```

- `Program` に `traits: Vec<TraitDef>` と `impls: Vec<ImplDef>` を足す。`ImplId(usize)` は `program.impls` の位置。`impl` の関数は `owner` で引く。`ImplDef` に関数の一覧は持たせない。付け直す番号を `ImplId` の1種類にするためである。
- `FunctionDef` に `owner: FunctionOwner` と `bounds: Vec<Vec<TraitRef>>` を足す。`bounds` は `type_parameters` と同じ長さで、境界のない型仮引数は空とする。`type_parameters: Vec<Identifier>` は変えない。
- `FunctionDef` を作るすべての箇所で `owner: TopLevel` と空の `bounds` を設定する。

### Parser (`src/parser.rs`, `src/parser/traits.rs`, `src/parser/generic_types.rs`, `src/parser/tagged_unions.rs`)

- `parse_program`（parser.rs:195-295）の分岐に次を加える。
  - `Ident("trait")` の次が `Ident`: `parse_trait(None)`。
  - `Ident("pub")` の次が `Ident("trait")` で、その次が `Ident`: `parse_trait(Some(pub_span))`。
  - `Ident("impl")` の次が `Ident`: `parse_impl()`。
  - どれにも当たらない `trait` / `impl` は今と同じ既定の分岐へ流れ、同じ診断になる（要件6.1）。
- `at_declaration_start`（parser.rs:338）、`advance_failed_declaration_start`、tagged_unions.rs:80-95 の独立した宣言開始の判定に、上の3つの形を次のトークンまで見て加える。`trait(1);` のような識別子としての使用は回復点にならない（要件1.6）。
- `pub impl` と、属性に続く `trait` / `impl` は、`pub` / 属性の位置に1件の診断を出し、宣言は読み進める（要件1.9）。
- `parse_trait`（新設）: 名前の後に `<` があれば1件の診断を出し、対応する `>` まで読み捨てる（要件1.5）。本体の `fn` で始まる項目を `parse_function_header` で読む。`;` が続けば署名とする。`{` が続けば1件の診断を出してブロックを読み捨てる。型仮引数付きの署名、属性、`fn` 以外の項目もそれぞれ1件の診断を出して次の項目へ進む。
- `parse_impl`（新設）: トレイト名を `parse_named_path` で読み、`Ident("for")` を要求する。`for` がなければ（`impl Box<i32> {}` を含む）、`impl` の位置に「`impl` requires `TRAIT for TYPE`」を1件出し、`{ … }` を読み捨てる（要件6.2）。型は `parse_type` で読む。本体の関数は `parse_function` と同じ処理で読む。`pub`、`const`、属性、`extern` を前に置いた関数と、型仮引数を持つ関数は1件の診断を出す（要件2.5）。読んだ関数は `owner: Impl(id)` を付けて `program.functions` へ追加する。
- `Self` の置き換え（要件1.7、2.6）: `parse_impl` は parser の `self_type: Option<TypeSyntax>` に型を設定する。`parse_type` で型の位置の名前 `Self` に出会ったら、型の複製を返す。複製の外側のspanだけを `Self` のspanにし、内側の型は `impl` の見出しのspanのままにする。外側と内側のspanが同じになると、型の使用箇所の表（instances.rs:102-106）の一意性が崩れるためである。内側の型の診断は `impl` の見出しを指す。見出しの型が解決できない場合、その誤りは見出しで1件だけ報告し、複製では報告しない。`Self { .. }`（struct literal）と `Self::V(..)`（enum のパスとパターン）は型の位置ではないので置き換えない。トレイトか `impl` の中でこの形の `Self` を書くと、1件の診断「`Self` can only be used as a type here」を出す。これで、モジュールに `struct Self` があっても `impl` の中から名指しできない（要件1.7）。要件2.6の「型として受け付ける位置」は型の位置だけを指す。
- 境界: `parse_type_parameters`（generic_types.rs:24-59）で、`for_function` のとき名前の後に `:` があれば、`TraitRef` を `+` 区切りで読む。struct/enum（`for_function = false`）は今の `expect_type_close` の診断を保つ（要件6.2）。

### Modules (`src/modules.rs`)

- モジュールを1つの `Program` へまとめる処理（:502-505）で、`traits` と `impls` も `ModuleId` を付けて連結する。各モジュールの関数の `owner: Impl(id)` を、それまでに連結した `impl` の数だけずらす。

### Trait path rewrite (`src/trait_paths.rs`, 新設)

- 入口は `pub(crate) fn rewrite(program: &mut Program)`。`lib.rs` の2つの経路の両方で、意味解析の前に呼ぶ。import のあるプログラムは `compile_program` の連結の後（lib.rs:75-76）、import のないプログラムは `compile_with_profile` の `analyze_program` の前（lib.rs:145 の前）である。`Parser` から直接 `validate_program` を呼ぶ単体テストのうちトレイトを使うものは、この関数を呼んでから検査する。
- モジュールごとのトレイト名の集合を作る。`support.Score` の `support` は、`program.imports` の `Import { module, target_module }`（ast.rs:12-16）を走査して `ModuleId` に解決する。`ResolvedGlobals::resolve_import`（semantic.rs:2122-2131）と同じ走査である。
- すべての関数本体と `const` の初期化式を走査し、`Expression::Constructor { type_name: Named { module, name, arguments, .. }, variant, arguments: call_args, .. }` のうち、`(解決したモジュール, name)` がトレイトであるものを、`Expression::Call { function: TraitFunction { type_arguments: arguments, .. }, type_arguments: None, arguments: call_args, .. }` に置き換える。型引数の個数にかかわらず必ず書き換え、個数の誤りは型検査が報告する（要件4.6）。書き換えの段は診断を出さない。spanは書き換えの前後で変わらない（`Call` のspanは呼び出し先の先頭から `)` まで）。
- `const` の初期化式の中のトレイト関数の呼び出しは、書き換えた後、既存の診断「constant expressions require a direct const function call」（const_eval/check.rs:298-306）で拒否される。これを文書に記録する。
- パターンの `Constructor` は書き換えない。パターン中のトレイトのパスは、enum の解決（tagged_unions.rs:340-400）の手前で1件の診断にする（要件4.7）。
- `Score::<T>::score` を括弧なしで書くと、構文解析が「expected `(` after the variant name」を1件出す（tagged_unions.rs:175）。これを要件4.7の「値として使う」場合の診断とし、文書と検査に記録する。
- トレイトが1つもなければ走査しない（要件6.1）。

### Trait table (`src/semantic/traits.rs`, 新設)

```rust
pub(crate) struct TraitTable {
    traits: Vec<ResolvedTrait>,                         // TraitId = program.traits の位置
    by_name: HashMap<(ModuleId, String), TraitId>,
    impls: HashMap<(TraitId, ResolvedType), ImplEntry>, // ResolvedType は Hash + Eq（types.rs:876）
}
struct ResolvedTrait { signatures: Vec<ResolvedSignature> }
struct ResolvedSignature { name: String, params: Vec<SelfOrType>, ret: SelfOrType }
enum SelfOrType { Self_, RefSelf { mutable: bool }, Type(ResolvedType), Unit }
struct ImplEntry { impl_id: ImplId, functions: HashMap<String, FunctionId> }
```

- `TraitTable` は `ResolvedGlobals` と一緒に作り、`ResolvedGlobals` から参照する。具体化の検査（worklist.rs:365-428）は globals を作り直すので、トレイト表も同じ入力から作り直す。`impls` の鍵の型は、作り直した globals で解決した型である。
- 署名（要件1.2、1.4、1.8）: 型をトレイトのモジュールで解決する。`Self` は `Self`・`&Self`・`&mut Self` の形だけを許し、他の型に含まれる `Self` は1件の診断にする。同名の署名を検査する。pubトレイトの署名に非公開の型があれば、既存の診断を出す。
- 実装（要件2.1〜2.4、2.9、3.1〜3.3）: トレイト名を解決し、未定義・トレイト以外・非公開なら診断を出す。型を解決し、要件2.1の具体型でなければ診断を出す。配置規則を、型の外側の名前付き型が宣言されたモジュール（配列なら要素型の規則）とトレイトのモジュールで判定する。同じモジュール内の重複を検査する。各署名で `Self` を型に置き換え、`impl` 関数の引数の数・型・戻り値の型と比べる。
- 登録: トレイトと型の両方が解決できた組は、適合や配置に誤りがあっても `impls` に登録する。足りない関数の呼び出しは、`lookup` が関数を見つけられなかったときに黙って打ち切る。こうすると `impl` の誤りから「実装がない」という二次診断が出ない。
- `lookup(trait, &ResolvedType)`: プログラム全体の表から引く（要件3.4）。
- `resolve_trait_ref(module, &TraitRef)`: 境界と呼び出しで共通に使う。`module.A` は `resolve_import` で解決する。

### Global names and visibility (`src/semantic.rs`, `src/entry_point.rs`)

- `collect_globals_with_constants`（:128-276）でトレイト名を struct・enum・関数と同じ衝突表へ登録し、重複は `report_duplicate(.., "trait", ..)` で報告する（要件1.3）。`declaration_position` に `"trait"` を加える。
- `collect_functions_with_constants`（:343-416）は、`owner: Impl(_)` の関数について、`seen_functions` の一意性、struct/enum/import 名との衝突、`main` の規則（:361-373）を適用せず、`function_names` にも登録しない。`raw_signatures` への追加（:407-416）は行う。`FunctionId` はその位置だからである。:467 の31文字の名前の衝突検査と、:2618-2632 の `main` の検索からも除く。これで `score(x)` はトップレベルの関数だけを指し、トップレベルの `fn score` と衝突しない（要件2.8）。
- `entry_point.rs:42-46` の入口関数の検索から `impl` 関数を除く。rootモジュールの `impl` に `fn main` があっても、Cの入口にならない。
- 境界（要件4.1、4.2）: `resolve_globals`（:2317）で各関数の `bounds` を `resolve_trait_ref` で解決し、同じトレイトの重複を診断する。`pub fn` の境界が非公開のトレイトを指せば、:2403 と同じ診断を出す。解決した境界を関数ごとの `Vec<Vec<TraitId>>` として `ResolvedGlobals` に持つ。

### Typing (`src/semantic/typing.rs`, `src/semantic/generic_types/uses.rs`)

- `type_call`（typing.rs:2908）で、呼び出し先が `TraitFunction` の場合を、呼び出せない式として報告する `other` の分岐（:984）より前に調べ、`type_trait_call` へ進む。引数の型付け・参照・評価順序は通常の呼び出しの処理をそのまま使う（要件4.8）。
  1. `trait_ref` を解決する。関数名がトレイトの署名になければ1件の診断を出す。型引数が書かれていなければ呼び出しの位置に、2つ以上なら2つめの位置に1件の診断を出す（要件4.6）。
  2. 型引数を解決する。囲む関数の型仮引数（`OpaqueParameter`）なら、その境界にトレイトが含まれるかを調べ、含まれなければ型引数の位置に1件の診断を出す（要件4.4）。宣言時の本体の検査は型仮引数を不透明なまま調べるので、具体化しない関数でも診断が出る。型仮引数を含むが型仮引数そのものではない型にも1件の診断を出す（要件4.6）。
  3. 具体型なら `lookup` で実装を引く。なければ呼び出しの位置に1件の診断を出す（要件4.6）。ただし具体化の中（`source_types.active` が具体化）では出さない。境界の検査が具体化の前に済んでおり、ここで実装がないのは、境界の検査、境界の解決、`impl` の検査、宣言時の検査のどれかで既に診断が出ている場合だけだからである。診断が既にあることを `debug_assert!` で確かめる。診断があれば `analyze_program` は `Err` を返すので、型の付かない呼び出しが到達可能性やC生成に届くことはない。
  4. 署名の `Self` を型に置き換えた署名で、引数を通常の呼び出しと同じく検査し、戻り値の型を付ける（要件4.3）。
  5. 具体型の実装が引けたら、`record_direct_call` に加えて `direct_targets` にも記録する（typing.rs:2995 と同じ）。具体化した本体の検査（worklist.rs:473、:683-711）では `T` が具体型に解決されるので、必ずこの経路を通る（要件5.3）。
- 汎用関数の呼び出しで、各型仮引数の境界を検査する（要件4.5）。型引数が囲む関数の型仮引数なら、その境界が要求するトレイトを含むかを調べ、含まなければ型引数の位置に1件の診断を出す。具体型の型引数は uses.rs で検査する。
- `generic_types/uses.rs`:
  - `collect_block`（:141-210）の `walk_body` に `TraitFunction` の分岐を足し、各型引数を `scoped_type(ty, TypePosition::TypeArgument, scope, ..)` で記録する。型検査の `resolve_type` は `source_type(span)` を通して、記録済みのspanであることを assert する（semantic.rs:1960、instances.rs:81-87）。この記録は具体化ごとに `collect_body`（worklist.rs:404-406）を通るので、`add_edges` が `type_at` を読む時点で具体化の型が引ける。
  - 汎用型の使用の検出（:35-66）にも `TraitFunction` の分岐を足し、`Score::<Box<i32>>` の型引数を汎用型の使用として数える。
  - 境界の検査（要件5.1、5.2）は `prepare_call`（:288-306）で行う。具体型の型引数ごとに境界のトレイトの実装を `lookup` で調べ、なければ呼び出しの位置に「`X` does not implement `A`」を1件出し、`GenericCall` に境界違反の印を付ける。ここで出した診断は、worklist の第1段の `start`（:403）から回収（:415-417）までの間に出るので、具体化の中なら既存の「(in f::<T>, requested at …)」が付く。

### Worklist (`src/semantic/generic_types/functions/worklist.rs`)

- 境界違反の印が付いた `GenericCall` は、`add_edges` で `reserve` しない。呼び出し元は既存の検査（:467-472）で `blocked` になる。具体化しないので、本体の中で同じ原因の診断は重ならない。
- 具体化ごとに決まる辺（要件5.4）: `add_edges`（:84-133）で、具体化 `id` の本体にあるトレイト関数の呼び出しについて、型引数のspanの型を `source_uses.type_at`（active = `id`）で引き、`lookup` で得た `impl` 関数への `Edge { candidate: None, target }` を足す。宣言時の `static_calls` にはこの辺が入らないためである。具体型だけのトレイト呼び出しは `direct_targets` に入っているので、既存の辺の作り方で拾われる。
- 経路の表示（要件5.4）: 経路上の通常関数の名前を出す箇所（:210）で、`owner: Impl` の関数を `Score::<Point>::score` と表示する。

### Validated program, reachability, C names, codegen

- `ValidatedProgram::is_impl(id)`（validated.rs）を足す。`program.functions[id].owner` を見る。`validated.rs:612` の解析の入口条件は変えない。境界付きの関数は型仮引数を持つので既に入口を通り、具体型だけのトレイト呼び出しは通常の解析で型が付く。
- `KeepSet::compute`（reachability.rs:26）: 早期の `KeepSet::All` は `impls` が空のときだけ使う。起点の条件（:43-49）から `is_impl` の関数を除く。`impl` 関数は `CallTarget::Direct` で到達したときだけ残る（要件5.6）。
- C名（要件5.7）: `impl` 関数に、具体化と同じ方式（cnames.rs:669-683 の `cytlus_generic_fn_{n}`）で `cytlus_impl_fn_{n}` を割り当てる。具体化と同じく、次の3か所で通常の関数から除く: `allocate_function_names`（:1782）、モジュールごとの改名 `ordinary_decls`（:2080。モジュール内の名前の一意性を前提にしており、同じモジュールの2つの `score` が衝突するため）、`source_declarations`（:2230）。ソース上の名前を埋め込まないので、`A_B`/`C` と `A`/`B_C` の組やCのキーワードでも衝突しない。
- `Expression::TraitFunction` の分岐: 網羅的な `match` を持つ次の箇所に分岐を足す。いずれも既存の `QualifiedName` の分岐と同じ扱い（呼び出し先の名前で、値は持たない）でよい。ast.rs:710（`span`）、cnames.rs:2458、codegen.rs:1663 と 2138、parser/const_syntax.rs:218、const_eval/check.rs:261、const_eval/uses.rs:525（型引数を `Node::Type` として積む。:435-438 の `Call` と同じ）、evaluation.rs:376・698・1248、references.rs:411。呼び出し先の形を assert している evaluation.rs:786-792 にも `TraitFunction` を加える。加えなければ、すべてのトレイト関数の呼び出しで panic する。
- codegen: 呼び出しの出力（codegen.rs:1817-1830）は `call_function_at(span)` で呼び出し先を引く。呼び出し先の式が `TraitFunction` の場合を :1818 の判定に加え、`CallTarget::Direct` の関数のC名で出す。関数pointerや表は作らない（要件5.5）。

## Requirements Traceability

| 要件 | 実現する箇所 |
|---|---|
| 1.1, 1.5 | `parse_trait` |
| 1.2, 1.4, 1.8 | `TraitTable` の署名の解決 |
| 1.3 | `collect_globals_with_constants` の衝突表 |
| 1.6, 1.9 | `parse_program`、`at_declaration_start`、宣言開始の判定 |
| 1.7, 2.6 | `parse_type` の `Self` の置き換え |
| 2.1〜2.4, 2.9, 3.1〜3.3 | `TraitTable` の実装の解決 |
| 2.5 | `parse_impl` |
| 2.7 | `Worklist::new` の起点（`impl` 関数は型仮引数を持たない） |
| 2.8 | `collect_functions_with_constants`、`entry_point.rs` |
| 3.4 | `TraitTable::lookup` |
| 4.1, 4.2 | `resolve_globals` の境界の検査 |
| 4.3, 4.4, 4.6, 4.8 | `trait_paths.rs`、`type_trait_call` |
| 4.5 | `type_call` の境界の検査 |
| 4.7 | パターンのトレイトのパスの診断、括弧なしの既存の構文診断 |
| 5.1, 5.2 | uses.rs `prepare_call` の境界の検査、worklist の予約の抑止 |
| 5.3 | 具体化した本体での `type_trait_call` の `CallTarget::Direct` |
| 5.4 | `add_edges` の具体化ごとの辺、経路の表示 |
| 5.5 | codegen の呼び出しの出力 |
| 5.6 | `KeepSet::compute` |
| 5.7 | cnames の3か所 |
| 6.1 | 文脈で判断するキーワード、トレイトがなければ書き換えない、互換比較 |
| 6.2 | `parse_impl` の `for` 欠落、struct/enum の境界の既存診断 |
| 6.3 | 行列試験 |
| 6.4 | `docs/TRAITS.md`、`tests/traits/docs.py`、既存文書の更新 |

## File Structure Plan

| ファイル | 変更 | 責務 |
|---|---|---|
| `src/ast.rs` | 変更 | `TraitDef`、`TraitSignature`、`ImplDef`、`TraitRef`、`FunctionOwner`、`Expression::TraitFunction`、`Program.traits/impls`、`FunctionDef.owner/bounds` |
| `src/parser.rs` | 変更 | トップレベルの分岐、回復点、`pub` / 属性の扱い、`parse_type` の `Self` |
| `src/parser/traits.rs` | 新設 | `parse_trait`、`parse_impl` |
| `src/parser/generic_types.rs` | 変更 | 関数の型仮引数の境界 |
| `src/parser/tagged_unions.rs` | 変更 | 独立した宣言開始の判定 |
| `src/modules.rs` | 変更 | `traits` / `impls` の連結と `ImplId` の付け直し |
| `src/trait_paths.rs` | 新設 | トレイトのパスの `Constructor` を呼び出しへ書き換える |
| `src/lib.rs` | 変更 | 書き換えの段を、importの有無による2つのコンパイル経路の両方で、意味解析の前に呼ぶ |
| `src/semantic/traits.rs` | 新設 | `TraitTable` |
| `src/semantic.rs` | 変更 | 衝突表、`impl` 関数の除外、境界の解決と公開性の検査 |
| `src/entry_point.rs` | 変更 | 入口関数の検索から `impl` 関数を除く |
| `src/semantic/typing.rs` | 変更 | `type_trait_call`、汎用関数の呼び出しの境界の検査 |
| `src/semantic/generic_types/uses.rs` | 変更 | `TraitFunction` の型引数の使用の記録、汎用型の使用の検出、具体型の型引数の境界の検査 |
| `src/semantic/evaluation.rs` | 変更 | `TraitFunction` の分岐と呼び出し先の assert |
| `src/semantic/references.rs` | 変更 | `TraitFunction` の分岐 |
| `src/semantic/const_eval/check.rs`、`src/semantic/const_eval/uses.rs` | 変更 | `TraitFunction` の分岐 |
| `src/parser/const_syntax.rs` | 変更 | `TraitFunction` の分岐 |
| `src/semantic/tagged_unions.rs` | 変更 | パターン中のトレイトのパスの診断 |
| `src/semantic/generic_types/functions/worklist.rs` | 変更 | 予約前の境界の検査、具体化ごとの辺、経路の表示 |
| `src/validated.rs` | 変更 | `is_impl` |
| `src/reachability.rs` | 変更 | 起点からの除外、早期 `All` の条件 |
| `src/cnames.rs` | 変更 | `impl` 関数のC名、3か所での除外、`TraitFunction` の分岐 |
| `src/codegen.rs` | 変更 | `TraitFunction` を呼び出し先とする呼び出しの出力、`TraitFunction` の分岐 |
| `tests/traits.rs` | 新設 | 受理・拒否・実行の結合テスト |
| `tests/traits/compat.ps1` | 新設 | 開始版との互換比較（要件6.1） |
| `tests/traits/matrix.ps1` | 新設 | GCC/Clang × C規格 × hosted/freestanding × O0/O2（要件6.3） |
| `tests/traits/docs.py` | 新設 | 文書例の終了値と診断の検査（要件6.4） |
| `docs/TRAITS.md` | 新設 | 利用者向けの説明 |
| `docs/GENERIC_FUNCTIONS.md`、`docs/GENERIC_TYPES.md`、`docs/LANGUAGE_SPEC.md`、`tests/generic_types/examples.json` | 変更 | 境界が使えないという記述、`impl` 関数が起点でないこと、影響を受ける例の oracle |

## Error Handling

新しい診断はすべて既存の `Diagnostic` と `Span` で表し、書式は変えない。1つの誤りに1件だけ出し、後続の解析を続ける。

- `impl` の誤りから派生する二次診断は、トレイト表の登録規則（Trait table の「登録」）で防ぐ。
- 境界違反は具体化を予約しないことで、本体の中の二次診断を防ぐ。
- 境界の解決に失敗した型仮引数は、その関数の境界の検査を省く。

## Testing Strategy

- 構文（`tests/traits.rs`）: 要件1.1、1.5、1.6、1.9、2.5、6.2の受理と診断。`fn trait`、`let impl = 2;`、`struct Self {}` が今と同じに受理されること。`fn f() { let x = ; trait(1); }` の診断が開始版と同じであること。
- トレイト表: 要件1.2〜1.4、1.8、2.1〜2.4、2.9、3.1〜3.3の各診断を、件数と位置で固定する。トレイトのモジュールと型のモジュールの2モジュール構成で、配置規則の両方向を確かめる。
- 呼び出しと境界: 要件4.1〜4.8、5.1、5.2。宣言時の診断が具体化しない関数でも出ること、具体化の中の診断に経路が付くこと、境界違反が1件だけであることを確かめる。`&Self` と `&mut Self` の引数に `&a` と `&mut a` を渡せること。型引数のない・2つ以上のトレイト関数の呼び出し、`const` の初期化式の中の呼び出し、`impl` の中の `Self { .. }` の診断。書き換えの前後で診断のspanが同じであること。import のあるプログラムとないプログラムの両方でトレイトを使えること。
- 実行: 導入例（終了値42）、モジュールをまたぐ具体化（ライブラリの `total<T: Score>` をrootの `Point` で具体化）、move型への `impl`、`impl` 関数からのトレイト関数の呼び出し、rootモジュールの `impl` に `fn main` がある場合の入口関数。終了値で確かめる（要件5.3、3.4、4.8、2.8）。
- 再入: `total::<W>` → `Score::<W>::score` → `total::<i32>` が拒否され、経路に `Score::<W>::score` が出ること（要件5.4）。
- 生成C: 関数pointerの型や表が出ないこと、到達しない `impl` 関数が出ないこと（rootモジュールを含む）、`A_B`/`C` と `A`/`B_C`、Cキーワード名、同じモジュールの2つの `score` で名前が衝突しないこと（要件5.5〜5.7）。
- 互換（`tests/traits/compat.ps1`）: 既存の全 `.cyt` とRustテスト中のソースを開始版と新版でコンパイルし、受理・診断・生成Cの一致を比べる（要件6.1）。
- 行列（`tests/traits/matrix.ps1`）と文書（`tests/traits/docs.py`）: 要件6.3、6.4。
- 標準検証 `tests/run_compact.ps1` の全段を最終版で通す。
