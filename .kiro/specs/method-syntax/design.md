# Design Document: method-syntax

## Overview

型の `impl TYPE { … }` を追加し、`x.f(args)` で型の関数またはトレイトの関数を呼べるようにする。型検査が呼び出し先とレシーバの渡し方を決める。汎用関数は宣言時に選んだトレイトを具体化時まで保持する。生成Cでは既存の `impl` 関数と同じ直接呼び出しを使う。

## Architecture

```mermaid
flowchart LR
    Parser[構文解析] --> Program[モジュールを結合した AST]
    Program --> Traits[型の関数とトレイトの表]
    Program --> Typing[呼び出しの型検査]
    Traits --> Typing
    Typing --> Instances[具体化と再入検査]
    Instances --> Evaluation[参照と move の検査および評価計画]
    Typing --> Evaluation
    Evaluation --> Validated[検証済み本体と直接呼び出し辺]
    Validated --> Keep[到達可能性]
    Validated --> C[C生成]
    Keep --> C
```

## Boundary Commitments

- 構文解析は型の `impl` とメソッド呼び出しを識別する。意味解析は宣言の妥当性、可視性、選択された関数とレシーバの渡し方を記録する。
- 後続の解析は、確定したレシーバを第1引数として扱う。参照の競合、move、`defer` の保護と実行は既存の規則に従う。具体化は宣言時の選択から呼び出し辺を作り、C生成は検証済み本体と評価計画を使う。
- [trait-bounds の要件6.2](../trait-bounds/requirements.md) のうち、`for` のない `impl` を一律に拒否する規則を本仕様の要件1で置き換える。互換性の範囲は5.1と5.2に従う。

## Out of Boundary

- `Point::new()`、レシーバを持たない型の関数、`impl<T>`、型仮引数や型引数を持つ型および組み込み型への型の `impl`、`x.f::<T>()`。
- 参照を複数段たどる解決、`Deref` 相当の仕組み、トレイトオブジェクト、定数式でのメソッド呼び出し。

## Allowed Dependencies

- 構文解析は既存のPratt parser、モジュールの修飾名、関数宣言、`Self` の型置換を使う。型検査は `ResolvedGlobals`、`TraitTable`、`ScopeStack`、通常の実引数と参照の検査を使う。
- 具体化は `Worklist` と既存の境界検査を使う。C生成は `ValidatedProgram`、評価計画、`KeepSet`、`NameRegistry` を使う。依存crateの追加はない。

## Revalidation Triggers

- 後置演算子の優先順位、import名の判定、構文回復、定数式の構文上限を変更したときは、2.1、2.6、2.10、5.1、5.2を再検証する。
- 型IDと宣言元の対応、公開性、境界または具体化前の呼び出し辺を変更したときは、要件1、2.3〜2.5、4.1〜4.4を再検証する。
- 呼び出しオペランドの走査、place、評価計画、move、`defer`、C名または到達可能性を変更したときは、要件3、4.5〜4.7、5.3を再検証する。

## Components

### AST と構文解析

- `src/ast.rs:Expression` に `MethodCall { receiver: Box<Expression>, name: Identifier, arguments: Vec<Expression>, close: Span }` を追加する。式全体のspanはレシーバの先頭から閉じ `)` の末尾まで、旧メンバ式のspanはレシーバの先頭から `name.token.span.end` までとする。
- `src/parser.rs:parse_infix` の `.` 分岐で識別子に `(` が続く場合、`p.f` を組み立てた時点で `check_const_height` を呼ぶ。現在のトークンはフィールド名なので、上限超過はそのトークンのspanに出て、壊れた引数の解析より先になる。通過後に `parse_call_arguments` で閉じ `)` まで読み、`parse_expression_inner` の後置式の検査でもう一度 `check_const_height` を呼ぶ。後者ではレシーバを深さ+2、明示引数を深さ+1で数え、旧 `Call(MemberAccess)` と同じ高さと閉じ `)` の診断位置を保つ。タプル添字と `(p.f)(x)` は既存の分岐を使い、`support.f(x)` は `parse_prefix` / `parse_qualified_name` で `Call(QualifiedName)` になる。
- `ImplDef.trait_ref` を `Option<TraitRef>` にする。`src/parser/traits.rs:parse_impl` は `TRAIT for` を既存の経路で読み、型の `impl` は `parse_type_syntax` で読む。トップレベルの `is_impl_start`、`at_declaration_start` を使う回復、`src/parser/tagged_unions.rs:reject_variant_attributes` は同じ宣言開始述語を使う。型の分岐では、状態と診断を破棄できる先読みで `parse_type_syntax` と同じ型構文を最後まで読み、直後の `{` を要求する。配列・タプルで始まる型も拾い、見出しの型spanを意味解析へ渡す。`{` の続かない式の `impl(...)` は回復地点にしない。トップレベル・同期・enum の回復で、判定は (a) 名前の後に `for` が続く `impl TRAIT for` → (b) 型を最後まで読み `{` が続く型の `impl` → (c) 旧来の回復、の順に行う。旧述語の `.`・`<`・`{` の先読みで (c) を先に確定すると、`impl Point {}`、`impl support.Point {}`、`impl Box<i32> {}` が型の経路に届かないためである。`impl Box<i32> {}` は構文として受理し、意味解析で要件1.6の診断を出す。既存のパーサの単体テストのうち旧診断を固定しているものは、構文の受理と意味解析の拒否に期待値を分ける。
- `parse_impl_function` は型の `impl` で `pub` のspanを保存し、`parse_function(false)` の結果の `FunctionDef.public` に入れる。`export` は未設定のまま。型のメンバ回復では `parse_trait_members` から `skip_trait_member` に種別を渡し、メンバ境界の `pub fn` の `pub` で止める。禁止形式の `const`・属性・型仮引数・`extern` は関数ごとに1件診断し、次のメンバへ進む。`Self` の置換と値のパス検査、`FunctionOwner::Impl(ImplId)` とモジュール結合時のID補正は両形式で共有する。`src/trait_paths.rs:Rewriter::expression` はレシーバと明示引数も書き換える。

### 型の関数の登録と可視性

- `src/semantic/traits.rs:TraitTable` に `ResolvedType → メソッド名 → FunctionId` の型の関数表を持つ。`ResolvedGlobals::resolve_traits` / `resolve_impls` で `trait_ref` に従って分岐する。型の `impl` は専用の適格性検査で、同一モジュールの非汎用struct・enumだけを登録する。空ブロックも検査し、`Box<i32>`、型引数のない表記の汎用型、他モジュールの型、組み込み型などには `type impl requires a non-generic struct or enum declared in the same module` を型全体に1件出す。無効な見出しの型とその `Self` の複製は、型使用の収集（`generic_types/uses.rs`）と定数長の収集（`const_eval/uses.rs`・`const_eval/check.rs`）の両方から除外する。たとえば `impl [i32; MISSING] {}` は型全体の1件だけを出し、`MISSING` の `undefined name` を重ねない。除外の対象は `suppress_self_copy_errors` と同じく、見出しが不適格と判定された `impl` である。
- 解決済み署名の第1引数の型と `ParameterPassing` を検査する。第1引数がないか、対象型の値・共有参照・可変参照のいずれでもなければ関数名に1件診断する。`impl` をまたぐ同名判定は型IDごとにソース順で行い、後の関数名に1件診断する。先に宣言された関数が署名エラーの場合も名前を押さえ、トレイトへの誤ったフォールバックを防ぐ。
- `src/semantic.rs:resolve_globals` の `contains_non_pub_type_of` と、汎用型を扱う `src/semantic/generic_types/globals.rs:check_globals` の `check_public_type` で、`pub fn` の第1引数を含む全署名を検査する。両経路とも現行の関数公開性検査はルートモジュールを除くため、1.3の検査は型の `impl` の `pub fn` に限ってルートにも適用する。`collect_functions_with_constants` と `src/entry_point.rs:plan_entry_point` の `FunctionOwner::Impl` の扱いを流用し、裸名の検索と入口の候補から外す。本体の検査には渡すので、未到達の関数でも診断が出る。

### 呼び出しの型検査

`src/semantic/typing.rs:type_expression_inner` から `type_method_call` を呼ぶ。`slice_place_type` でレシーバを一度型付けし、検索型 `R` と束縛の由来を得る。参照仮引数の型は参照先の型で保持されている。型が未確定なら探索診断を省き、明示引数を検査する。型が確定した通常式は次の順で解決する。

1. 型の `impl` の表に同名関数があれば選択する。別モジュールの非公開関数には `resolve_qualified_callee` と同じ診断を `NAME` に出す。選択で探索を終了し、署名・可視性・レシーバ・引数の誤りは選択した関数について報告する。
2. 型の関数がなければ、先頭が `SelfOrType::Self_` / `RefSelf` の同名署名を持つトレイトを候補にする。自モジュールと `ResolvedGlobals.imports` の直接import先の公開トレイトを対象とし、型仮引数なら `ResolvedGlobals::bounds_of`、それ以外は `TraitTable::lookup` で絞る。実装の宣言元は問わない。境界が診断済みなら探索診断を省く。1件ならその候補を選択する。
3. 2件以上ならモジュール修飾したトレイト名を一定の順序で列挙し、`NAME` に曖昧性を1件診断する。ルートのトレイトは `<root>.NAME` と表記する。
4. 0件で `R` が同名フィールドを持つstructなら、下表の通常式の旧診断を使う。汎用本体の `Box<T>` でもこの分岐を先に判定する。
5. 残る0件のうち、`depends_on_type_parameter(R)` が真で `R` 自体は `OpaqueParameter` でない場合、要件4.3の診断を `NAME` に1件出す。
6. 残る0件には `` `R` has no method `NAME` `` を `NAME` に1件出す。`s.len()` はこの分岐を通り、`s.len` はメンバアクセスを通る。

| 文脈 | 入口と診断契約 |
|---|---|
| 通常式 | 要件2.6の分岐では、型付け済みのレシーバを使うフィールド検査と `type_call` の非名前callee診断を共有する。`p.f` が `i32` なら `` `i32` is not callable `` を `p.f` 全体に出し、その後に署名なしで明示引数を左から検査する。旧 `` `P` has no field `f` `` は `(p.f)(x)` など従来のメンバアクセス経路で欠落したフィールド名に出る。`p.f(x)` で同名フィールドがなければ手順5または6へ進む。 |
| 定数式 | `const_eval/check.rs:check_syntax` の `MethodCall` 分岐は `constant expressions require a direct const function call` を `p.f` 全体に出す。旧 `Call(MemberAccess)` と同様、ノード予算は呼び出しに1件使い、レシーバには降りず、明示引数の定数構文検査をソース順に続ける。定数初期化子・配列長・`const fn` 本体はこの入口を使う。 |

選択した署名に対して `check_call_arguments` が第0オペランドと明示引数を順に検査する。`ResolvedSignature::substitute` はトレイト署名の `Self` を `R` に置き換える。個数違いは `NAME` に出し、明示引数だけを数える。型違いは該当オペランドを指す。探索失敗時は署名なしで明示引数を検査し、個数違いでも明示引数の独立した誤りを検査する。具体の呼び出しが検査を通れば `record_direct_call` で `CallTarget::Direct` を記録し、`direct_targets` と `ValueCandidate::Call` にも渡す。

### レシーバ・move・参照・defer

| 第1引数 | 通常のレシーバ | 参照仮引数のレシーバ |
|---|---|---|
| `Self` | 通常の値渡し。copy型をコピーし、所有するmove型を消費する。呼び出しの戻り値や連鎖もここを通る。 | copy型は参照先をコピーする。move型の取り出しは既存の診断を使い、`T` の参照からの値渡しは宣言時に同じ診断で拒否する。 |
| `&Self` | `&receiver` と同じplace検査。 | 共有で再借用する。 |
| `&mut Self` | `&mut receiver` と同じplace・可変性検査。 | 可変参照から再借用する。共有参照は拒否する。 |

- `MethodCall` のオペランド列はレシーバが0、明示引数が1以降。暗黙レシーバの参照事実、評価計画、退避先は本体内の `CallOperandKey { call: Span, index: usize }` で引く。レシーバのspanは診断とASTの位置照合に使う。明示引数はオペランド番号から既存の明示引数の処理へ渡す。
- `type_argument` に型付け済みレシーバを受け取る入口を設ける。値渡しはその型を引数検査に渡す。参照渡しは宣言したアクセス種別で `reference_place` のplace検査部分を呼び、`check_place_update` と既存の添字アンカー・`ReferencePlacePath` を使う。失敗はレシーバのspanに既存の参照引数診断を出す。成功時は `ReferenceTable` にキー付きの `ReferenceArgument { ty, access, path, anchors, kind: Address }` を登録する。構文木には `Expression::ReferenceArgument` を合成しない。参照仮引数の再借用は既存の `ReferenceParameterUse` による参照先の描画と `Address` の計画で表す。
- `check_call_arguments` は第0オペランドの参照事実を既存の引数内競合検査の先頭に加える。`c.add2(&mut c)` では後続の明示参照と同じrootのpathが重なり、少なくとも一方が可変なので、既存の競合診断を第2オペランドの位置に出す。`ReferenceTable::check_full_expressions` / `check_full_expression` はキーのcallを可変参照の所有元として集計する。
- `moves/flow.rs:check_call` は `check_expression_inputs` と同じオペランド列と参照事実を参照する。値レシーバを `UseMode::Value`、暗黙参照のplaceを `PlaceRead` で走査し、`expression_uses` / `consumed_roots` はplaceの添字式を値として走査する。引数ごとに消費されるrootを集め、参照pathを他のオペランドの消費と照合する。`c.take(c)` で `take` が `&Self` または `&mut Self` を取り、第2オペランドがmove型の `c` を消費する場合は、第0オペランドに既存の借用とmoveの競合診断を出す。添字式内で消費するrootも照合に入る。可変レシーバは `check_expression` から明示参照と同じ `check_guard_write(path, receiver.span())` を通し、観測中のplaceと重なるmatchガードを拒否する。
- `semantic.rs:with_defer_scope` でレシーバと添字・引数の名前を記録する。`moves/flow.rs:register_defer` はそれらが参照するmove値を保護し、`unwind` が登録済み処理を検査する。`src/codegen.rs:render_defer` でレシーバの評価やアドレス取得を引数とともに後始末の本体へ出す。登録時点では束縛を保護し、値や添字の評価は実行時点に行う。

### 汎用関数の具体化と再入検査

- 宣言時の `type_method_call` は未使用の汎用関数も検査し、各 `MethodCall` のspanで `CallFunctionTable` に `MethodResolution { selection: MethodSelection, arguments_valid: bool }` を記録する。選択は `Direct(FunctionId)`、`BoundTrait { trait_id: TraitId, declaration: FunctionId, index: usize, signature: FunctionSignature }`、`Failed` のいずれか。宣言IDとindexは `R` の `OpaqueParameter` から取る。`signature_at` は境界付き呼び出しの署名を宣言時のmove検査に返す。
- `AnalyzedBodies::method_call_resolutions` は宣言本体と `typed_literals` の各本体から同じ記録を集め、`check_instances_with_constants` に渡す。`dependency_expressions` はリテラル本体まで降りる。レシーバと明示引数の内側にある通常の明示型引数は既存の収集で扱う。
- `check_instances_with_constants` のpendingループで現在の `id` に対する `worklist.instance(id)` から `Option<InstanceKey>` を複製し、`add_edges` に渡す。メソッドの辺は同じ宣言時の記録から求める。`Direct` の場合は記録された関数、`BoundTrait` の場合は `key.declaration` を照合し、`key.arguments[index]` と記録の `TraitId` で実装表を引き、`NAME` の関数へ `Edge { candidate: None, … }` を張る。`Failed` と引数検査で失敗した呼び出しには辺を張らない。
- インスタンスの `check_body` は現在のインスタンスキーと同じ宣言時の記録を型検査コンテキストに渡す。`type_method_call` は辺の作成と同じ実装検索を使い、具体化した署名で第0オペランドから再検査して `CallTarget::Direct` を記録する。リテラル本体にもこのキーと記録を引き継ぐ。宣言時の失敗は維持する。具体の型に同名の型の関数がある場合も、宣言時のトレイト選択を使う。
- `Edge` は位置と呼び出し種別を持つ。メソッドの種別には `NAME` を入れ、`Worklist::reentries` が保存する前駆辺と拒否辺にも種別を引き継ぐ。`reentry_diagnostics` はメソッド辺を `.NAME(...)` と表示し、位置情報があれば併記する。型の関数そのものの表示は `describe_function` で `TYPE.NAME` とする。再入の可否は既存の `InstanceKey` 比較で決める。

### 走査・定数式・評価計画

借用レシーバには呼び出し位置の `ReferencePlace { operand: Some(CallOperandKey), access, anchors }` を付ける。通常の明示参照は式の位置の計画を使う。`OrderedValues` のメソッド用captureと伝播用の `PropagationOperand` にもオペランドキーを持たせる。アドレスの退避先は `TempKey` のownerをcall、ordinalをオペランド番号とし、レシーバのplaceアンカーは同じownerで専用のroleと添字の出現順を使う。

| 箇所 | `MethodCall` の扱い |
|---|---|
| `src/semantic/evaluation.rs:walk_node` / `walk_body` | レシーバ、明示引数の順に訪ねる。`dependency_expressions` と `collect_block` / `collect_block_calls` は共通走査を使い、子の型使用と呼び出しを拾う。 |
| `src/semantic/generic_types/functions.rs:has_explicit_body_calls` | 変更不要。メソッドに明示型引数はなく、子の通常呼び出しは既存の走査で検出できる。`checked_operations.rs:checked_call` も既存の修飾呼び出しだけを対象にする。 |
| `src/semantic/typing.rs:CallResultTable::record_access` | メソッドの戻り値へのfield・添字アクセスに通常のcall-result backingを割り当てる。値レシーバの連鎖も1回ずつ評価する。 |
| `src/semantic/const_eval/uses.rs:Collector::expression`、`const_eval/check.rs:check_root` | 型使用の収集ではレシーバと明示引数へ降りる。`check_syntax` の診断で `check_root` が型付けとloweringの前に打ち切るため、定数IRは変更不要。 |
| `src/semantic/references.rs:collect_uses` / `separated_by_evaluation` | `_ =>` で走査が止まらないよう両方に分岐を追加する。レシーバと引数の子に降り、子の中では既存の分岐・評価段階を調べる。呼び出しのオペランド間は既存の完全式の競合規則に従う。 |
| `src/semantic/typing.rs:assignment_place` / `references.rs:place_path` | `_ =>` のplace分類を維持する。呼び出し結果は非placeで、`make().get()` のような参照渡しは拒否する。`xs[i].get()` のplace検査には `xs[i]` を渡す。 |
| `src/semantic/moves/flow.rs:aggregate_type` | `_ =>` のスカラー扱いに落とさず、`signature_at` の戻り型を使う。値レシーバにしたメソッドの戻り値も通常の所有値として検査する。 |
| `src/semantic/evaluation.rs:intrinsic_sensitive` / `EvaluationPlanner::expression` / `values` | メソッド呼び出しは停止し得る。`ValueCandidate::Call` とASTの同じオペランド順で、末尾以外を値・アドレス・既存のスライス記述子として順に退避する。借用レシーバは `access(receiver, false)` から `ReferencePlace` を作る。place主経路の `ReadAccess` は作らず、添字の子式は通常の値として計画する。 |
| `src/semantic/evaluation.rs:validate_blocks` | `validate_completeness_with` より前に `ReferencePlace` へ明示の `&` ノードを要求している。このままでは `c.get()` の借用レシーバで panic するので、次の行と同じオペランド照会（暗黙参照は `CallOperandKey`、明示参照は引数のspan）で照合する。順序付き退避の検証も `Expression::Call` 固定をやめ、`MethodCall` を同じ照会で扱う。`xs[i].f(&mut other, side_effect())` のような明示参照の退避を含む呼び出しで確かめる。 |
| `src/semantic/evaluation.rs:validate_completeness_with` | 順序付きcaptureと参照計画を呼び出しの直接オペランドで検証する。キー0は `MethodCall.receiver` と参照事実を照合し、明示参照ノードを要求しない。キー1以降は明示引数に対応し、参照なら既存の構文・型・アクセス検査も使う。place主経路のアンカーの順序と一意性、型、退避キーを検証し、主経路の `ReadAccess` を拒否する。 |
| `src/semantic/evaluation/propagation.rs:Planner::action` / `ordered` / `operand` | `action` にメソッド分岐を設け、葉を想定した `_ => panic!` を避ける。第0オペランドから `Ordered` を作り、`operand` はキーで参照事実と既存captureを引き、借用をポインタ型で退避する。`IndexAccess` の分類では代入・明示参照と同様に、暗黙参照のキーから得たレシーバにも `on_place_path` を適用する。配列の基底はアクセス種別に応じて `PlacePointer` または `ReadOnlyPlacePointer`、スライスの基底は既存の記述子を使う。添字式の内側は通常の値として分類する。 |
| `src/cnames.rs:collect_expression_declarations` | レシーバと明示引数の内側の宣言を集める。評価計画の一時変数の型と生存区間は既存の割当を使う。 |
| `src/codegen.rs:render_expression_without_ordered_values` / `expression_at`、`src/codegen/sequencing.rs:render_ordered_values` / `render_reference_argument` | `render_ordered_values` は借用レシーバのcaptureで、キーからplaceと計画を引いて `render_reference_argument` のアドレス描画を呼び、callの第0オペランドをポインタ一時変数で置換する。退避のない呼び出しの描画も同じアドレス入口を使う。`xs[i].f()` と `xs[i].f(arg)` のどちらでも添字と境界検査を1回行い、退避時は後続引数より先に完了する。 |
| `src/codegen/propagation.rs:evaluate_propagation_ordered` / `evaluate_propagation_index` | 暗黙参照のオペランドはキーからplaceアドレスを得る。伝播を展開する必要のあるplaceは添字・フィールドをlvalueとして組み立て、そのアドレスを取る。それ以外は通常の `render_reference_argument` を使う。展開済みのアンカーと境界検査の結果を再利用し、同じplace計画を二度描画しない。退避ありなら後続引数へ進む前にアドレスを保存し、退避なしなら完成したアドレスを呼び出しに渡す。停止・早期返却時は残りのオペランドを評価しない。 |

呼び出しの置換はオペランドキーで扱い、レシーバ内部の添字やフィールドの置換と区別する。`ValidatedProgram::body` から得る本体ごとの `SemanticModel` が、キーで参照事実と計画をC生成に公開する。

### 検証済み本体・到達可能性・C名

- `src/validated.rs:ValidatedProgram::is_impl` と `src/reachability.rs:KeepSet::compute` は既に `FunctionOwner::Impl` を見て、`pub` やルートモジュール所属でも起点から除外する。`BodyAnalysis.calls` の `CallTarget::Direct` で到達した関数にC定義を1つ出す。評価計画と呼び出し先は本体単位で保持し、同じspanを持つ異なる具体化を区別する。
- `src/cnames.rs` の `cytlus_impl_fn_{n}` と `allocate_function_names`、`allocate_ordinary_names`、`source_declarations` の除外をそのまま使う。C生成は `call_function_at` / `function_c_name` を使って直接呼び出す。関数ポインタ、表、実行時の型判定の追加はない。

## Requirements Traceability

| 要件 | 実現する箇所 |
|---|---|
| 1.1, 1.5 | `parse_impl`、`Self` の型置換と値のパス検査、型の関数表 |
| 1.2, 1.3, 1.4 | 第1引数の署名検査、`resolve_globals`、`parse_impl_function` |
| 1.6, 1.7 | `resolve_impls` の対象型とソース順の重複検査 |
| 1.8, 1.9 | `FunctionOwner::Impl`、本体検査、トレイトの `impl` 分岐 |
| 2.1, 2.2 | `parse_infix` / `parse_prefix`、`type_method_call` の検索型 |
| 2.3, 2.4, 2.5 | 型の関数表の優先、可視トレイトの署名・実装・境界、候補の診断 |
| 2.6, 2.7, 2.8 | 0候補での旧フィールド診断とメソッド未発見、型の関数の `not public` |
| 2.9, 2.10 | `check_call_arguments` と明示引数の個数、`const_eval/check.rs:check_syntax` |
| 3.1, 3.2, 3.7 | 第1引数の値渡し、`moves/flow.rs`、宣言時の `&T` / `&mut T` 検査 |
| 3.3, 3.4, 3.5, 3.6 | `reference_place` / `check_place_update`、参照placeと再借用 |
| 3.8 | `check_call_arguments`、`ReferenceTable::check_block`、`moves/flow.rs:check_call` |
| 3.9, 3.10 | `OrderedValues` と `ReferencePlace`、`register_defer` / `render_defer` |
| 4.1, 4.2, 4.3 | 宣言時の選択記録、具体化時の境界実装、旧フィールド診断に続く型仮引数の検査 |
| 4.4 | `Worklist::add_edges` / `reentries` / `reentry_diagnostics` |
| 4.5, 4.6, 4.7 | `KeepSet::compute`、`CallTarget::Direct`、`cytlus_impl_fn_{n}` |
| 5.1, 5.2 | 開始版との互換比較、フィールドの旧診断経路 |
| 5.3, 5.4 | 実行行列、掲載例と診断の検査 |

## File Structure Plan

| ファイル | 変更 | 責務 |
|---|---|---|
| `src/ast.rs`、`src/parser.rs`、`src/parser/traits.rs`、`src/parser/tagged_unions.rs` | 変更 | ASTとspan、後置構文、宣言開始述語とメンバ回復、enum回復からの述語の共有 |
| `src/trait_paths.rs` | 変更 | レシーバと引数にあるトレイトのパスの書き換え |
| `src/semantic/traits.rs`、`src/semantic.rs`、`src/semantic/generic_types/globals.rs` | 変更 | 型の関数表、宣言検査、署名の公開性、遅延メソッド情報の集約 |
| `src/semantic/typing.rs`、`src/semantic/closure_typing.rs` | 変更 | 選択、旧診断、第0オペランド、呼び出し先と評価候補、リテラル本体への具体化コンテキストの引き継ぎ |
| `src/semantic/references.rs`、`src/semantic/moves/flow.rs` | 変更 | placeの競合、moveと `defer` の保護 |
| `src/semantic/generic_types/uses.rs`、`src/semantic/generic_types/functions/worklist.rs` | 変更 | 型の `impl` 見出しの型使用、具体化キーと選択記録、再入経路 |
| `src/parser/const_syntax.rs`、`src/semantic/const_eval/check.rs`、`src/semantic/const_eval/uses.rs` | 変更 | 構文上限、定数文脈の拒否、子式の走査 |
| `src/types.rs`、`src/semantic/evaluation.rs`、`src/semantic/evaluation/propagation.rs` | 変更 | オペランドキーと計画のデータ形、本体走査と参照計画の検証、伝播時のアドレス計画 |
| `src/codegen.rs`、`src/codegen/sequencing.rs`、`src/codegen/propagation.rs`、`src/cnames.rs` | 変更 | 直接呼び出しの出力と各オペランドの評価、内側の宣言名 |
| `src/validated.rs` | 変更 | 本体別の参照計画と退避要求の公開、描画消費の照合 |
| `src/modules.rs`、`src/checked_operations.rs`、`src/semantic/bodies.rs`、`src/semantic/generic_types/functions.rs`、`src/reachability.rs`、`src/entry_point.rs` | 流用・検証 | モジュール結合、既存の演算・本体・明示型引数走査、直接呼び出し辺と起点 |
| `tests/method_syntax.rs` | 新設 | 構文・診断・型検査・再入・生成Cの結合テスト |
| `tests/method_syntax/compat.py`、`tests/method_syntax/compat/` | 新設 | `e67b4f8` と現行版の比較入口と凍結入力。`specialization` の現行版は旧診断で検査を始め、Task 3.2で新診断へ切り替える。 |
| `tests/method_syntax/matrix.ps1`、`tests/method_syntax/matrix/` | 新設 | 生成Cの32構成の実行と固定期待値 |
| `tests/traits/docs.py` | 変更 | `docs/TRAITS.md` に足したメソッドの掲載例も、既存の全例検査で両profileに通す（期待値の更新のみ） |
| `tests/traits/compat.py`、`tests/match_patterns/compat.py`、`tests/match_patterns/compat/inventory.json` | 流用 | 比較入口の手本、比較ヘルパー、開始版コーパス |
| `tests/traits/matrix.ps1`、`tests/test_support/CargoArtifact.psm1`、`tests/test_support/cargo_artifact.py` | 流用 | 行列と警告フラグの手本、対象版のコンパイラ取得 |
| `tests/generic_types/docs.py`、`tests/run_compact.ps1` | 流用 | 汎用型の文書例と標準検証セットの入口 |
| `docs/TRAITS.md`、`docs/GENERIC_TYPES.md`、`docs/LANGUAGE_SPEC.md`、`tests/traits/docs.py`、`tests/generic_types/examples.json` | 変更 | 利用案内、掲載例の実行と診断、旧 `for` なし例の更新 |

Task 1で開始版の互換比較を作る。続いて、ASTと構文解析、型の関数の登録と可視性、呼び出しの型検査と旧診断、レシーバの値渡し・参照渡し・所有権、評価計画と検証、汎用本体の選択記録・具体化・再入の順に進める。C生成は具体化済みの呼び出し先を使う。C生成と実行行列の検証を終えてから文書を更新し、最後に同じ実装版で全体を検証する。各サブタスクで対応するテストとTask 1の互換比較を通す。

## Error Handling

診断には既存の `Diagnostic` と `Span` を使う。型の `impl` の対象型、重複した関数名、呼び出しの `NAME`、レシーバ、明示引数をそれぞれ該当する規則の位置で指す。無効な宣言や未確定の型から生じる二次診断を抑えつつ、独立した引数と後続の宣言は検査する。2.6と5.2の診断は旧フィールド呼び出しの位置・文言・件数・順序を維持する。意味解析のエラーがある呼び出しを評価計画やC生成に渡さない。

## Testing Strategy

- 構文の優先順位。`(p.f)(x)`、`support.f()`、`p.0`、`p.x` は既存の形のまま、`a.b.c(1)` と `xs[i].f()` は投影がレシーバ、`-x.f()` と `&x.f()` は前置演算子の内側が呼び出し、`x.f()?` と `x.f().g()` は閉じ `)` の後に後置の解析が続くことを、ASTで固定する。
- 構文と宣言。空ブロック、struct・enum、`Self`、公開署名、禁止形式、無効な型と重複の位置、未到達本体と裸名を検査する。`impl [i32; MISSING] {}` が診断1件だけになること、`impl Point {}`・`impl support.Point {}`・`impl Box<i32> {}` が型の経路に届くことを検査する。壊れたメンバの次の `pub fn` が公開のまま回復することと、配列・タプル型で始まる見出しと式 `impl(...)` の回復の違いを検査する。式の高さは、壊れた引数より先にメンバ名で超過する例と、閉じ `)` で初めて超過する例を使う。
- 解決。型の関数の優先と非公開診断、トレイトと実装それぞれのimport条件、同名フィールドがあっても曖昧性が先になること、`Box<T>` に対する2.6と4.3を確認する。同名フィールドがないstruct、enum、整数、スライス、`str` のメソッド未発見、`(p.f)(x)` の旧フィールド未発見、引数の個数・型・独立エラーを検査する。定数初期化子、配列長、`const fn` での拒否も確認する。
- レシーバと実行順。導入例の終了値42、値渡しの一時値・連鎖、参照からのcopyとmoveの拒否、共有・可変の再借用、読み取り専用place、`c.add2(&mut c)`、`c.take(c)`、レシーバの添字内のmove、matchガードを確認する。共有・可変の添字付きレシーバを、退避あり・なし、通常経路と `?` の経路で実行する。副作用の記録で添字が1回だけ後続引数より先に評価されること、範囲外や添字からの早期返却で後続引数が実行されないことを確認する。`defer` は登録後に値を変えて遅延評価を確認し、move値の保護も検査する。
- 具体化と生成C。未具体化の本体とリテラル本体、`&T` と `&mut T` からの値渡しの拒否、具体型の同名関数より宣言時のトレイト選択が優先される例を確認する。同一型引数の再入と異なる型引数の再入を検査し、拒否経路に `.NAME(...)` が出ることを確認する。複数モジュールの同名メソッドと同名トップレベル関数で直接呼び出しを確認し、ルートモジュールも含め未到達の公開メソッドを除いたC定義の件数を検査する。
- 互換。Task 1で `tests/method_syntax/compat.py` を作り、開始版 `e67b4f849d4aa6b2fad525025d009662e771d807` と実装前のツリーで比較を通す。以降は各サブタスクの版を開始版と比較する。5.1の既存構文と2.6の同名フィールド呼び出しを固定入力に含め、空引数、誤りを含む引数、空白・コメント、定数文脈、式の高さの境界を両profileで検査する。終了コード、診断、生成Cをバイト比較し、入力・コンパイラのハッシュと観測値を保存する。`specialization` は両profileの実行一覧に保持し、両版で旧診断を期待する。Task 3.2で現行版の期待値を `Box<i32>` 全体を指す新診断1件に切り替え、以降は両版の拒否結果をそれぞれの期待値と照合する。
- 行列。`tests/method_syntax/matrix.ps1` で既存のE2E警告フラグを使い、GCCとClang、C99/C11/C17/C23、`-O0` / `-O2`、hosted/freestandingの32構成で警告ゼロと実行結果を確かめる。期待値は入力の意味から定める。最後に `tests/run_compact.ps1` を通す。
- 文書。`docs/TRAITS.md` に型の `impl`、レシーバ、選択順、対象外の構文を記載し、既存の `tests/traits/docs.py`（全例を両profileで検査する）で掲載例の終了値と拒否診断を検証する。新しい文書検査スクリプトは作らない。フィールドのない `Box<T>` へのメソッド呼び出しの診断（要件4.3）は、要件2.7と同じく `has no method` を含む文にする。旧trait-bounds 6.2の例は非汎用型の受理例と `Box<i32>` の拒否例へ更新し、`tests/traits/docs.py` の期待値を揃える。`docs/GENERIC_TYPES.md` の `specialization` は `tests/generic_types/examples.json` と揃え、既存の文書検査に通す。`docs/LANGUAGE_SPEC.md` を含む `docs/` の「メソッドは後続」という説明も更新する。
