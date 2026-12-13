# generic-type-argument-inferenceの設計

## 概要

型引数を省いたgeneric関数の呼び出しで、実引数の型から型引数を決める。推論は、汎用関数の解析が既に持つ「下見の型検査 → 呼び出しの準備」の繰り返しの中で行う。推論した型引数は、型引数を書いた呼び出しと同じ `prepare_call` で準備するので、具体化、有効性と境界の検査、本番の型検査、評価順、生成するCは、型引数を書いた場合と同じ関数を通る。

調査の詳細と不採用にした案は [research.md](research.md) にある。

### 目標

- 要件1〜4の推論と診断を、型引数を書いた呼び出しの経路を共有して実現する。
- 型引数を書いた呼び出しだけのプログラムでは、受理・拒否・診断・生成するCを変えない（要件4.1）。
- 要件5の文書と、文書の検査に使う実行例・拒否例を改める。

### 目標外

- 期待型からの推論、型引数の部分指定と `_`、generic struct・enumの構築子とトレイト関数の省略、関数値としてのgeneric関数（要件の「対象外」）。
- 型引数として有効な型の範囲と、generic関数の宣言規則の変更。

## 責務の境界

### この仕様が持つもの

- 型引数を省いた呼び出しの実引数の分類（推論に使う、推論に使わない、推論から除く）と、仮引数の型との照合。
- 推論の結果を `GenericCallTarget` に載せて、呼び出しの準備に渡すこと。generic本体で推論した `T` を含む型引数を、具体化ごとに具体的な型へ直すこと。
- 推論できない場合（要件3.1）と矛盾する場合（要件3.2）の診断、要件3.3・3.4・3.7の診断を重ねない条件。
- 汎用関数の解析に入る条件を、型引数を省いた呼び出しにも広げること。
- 要件5の文書と、その検査の期待値。

### この仕様が持たないもの

- 型引数の有効性と境界の規則、再入の検査、置換署名の作り方、具体化の名前とCの出力。どれも既存の `prepare_call`、段階Bの worklist、コード生成のまま使う。型引数の位置の規則（`c_int`、タプル型、関数型）は構文の束縛で検査されているので、同じ規則を推論した型に当てる関数を足すが、規則そのものは変えない。
- 実引数を仮引数の型で検査するときの診断（範囲外、形の不一致、参照の渡し方、`Unit`、関数値）。既存の `check_call_arguments` と `type_argument` の診断をそのまま使う。
- `wrapping_*` などの組み込み演算の型の決め方。

### 使ってよい依存

- `src/semantic/typing.rs` の `type_expression`、`TypeResult`、`check_call_arguments`、`type_argument`、`check_independent_calls`。
- `src/semantic/generic_types/` の `GenericCallTarget`、`prepare_call`、`collect_body_calls`、`Builder::resolve_symbolic`、`Instances` の名前付き型の由来（`struct_origins`、`enum_origins`）。
- 新しい外部crateは使わない。

### 見直しが要る変更

- `TypeResult` の `Pending*` の意味、または `wrapping_add` のリテラルの扱いが変わる場合（要件2の範囲の定義が依存する）。
- `prepare_call` の入力、`GenericCall.explicit_span` の使い道、段階Bの `collect_body_calls` の順序が変わる場合。
- 隣接仕様 `unit-type-arguments` が `Unit` を型引数に許す場合（要件3.4の申し送り。`workflow-delegation.md` 参照）。
- 型引数として有効な型、またはgeneric関数で宣言できる仮引数の型が広がる場合（照合する型の形が増える）。

## 既存の構成と変更点

汎用関数の解析は2段階で、どちらも呼び出しを型検査より先に準備する。

- 段階A（`check_declaration_bodies`）: `prepare_calls` が、下見の型検査で `GenericCallTarget` を集め、`collect_calls` で `GenericCall` を準備することを、準備済みの呼び出しが増えなくなるまで繰り返す。その後、`T` を抽象のまま全本体を本番の型検査にかける。
- 段階B（worklist）: 具体化ごとに `collect_body_calls` を具体的な型引数で走らせ、`InstanceKey` で具体化をたどる。最後に各具体化の本体を型検査する。

この仕様の変更は次の4点に限る。

1. `call_signature` で、型引数を省いた呼び出しに準備済みの `GenericCall` があれば、型引数を書いた場合と同じ扱いにする。なければ推論の経路（`call_inference`）に入る。
2. 推論が成り立てば、推論した型引数を `GenericCallTarget.inferred` に載せて記録する。
3. `collect_body_calls` は、型引数を書いた呼び出しに加えて、`inferred` を持つ対象も集める。型引数は構文の解決ではなく、記録した型から作る。
4. 汎用関数の解析に入る条件を `has_generic_calls` に広げる。

```mermaid
flowchart TD
    P[下見の型検査] -->|型引数あり| E[GenericCallTarget<br/>inferred: None]
    P -->|型引数なし・準備なし| I[call_inference<br/>実引数を期待型なしで検査して照合]
    I -->|すべて決まった| R[GenericCallTarget<br/>inferred: Some]
    I -->|決まらない・矛盾| D[本番でだけ診断。記録しない]
    E --> C[collect_body_calls]
    R --> C
    C --> PC[prepare_call<br/>有効性・境界・置換署名]
    PC -->|増えた| P
    PC -->|増えない| F[本番の型検査<br/>準備済みの呼び出しは書いた場合と同じ経路]
    F --> B[段階B worklist<br/>inferred を具体化の型引数で直す]
    B --> G[コード生成]
```

## 推論の規則

### 入口（`type_call` と `call_signature`）

`call_signature` は、呼び出しの分類を返す列挙型 `CallSignature` を返す。

```rust
enum CallSignature {
    Ordinary(FunctionSignature),   // 非generic関数
    Prepared(FunctionSignature),   // 型引数を書いた、または推論済みで準備済み
    Infer,                         // 型引数を省き、準備がまだない
    Rejected,                      // 診断済み
}
```

- 型引数を書いた呼び出しは今までどおり `Prepared` か `Rejected` を返す。
- 型引数を省いた呼び出しは、`cx.globals.generic_call_at(call)` に準備済みの呼び出しがあれば、その `GenericCall.inferred`（後述。`prepare_call` が `GenericCallTarget.inferred` から写す）を持つ `GenericCallTarget` をもう一度記録して `Prepared` を返す。段階Aでも段階Bでも、本番の型検査はこの枝を通る。下見の結果は回ごとに捨てられ、本番の型検査は空の `generic_targets` から始まるので、推論結果は準備済みの `GenericCall` から書き戻す。
- 準備済みの呼び出しがなければ、段階A（下見と本番の型検査）では `Infer` を返し、`type_call` が `call_inference::infer_call` を呼ぶ。
- 段階Bの型検査では推論しない。段階Bかどうかは `source_types.concrete_check` で判定する（段階Bの非generic関数の本体では `instance_typing` が `None` なので、それでは判定できない）。準備済みの呼び出しがない呼び出しは段階Aで推論が成立しなかったもので、その診断は段階Aで出ている。段階Bでは診断を足さずに `Poisoned` を返す（中の呼び出しは `check_independent_calls` で検査する）。具体化ごとに推論し直すと、`fn g<T>(x: T) { first(x, true); }` が宣言時には矛盾するのに `g::<bool>` では成立するように、段階Aと違う結果になるためである。
- `type_call` の境界の再検査（`check_prepared_call_bounds`）と、算術の境界による引数の回復（`recover_arguments`）は、型引数を書いた呼び出しと推論済みの呼び出しの両方に適用する。
  - `check_prepared_call_bounds` が境界の違反で `deferred_after_error` を持つ対象を記録し直すとき（`typing.rs` の `generic_targets.insert`）、準備済みの `GenericCall.inferred` を推論結果の欄に写す。`check_prepared_call_bounds` は `call_signature` より前に走るので、準備済みの呼び出しから写すしかない。写さないと、段階Bで推論済みの呼び出しが集められず、型引数を書いた場合に具体化の時点で出る境界の違反（`outer<T>(x: T, y: [T; 1])` から `leaf` を呼ぶ形）が消える。
  - `check_forwarded_bounds` は型引数の構文から転送された `T` を読む。推論済みの呼び出しでは、準備済みの `GenericCall.type_arguments` から同じ判定をする版を使う。
  - 診断の位置は、型引数を書いた場合は構文の範囲、推論した場合は呼び出される関数の名前の範囲（`function.span()`）とする。
- `typing.rs` の「generic本体で型引数のない呼び出しを `direct_targets` に入れる」条件（`!source_types.parameters.is_empty() && type_arguments.is_none()`）は、呼び出される関数が型仮引数を持たない場合に限る。
- 型引数を書いた呼び出しだけが立てていた `check_call_arguments` の `explicit_generic_call`（配列リテラルの期待型を準備済みの置換署名から与える）は、推論済みの呼び出しでも立てる。名前を `generic_call` に改める。

### 実引数の分類（要件の用語「推論に使う実引数」）

`infer_call` は、抽象の署名（呼び出される関数の型仮引数を `OpaqueParameter { declaration: callee, .. }` で表したもの）の各仮引数について、対応する実引数を分類する。実引数の個数が仮引数と違えば、推論せずに、すべての実引数を `check_independent_calls` にかけて `Poisoned` を返す。個数の不一致は、型引数を書いた場合と同じく `resolve_callee`・`resolve_qualified_callee` の `check_call_arity` が既に診断しているので、`infer_call` は診断を足さない（要件3.6）。中の呼び出しは型引数を書いた場合と同じく検査され、`f(1, bad::<bool>(true))` の境界の違反も報告される。

分類の順は、既存の `type_argument` の判定の順に合わせる。型引数を書いた場合に先に出る診断を、推論でも先に決めるためである。2と5は推論に使わないので、ほかの実引数の照合が終わってから型検査する。そのとき仮引数の型は、決まった型仮引数を置き換え、決まらない型仮引数を呼び出される関数の `OpaqueParameter` のまま残した型にする。置き換えに、まだない名前付き型の具体化が要る場合は、その型仮引数も置き換えない（以下「置き換えた仮引数の型」）。

1. **具体**: 仮引数の型が呼び出される関数の型仮引数を含まない。推論に使わない（要件1.4）。
2. **`str` のバイト列の参照**: `&e`・`&mut e` のうち、`type_bytes_object` で `e` の基が `str` と分かるもの（`&s.bytes`、`&"hi".bytes`）。`type_argument` は渡し方の判定より前に `type_str_bytes_argument` へ回すので、推論でも置き換えた仮引数の型を渡して同じ関数を呼ぶ。診断はその関数のまま（`&mut` は ``the bytes of a `str` cannot be modified``、場所でないものは ``bind the `str` to a variable before borrowing its bytes``、共有の参照は ``expected `T`, found `&[u8]` `` の形）。推論から除き、形の不一致として扱う。`type_str_bytes_argument` は正しい `&s.bytes` でも診断を出すので、その診断では未確定にしない。基を検査する `type_bytes_object` で診断が増えたか未準備の呼び出しがあったときだけ、診断を重ねない条件で「未確定」として扱う。基の型検査は、`type_argument` と同じく `type_bytes_object` の結果（`typed_bytes_member`）を使い回して二度行わない。基が `str` でなく、渡し方の不一致になる場合は、`type_argument` と同じく `type_bytes_object` が出した診断を巻き戻してから分類3以降へ進む（`id(&undef.bytes)` は ``reference argument cannot be passed to a value parameter`` の1件だけ）。
3. **関数値**: 無名関数（`Expression::FunctionLiteral`）、または `cx.scopes.resolved_binding_type` で関数型の束縛に解決される識別子。`type_call` が呼び出し可能な束縛を判別するのと同じく、型検査の前に構文と束縛で決める。`type_expression` は呼び出し可能な束縛を診断して `Poisoned` を返し、未確定の実引数と区別できないためである。推論から除き、型引数を書いた場合と同じ関数の診断にする（要件3.4）。参照の仮引数に渡した場合も、型引数を書いた場合は関数値の診断だけが出るので、ここで扱う。
4. **渡し方の不一致**: 値の仮引数に `&e`・`&mut e`、または参照の仮引数に `&`・`&mut` の違う実引数。形の不一致として除き、`type_argument` と同じ診断にする（要件3.3）。
5. **参照なしの参照の仮引数**: 参照の仮引数（`&T`、`&mut T`）に参照でない実引数。推論に使わない。`type_argument` の同じ枝と同じく、置き換えた仮引数の型を期待型として型検査し（置き換える前の仮引数の型に、決まらない、または置き換えられない型仮引数の番号が含まれるなら。置き換えた後の型に `OpaqueParameter` が残るかでは判定しない。自分自身を呼ぶ `rec` の中では、決まった型引数も呼び出し元の `OpaqueParameter { declaration: rec }` になるためである。そのときは、期待型なしで型検査し `supply` も `None` にする。接尾辞なしの数値リテラル式は `i32`・`f64` に確定し、`see(5)` は `see::<i32>(5)` と同じ参照の診断になる）、`finalize_operand(result, supply, cx)` が `Some` を返したときだけ `reference parameter requires an explicit reference argument with matching access` を出す。`Poisoned` や範囲外のリテラルで `None` なら参照の診断は出さない。`Unit` の値はこの規則で参照の診断だけになる。
   - 置き換えた仮引数の型が決まらない型仮引数を含み、実引数が分類6の形（配列リテラル）なら、期待型なしの配列リテラルの診断を避けるため型検査せず、`check_independent_calls` で中の呼び出しだけを検査し、診断が増えず未準備の呼び出しもなければ参照の診断を出す（`f([1, 2])`、`x: &T`）。型引数を書いた場合に `f::<[i32; 2]>([1, 2])` と同じ診断である。中の検査で診断が増えた場合は、型引数を書いた場合に配列リテラルが `Poisoned` になって参照の診断が出ないのと同じく、参照の診断を出さない（`f([id::<i32>(true)])`）。
   - 型検査で `Poisoned`・診断の増加・未準備の呼び出しのどれかがあれば、診断を重ねない条件では「未確定」として扱う。結果が `Known(Unit)` なら、参照の診断はそのまま出し、診断を重ねない条件では `Unit` の値として扱う（`f(u(), [1, 2])`、`f<T>(a: &T, b: [T; 2])` は `f::<i32>` と同じく参照の診断1件だけ）。どれでもなければ形の不一致として扱う。
   - `see([1, 300])`（`x: &[T; 2]`、ほかの実引数から `T = u8`）は、型引数を書いた場合と同じく範囲外の診断になる。
6. **推論に使わない**: 配列リテラル、または値を返す位置（`if`・`match` の腕、`let ... in` の本体）を再帰的にたどって配列リテラルに行き着く式。推論に使わない（要件1.5）。推論が成立しない場合にこの実引数を `check_independent_calls` で検査したとき、診断の増加か未準備の呼び出しがあれば、診断を重ねない条件では「未確定」として扱う（`row([id::<i32>(true)])` に要件3.1を重ねない）。
7. **参照**: 渡し方の合う `&e`・`&mut e`。場所の型だけを得る `type_reference_place` で場所 `e` の型を得て、照合する。参照の記録（`cx.references.arguments`）を残す `type_reference_argument` は使わない。推論が成立しなかったときに、持ち主のない参照の記録が残るためである。スライスの束縛（`&xs`）は特別に扱わず、`type_reference_place` の既存の診断（`a slice parameter cannot be used as a value` など）に任せる。`e` を値として取り出せるかの検査（move）は型検査の後の別の段なので、ここでは行わない。
8. **値**: 上のどれでもない。`type_expression(e, Expectation::AnyValue)` の結果で分ける。
   - `Known(Unit)` は推論から除く（要件3.4）。`Known` の関数型も関数値として除く。
   - `PendingInt`・`PendingFloat` は接尾辞なしの数値リテラル式として扱う（要件2）。
   - それ以外の `Known(ty)` は照合する。

7と8で型検査した実引数は、次のどれかに当たれば「未確定」として照合から除く（要件3.7）。

- 結果が `Poisoned`、または型が `Unknown` を含む。
- 型検査の間に診断が増えた。`type_argument` と同じく、`cx.diagnostics` と `cx.matches.coverage_diagnostics` の件数を前後で比べる。網羅性の違反は型を保ったまま診断だけを出す（`first(match (true) { true => 1 }, 2u8)`）ので、結果の型だけでは分からない。
- 型検査の間に、使えないgeneric関数の呼び出し（型引数を書いたもの、省いたもの）に出会った。`type_call` がgeneric関数の呼び出しを次のどれかで終えた回数を `TypingContext` に数え、前後で比べる（以下「未準備の呼び出し」はこの回数で判定するものを指す）。
  - `call_signature` が準備済みの呼び出しを見つけられなかった。
  - 準備済みの呼び出しが診断済みで使えない（`bound_failed`、`declaration_rejected`、`argument_states` に `Invalid` がある、または置換署名が `Unknown` を含む）。`can_instantiate()` は使わない。generic本体で `T` に依存する型引数は `Deferred` になり `can_instantiate()` が偽になるが、これは誤りではなく、外側の推論（`first(id(x), x)`）を止めてはならないためである。`id::<c_int>(1)` のように、型引数の位置の違反は準備のときに診断されて置換署名が `Unknown` になり、本番の型検査では診断が増えないので、診断の件数では分からない。
  - 境界の再検査（`check_prepared_call_bounds`）が偽を返した。
  
  `if id(true) { true } else { false }` や `if id::<c_int>(1) { true } else { false }` のように、内側の呼び出しが使えなくても外側の型が `Known` になる式があるためである。

下見でも、内側の呼び出しの境界の判定は本番と同じにする。現在の `prepare_calls` は下見の後で `function_size_limits` を計算して `argument_sizes` を設定し、`check_prepared_call_bounds` は `argument_sizes` がなければ組み込みの境界（`Add` など）の判定を省く。そのままでは `first(bad::<bool>(true), 1)`（`bad<T: Add>`）の内側が下見では `Known(bool)` になり、外側が `T = bool` で記録されて、本番で `first::<i32>` なら出ない `expected `bool`, found `i32`` が重なる。下見の各回でも、本番と同じく組み込みの境界を持つ関数（`has_builtin_bounds`）があるときだけ、捨てる前提の入力から `function_size_limits` を計算して `argument_sizes` を設定する（その診断は捨てる）。これで内側の境界の違反は下見でも `Poisoned` になり、未確定として外側の推論から除かれる。

### 照合

`unify(parameter: &ResolvedType, argument: &ResolvedType, position)` は、仮引数の型の構造をたどって型仮引数の出現位置を実引数の型の対応する位置と結び付ける。

- 仮引数が呼び出される関数の型仮引数 `k` なら、`k` に実引数の型を結び付ける。`k` に既に別の型が結び付いていれば、最初の結び付きと今の位置を矛盾として記録する（要件1.3、3.2）。
- 仮引数が `[P; N]` で実引数が配列なら、要素の型を照合する。長さはここでは比べない。長さの違いは成立後の本番で、型引数を書いた場合と同じ型の不一致になる（要件1.6）。
- 仮引数が型引数付きの名前付き型（`Box<P>`、`std.Option<P>`）なら、実引数が同じ宣言の具体化のときだけ、名前付き型の由来（`ConcreteOrigin` の宣言と型引数）を位置ごとに照合する（要件1.2）。
- 仮引数の型の、型仮引数を含まない部分（`Pair<T, i32>` の `i32`）は、実引数の対応する部分と等しいことを確かめる。
- それ以外の形の食い違いは、その実引数を形の不一致として除く（要件3.3）。照合は実引数ごとに仮の結び付きで行い、実引数全体が食い違いなく照合できたときだけ結び付きに加える。`Pair<T, i32>` に `Pair<u8, bool>` を渡した場合は、`T = u8` も捨てて実引数全体を形の不一致にする。

接尾辞なしの数値リテラル式は、仮引数の型がちょうど型仮引数 `k` のときだけ `k` のリテラルの出現として記録する。それ以外の位置（`std.Option<T>` など）に置かれたリテラル式は形の不一致として除く。

すべての実引数を照合した後、各型仮引数 `k` の型引数を次の順で決める。

1. `Known` の型が結び付いていれば、その型（最初に結び付いた型）。リテラルの出現は成立後の本番で、この型を期待型として検査される（要件2.1、2.5、2.6）。
2. 結び付きがなく、リテラルの出現が整数だけなら `i32`、浮動小数点だけなら `f64`（要件2.2、2.3）。両方あれば、`i32` と `f64` の矛盾として記録する（要件2.4）。
3. どちらもなければ、決まらない型仮引数とする。

generic関数の本体の中では、実引数の型が呼び出し元の `OpaqueParameter` を含みうる。照合はそれを他の型と同じく扱うので、`first(x, 1)`（`x: T`）は `first::<T>` と同じ型引数になる（要件1.8、2.6）。

### 成立と記録

すべての型仮引数が決まり、矛盾がなく、未確定の実引数がなければ、推論は成立する。

- 成立したら、決めた型引数を `InferredTypeArguments`（後述。Builderに依存しない形）に直して、`cx.call_functions.generic_targets` に `GenericCallTarget { function, deferred_after_error: None, inferred: Some(..) }` を記録する。
- 成立の判定に使う「未確定」は分類7・8の実引数だけである。分類2・5の型検査で生じた未確定は、診断を重ねない条件にだけ使い、成立を止めない。成立した呼び出しの分類5の実引数は、本番で型引数を書いた場合と同じ `check_call_arguments` に任される（`f(256, 1u8, 300)`、`f<T>(a: &T, b: T, c: T)` は `f::<u8>` と同じく範囲外2件）。
- 下見の型検査でも、分類2・5の実引数は本番と同じ処理で型検査する。成立したかどうかによらず、ほかに型検査していない実引数（具体、推論に使わない、関数値、渡し方の不一致）を `check_independent_calls` にかけて、中の呼び出しを見つけられるようにし、`TypeResult::Poisoned` を返す。外側が成立しない呼び出しでも、内側の型引数を書いた呼び出しは準備され、境界の違反などの診断が本番で出る（`f(1, bad::<i32>(1))`）。外側が成立した呼び出しは次の回で、準備済みの署名で型が決まる。
- 本番の型検査で準備済みの呼び出しがなく、型仮引数がすべて決まって矛盾もない場合は、未確定の実引数があるときだけ起きる（そうでなければ下見で記録され、準備されている）。その場合も下の「診断」と同じ処理を行うが、要件3.1・3.2の診断は足さない（要件3.7）。形の不一致、`Unit` の値と関数値の診断と、具体の実引数の検査はほかの実引数について行い、`Poisoned` を返す。

型引数を書いた呼び出しの入れ子と同じく、内側の推論済みの呼び出しが準備されるまで、外側の実引数は未確定になり、外側は記録されない。準備済みの呼び出しは範囲ごとに1件で、収集のたびに増えるか止まるかなので、`prepare_calls` の繰り返しは呼び出しの数で止まる。

`check_independent_calls_in` は、型引数を書いた呼び出しに加えて、型引数を省いた呼び出しのうち呼び出される名前が型仮引数を持つ関数に解決されるものも型検査する。修飾なしの名前は、局所の束縛に隠されていないこと（`cx.scopes.binding_kind(..).is_none()`）を確かめてから関数として解決する。

### 診断（本番の型検査で推論が成立しない場合）

推論が成立しない呼び出しは、下見では何も記録しない。本番の型検査で、同じ規則でもう一度推論して、次の診断を出して `Poisoned` を返す。実引数の型検査は推論のための1回だけで、同じ実引数を二度検査しない。

- 要件3.2: 矛盾を記録した型仮引数ごとに1件、`conflicting types for type parameter `T` of `first`: `u8` from argument 1, `i32` from argument 2` の形で、後の位置の実引数に出す。同じ実引数の中の矛盾も同じ形で出す。
- 要件3.1: 決まらない型仮引数のうち、次の「診断を重ねない条件」に当たらないものを全部挙げて、1件だけ、`cannot infer type arguments `T`, `U` of `pair`; write them explicitly as `pair::<...>`` の形で、呼び出される関数の名前の範囲（現行の「requires explicit type arguments」と同じ位置）に出す。1つなら `type argument` と単数にする。
- 要件3.3: 形の不一致として除いた実引数には、型引数を書いた場合と同じ診断を、`type_argument` と同じ優先順位で出す。
  - 渡し方の不一致: `reference argument cannot be passed to a value parameter`、`reference argument access does not match the parameter`。
  - 参照なしの参照の仮引数、`str` のバイト列の参照、関数値: 分類2・3・5に書いたとおり、型引数を書いた場合と同じ関数と判定で出す。
  - 型の形の不一致: 既存の `expected `X`, found `Y`` を使う。`X` は決まった型仮引数を置き換え、決まらない型仮引数を名前のまま残した仮引数の型で、置き換えは診断文の表示のときだけ行い、名前付き型の具体化は作らない。
- 要件3.4: `Unit` の値と関数値には、既存の ``expected a value, found `Unit` ``、`function literals are only allowed in immutable let bindings or matching call arguments`、`callable bindings are only allowed as callees or matching call arguments` を、型引数を書いた場合と同じ関数から出す。これらは型引数の値によらない文である。
- 具体の実引数は、型引数を書いた場合と同じ検査にする。`check_call_arguments` の実引数1つ分の処理（`type_argument` の呼び出し、その後の `expected `X`, found `Y`` の型の比較、参照の記録）を関数 `check_call_argument` に切り出し、`check_call_arguments` と `infer_call` の両方から呼ぶ。`f(undefined, true)`（`f<T>(a: T, b: u8)`）は、型引数を書いた場合と同じく未定義と `expected `u8`, found `bool`` の2件になる。推論に使わない実引数は、`check_independent_calls` で中の呼び出しだけを検査する。置き換えた仮引数の型を作るには名前付き型の具体化が要りうるが、本番の型検査の時点では新しく作れないためである。

型引数を書いた場合と同じ診断になることは、型仮引数がすべて決まる拒否例について、型引数を省いた版と書いた版の診断を比べる検査で確かめる（「テスト」）。

#### 診断を重ねない条件

決まらない型仮引数 `k` について、次のどちらかに当たれば要件3.1の一覧から除く。

- `k` の出現位置が1つでも、`Unit` の値、関数値、未確定の実引数（分類2・5・6で未確定として扱うものを含む）の中にある（要件3.4、3.7。その実引数が原因で決まらない）。
- `k` の出現位置がすべて形の不一致として除いた実引数の中にある（要件3.3）。

除いた実引数は照合に加わらないので、要件3.2の矛盾を生まない（要件3.4、3.7）。

形の不一致と配列リテラルにだけ `k` が現れる場合（`f(x, [1, 2])`、`f<T>(a: &T, b: [T; 2])`）は、要件3.3の文どおり要件3.1の診断を出す。

### 推論した型引数の準備（`collect_body_calls`）

段階Bは新しい `Builder` を作り、generic宣言を収集の対象から外すので、名前付き型の `NamedTypeId` は段階Aと段階Bで一致しない。推論結果は `ResolvedType` のまま渡さず、名前付き型を由来（宣言と型引数）で表す形にして記録する。この形は既存の `SymbolicType` そのもので、`Apply { declaration, arguments }` が名前付き型を、`Parameter(index)` が呼び出し元の型仮引数を表す。

```rust
/// 呼び出し元の宣言の型仮引数を Parameter(index) で表した推論結果
pub(in crate::semantic) struct InferredTypeArguments(Vec<SymbolicType>);

pub(in crate::semantic) struct GenericCallTarget {
    pub(in crate::semantic) function: FunctionId,
    pub(in crate::semantic) deferred_after_error: Option<Vec<bool>>,
    /// None は型引数を書いた呼び出し
    pub(in crate::semantic) inferred: Option<InferredTypeArguments>,
}

pub(in crate::semantic) struct GenericCall {
    // 既存の欄はそのまま
    /// prepare_call が GenericCallTarget.inferred から写す。本番の型検査が対象を記録し直すときに使う
    pub(in crate::semantic) inferred: Option<InferredTypeArguments>,
}
```

- 型検査の側で `ResolvedType` から `SymbolicType` へ直す関数（`symbolic_from_resolved`）を `generic_types` に置く。名前付き型は凍結済みの型の表から由来を引いて `Apply` に、呼び出し元の `OpaqueParameter { index }` を `Parameter(index)` に、それ以外を `Primitive` や構造の対応する形にする。由来は、型検査から見える `ResolvedGlobals` の `struct_origins`・`enum_origins` から引く。`SymbolicType` の `Array`・`Apply`・`Tuple`・`Slice` が持つ範囲には、呼び出される関数の名前の範囲を入れる。`resolve_symbolic` はこの範囲を集約型の使用（move要素の配列、大きさの上限）の診断の位置に使うので、型引数を省いた呼び出しの診断は呼び出し箇所に出る（要件3.5）。
- `CollectedCall` の `syntax` を、型引数の出どころを表す列挙型に置き換える。

```rust
enum TypeArgumentSource<'a> {
    Written(&'a crate::ast::CallTypeArguments),
    Inferred { arguments: &'a InferredTypeArguments, callee: Span },
}
```

- `collect_block_calls` は、`type_arguments: None` の呼び出しでも、対象に `inferred: Some(..)` があれば集める。型引数は、呼び出し元が非genericかgenericかによらず、`Builder::resolve_symbolic`（`uses.rs` から使えるよう `pub(super)` にする）に `scope.arguments()` を渡して、その時点の `Builder` で解決する。段階Aでは呼び出し元の型仮引数が抽象のまま残り、段階Bでは具体化の型引数になる。必要な名前付き型の具体化は、型引数を書いた場合と同じく `resolve_symbolic` が作る。
- 型引数を書いた場合、型引数の位置の規則（`c_int` などのCの整数型、タプル型、関数型を型引数に置けない）は、構文を `TypePosition::TypeArgument` で束縛するとき（`TypeDeclarations::bind` の `tuple_position_allowed`、`position.allows_c_int`、`closures::position_allowed`）に検査され、`prepare_call` には届かない。推論した型引数には構文がないので、同じ規則を `SymbolicType` にかける関数（`check_inferred_type_argument`）を `bind` の隣に置き、`bind` と同じ位置の受け渡しで再帰する（配列の要素へ再帰しても、タプルの判定は `bind` と同じく `TypeArgument` の位置のまま行い、`[(i32, i32); 1]` を拒否する）。同じ診断を作る関数（`c_int_position_diagnostic` など）で、呼び出される関数の名前の範囲に出す。違反した型引数は `Unknown` にして `prepare_call` に渡し、型引数を書いた場合と同じく具体化しない（要件3.5）。
- `prepare_call` は `explicit_span` に、`Written` なら構文の範囲、`Inferred` なら呼び出される関数の名前の範囲を入れる。有効性の状態（`argument_state`、move要素の配列）、境界、置換署名は、型引数を書いた場合と同じに動く。

### 汎用関数の解析に入る条件

`has_explicit_calls` を `has_generic_calls` に置き換える。型引数を書いた呼び出しがあるか、型引数を省いた呼び出しのうち、呼び出される関数がモジュールの名前解決で型仮引数を持つ関数に当たるものがあれば真にする。

- 修飾なしの `f` は、呼び出し元のモジュールで宣言された、型仮引数を持つ関数 `f` に当たるかで決める。局所の束縛に隠された名前も真に数える。ただし呼び出し元のモジュールに型仮引数を持つ関数があれば、`requires_function_instances_except` はその関数のために既に真なので、判定の結果は変わらない。
- 修飾した `m.f` は、呼び出し元のモジュールのimportで `m` が指すモジュールに、型仮引数を持つ公開関数 `f` があるかで決める。
- 名前だけで全モジュールを探すと、`std` を使う非genericのプログラムに同名の非generic関数の呼び出し（`fn min(x: i32)` と `min(1)`）があるだけで真になる。すると `validated.rs` の `switched_by_bundled_std` が反転し、`suppress_aggregate_size_diagnostics_on_other_errors` の有無が変わって診断が増える。モジュールの名前解決で決めるのはこれを避けるためである（要件4.1）。
- `std.min(a, b)` のように同梱 `std` のgeneric関数を型引数なしで呼ぶ場合は、`std.min::<i32>(a, b)` と書いた場合と同じく真になり、`switched_by_bundled_std` も同じ値になる（要件1.7）。
- 同梱 `std` の本体の呼び出しも、`has_explicit_calls` と同じく数える。この仕様では同梱 `std` の本体を書き換えない。

置き換える箇所は `validated.rs`、`generic_types/functions.rs` の `prepare_calls` の条件、`closures.rs`、`closure_typing.rs` の4か所である。

hostedと `--freestanding` は、同じ意味解析を通り、出力の段だけが違うので、推論の規則は共通になる（要件4.3）。

## ファイル配置

### 新しく作るファイル

- `src/semantic/typing/call_inference.rs`: 実引数の分類、`unify`、型引数の決定、成立しない場合の診断。`typing.rs` の子モジュールにする。
- `src/semantic/typing/call_inference/tests.rs`: 照合と診断の単体テスト。
- `tests/generic_functions/inference_accepted.cyt`、`tests/generic_functions/inference_rejected.cyt`: 推論の受理例と拒否例。既存の `cases.csv` と `check_rejections.py` の形式に合わせる。
- `tests/generic_functions/inference_explicit_equivalence.py`: 型引数を省いたプログラムと、同じ型引数を書いたプログラムを比べる。受理例はCの出力が、hostedと `--freestanding` の両方で一致すること（要件1.7、4.3）。型仮引数がすべて決まる拒否例は診断（文と位置）が一致すること（要件2.5、2.6、3.3〜3.5）。位置は、型引数を書いた版では型引数の構文、省いた版では関数の名前になるものだけ、対応づけて比べる。

### 変更するファイル

- `src/semantic/typing.rs`: `mod call_inference;`、分類2が `type_str_bytes_argument` と `typed_bytes_member` を `type_argument` と同じく使えるようにする整理、 `check_call_arguments` の実引数1つ分の処理（`check_call_argument`）の切り出し、段階Bで推論しない判定、`call_signature` の戻り値を `CallSignature` に、`type_call` で `Infer` を `infer_call` に渡す、`check_prepared_call_bounds` が推論結果を引き継ぐ、`check_forwarded_bounds` の推論済みの版、`direct_targets` の条件、`explicit_generic_call` の改名、`check_independent_calls_in` の対象、未準備の呼び出しの回数（`TypingContext`）。
- `src/semantic/generic_types.rs`: `InferredTypeArguments`、`symbolic_from_resolved`、`check_inferred_type_argument`（`TypeDeclarations::bind` の隣）、`has_generic_calls` の再公開（現在の `has_explicit_calls` の再公開を置き換える）。
- `src/semantic/generic_types/functions.rs`: `GenericCallTarget.inferred` と `GenericCall.inferred`、`has_explicit_calls` を `has_generic_calls` に、`prepare_calls` の下見で `argument_sizes` を設定する。
- `src/semantic/generic_types/instances.rs` の `resolve_symbolic` を `pub(super)` にする。
- `src/semantic/generic_types/uses.rs`: `TypeArgumentSource`、`collect_block_calls` が推論した対象を集めて `resolve_symbolic` で解決する、`prepare_call` の `explicit_span`。
- `src/semantic.rs`、`src/validated.rs`、`src/semantic/closures.rs`、`src/semantic/closure_typing.rs`: `has_generic_calls` への置き換え。
- `src/semantic/generic_types/functions/tests.rs`: 「`fn g<T>(x: T){ f(x); }` が明示を求める」テストを、推論が成立して受理されるテストに改める。
- `src/stdlib_tests.rs`: `std.min(1, 2)` が明示を求めるテストを、`i32` で受理されるテストに改める。
- `tests/std_core_functions/compat/inventory.json` など、`generic function requires explicit type arguments` を期待値に持つ検査の期待値。
- `docs/GENERIC_FUNCTIONS.md`、`docs/LANGUAGE_SPEC.md`、`docs/STD.md`: 要件5。
- `tests/generic_functions/examples.json`: 拒否例 `omitted` を、推論できない場合の拒否例に改め、受理例と拒否例を足す。
- `tests/traits/docs.py` と `tests/std_core_functions/docs/expected-diagnostics.json`: `docs/STD.md` の拒否例 `std-core-omitted-type-args` を、推論できない呼び出し（戻り値にだけ型仮引数が現れる関数など）の拒否例に改める。

## 要件との対応

| 要件 | 実現する箇所 |
| --- | --- |
| 1.1 | `infer_call` の分類と `unify`、型引数の決定 |
| 1.2 | `unify` の配列と名前付き型、参照の実引数の場所の型 |
| 1.3 | `unify` の結び付きと矛盾の記録 |
| 1.4 | 分類「具体」。成立後の本番の `check_call_arguments` |
| 1.5 | 分類「推論に使わない」。成立後の本番で置換署名を期待型にする（`generic_call`） |
| 1.6 | `unify` が長さを比べず、本番の検査が型の不一致を出す |
| 1.7 | 準備（`prepare_call`）、本番の型検査、段階B、コード生成を型引数を書いた場合と共有する。等価性の検査 `inference_explicit_equivalence.py` |
| 1.8 | 抽象の型のまま推論して `InferredTypeArguments` で記録し、段階Bで `resolve_symbolic` で直す。境界の違反後も推論結果を引き継ぐ。検査の時点は `prepare_call` と worklist のまま |
| 2.1 | 型引数の決定の1。リテラルは本番で決まった型を期待型として検査される |
| 2.2、2.3 | 型引数の決定の2 |
| 2.4 | 型引数の決定の2の矛盾と、要件3.2の診断 |
| 2.5 | 本番の `check_call_arguments` と `TypeResult::finalize` の既存の診断。実行時の検査も既存のまま |
| 2.6 | generic本体で `T` を抽象のまま照合し、本番で `T` を期待型としてリテラルを検査する |
| 3.1 | 成立しない場合の診断と、診断を重ねない条件 |
| 3.2 | `unify` の矛盾の記録と診断 |
| 3.3 | 形の不一致として除く規則と、既存の診断文、診断を重ねない条件 |
| 3.4 | 分類「関数値」と `Unit` の値、既存の診断文、診断を重ねない条件 |
| 3.5 | 型引数の位置の規則は `check_inferred_type_argument`、有効性の状態と境界は `prepare_call` と `check_prepared_call_bounds` の既存の規則。位置は `TypeArgumentSource::Inferred` の範囲 |
| 3.6 | `infer_call` の最初の個数の確認 |
| 3.7 | 未確定の実引数（`Poisoned`、`Unknown`、診断の増加、未準備または具体化できない呼び出し）を除く規則と、診断を重ねない条件 |
| 4.1 | 型引数を書いた呼び出しの経路を変えない。`has_generic_calls` は型引数を書いた呼び出しに対して従来と同じ値になる。既存の検査と、既存の受理例のCの出力の比較 |
| 4.2 | `call_signature` の型引数の個数の確認を変えない |
| 4.3 | 推論は意味解析だけで行う。等価性の検査をhostedと `--freestanding` で行う |
| 5.1、5.2、5.3 | 文書の改訂と、`examples.json`・`tests/traits/docs.py`・`expected-diagnostics.json` の期待値 |

## テスト

要件の受け入れ基準から次を確かめる。

- 単体テスト（`call_inference/tests.rs`）
  - 照合: `&T`、`&mut T`、`[T; N]`、`Box<T>`、`std.Option<T>`、`Pair<T, T>` の中の矛盾、複数の実引数の矛盾（要件1.2、1.3、3.2）。
  - リテラル: `std.min(x_u8, 0)`、`std.unwrap_or(opt_u8, 0)` が `u8`、`first(1, 2)` が `i32`、`first(1.5, 2.5)` が `f64`、`first(1, 1.5)` が矛盾、`first(-(1 + 2), 1u8)` が `i32` と `u8` の矛盾（要件2.1〜2.4、用語の範囲）。
  - 診断を重ねない条件: `std.swap(x, y)` は形の不一致の診断2件だけ、`f(u())` は `Unit` の診断だけ、`see(u())`（`x: &T`）は参照の診断だけ、`f(undefined)` は未定義の診断だけ、`first(match (true) { true => 1 }, 2u8)` は網羅性の診断だけ、`f(x, [1, 2])`（`a: &T`）は形の不一致と要件3.1の2件（要件3.3、3.4、3.7）。
  - 分類の順: `f([1, 2])`（`x: &T`）が参照の診断になる、`f(cb, 256, 1u8)`（`f<T>(a: T, b: T, c: T)`、`cb` は呼び出し可能な束縛）が `T = u8` に決まって `cb` の診断と `256` の範囲外の診断になる、`let ... in` を挟んだ配列リテラルの分岐が推論に使わない実引数になる、`Pair<T, i32>` に `Pair<u8, bool>` を渡すと実引数全体が形の不一致になる（要件1.5、2.5、3.3、3.4）。
  - 個数の不一致: `support.first(1)` の診断が1件だけになる。`f(1, bad::<bool>(true))`（`f<T>(x: T)`、`bad<T: Add>`）は個数と境界の2件になる（要件3.6）。
  - スライスと `str` のバイト列の参照、具体の実引数: `see(&xs)`（`xs: &[u8]`）、`see(&mut xs)`（`xs: &mut [u8]`）、`see(&mut s.bytes)`・`id(&s.bytes)`（`s: str`）、`see(&"hi".bytes)`、`f(undefined, true)`（`f<T>(a: T, b: u8)`）が、型引数を書いた場合と同じ診断になる（要件1.4、3.3、3.7）。
  - 参照なしの参照の仮引数: `see(u())` は参照の診断だけ、`see(undefined)` は未定義の診断だけ、`see(match (true) { true => 1 })` は網羅性と参照の2件、`f(cb, [1, 2])`・`f(undefined, [1, 2])`（`f<T>(a: &T, b: [T; 2])`）に要件3.1が重ならない（要件3.3、3.4、3.7）。
  - 準備のときに診断済みの内側: `row([id::<c_int>(1)])` に要件3.1が、`first(if id::<c_int>(1) { true } else { false }, 2u8)` に要件3.2が重ならない（要件3.7）。
  - 下見の境界の判定: `first(bad::<bool>(true), 1)`（`bad<T: Add>`）は、`first::<i32>` と同じく境界の違反1件だけになる。`f(u(), [1, 2])`（`f<T>(a: &T, b: [T; 2])`）は参照の診断1件、`row([id::<i32>(true)])` は内側の型の不一致1件だけになる（要件3.4、3.7）。
  - 段階Bで推論し直さない: `fn g<T>(x: T) { first(x, true); }` を `g::<bool>` と `g::<i32>` で具体化しても、診断は宣言時の矛盾1件だけになる（要件1.8、3.2）。
  - 未準備の内側: `take(if id(true) { true } else { false })` が下見で記録されず、本番で受理される（要件3.7、4.1）。外側が成立しない `f(1, bad::<i32>(1))`（`f<T, U>`）でも内側の境界の違反が報告される。
  - 決まらない型仮引数を全部挙げる1件の診断（要件3.1）、個数の不一致（要件3.6）、部分指定の拒否（要件4.2）。
- 意味解析のテスト（`generic_types/functions/tests.rs`、`worklist/tests.rs`）
  - generic本体での推論: `fn g<T>(x: T) { f(x); }`、`Box<T>` と `[T; N]` を推論する本体、具体型を推論する本体を、型引数を書いた本体と同じ具体化と再入の診断になることで確かめる（要件1.8）。
  - generic本体のリテラル: `first(x, 1)`、`first(x, 2147483648)`、`first(x, 1 << 32)` が、型引数を書いた場合と同じ診断になる（要件2.6）。
  - 有効でない型引数: `c_int` の変数、タプルの変数、generic本体で推論したmove要素の配列が、型引数を書いた場合と同じ文で呼び出し箇所に報告される（要件3.5）。
  - 段階Bへの引き継ぎ: 非generic関数の `main` から `take(Box::<i32> { v: 1 })`（`take<T>(x: Box<T>)`）を呼び、ほかのgeneric宣言が名前付き型を使う場合でも、正しい具体化が呼ばれる（要件1.7）。
  - 境界の違反の後: `outer<T>(x: T, y: [T; 1])` から `leaf(x, y)`（`leaf<A: Add, B: Add>`）を推論で呼ぶ場合に、宣言時の `T` と具体化時の `[i32; 1]` の違反が、型引数を書いた場合と同じく両方報告される（要件1.8、3.5）。
  - 入れ子: `first(id(1), 2u8)` の矛盾、`id::<i32>(id(1))` の受理（要件3.2、4.1）。
- 受理例と拒否例（`tests/generic_functions/inference_*.cyt`）: 同じモジュール、importしたモジュール（`support.first(40, 99)`）、同梱 `std` の呼び出し。範囲外のリテラル（`std.max(x_u8, 256)`）は拒否、`std.max(x_u8, 255 + 1)` は実行時の検査になる（要件2.5）。`row(arr3)` の長さの違い（要件1.6）、配列リテラルの実引数（要件1.5）、具体の仮引数（要件1.4）。
- 等価性（`inference_explicit_equivalence.py`）: 型引数を書いた呼び出しを多く含む `tests/generic_functions/matrix.cyt`（`matrix_support.cyt` を使う）と、新しい受理例・拒否例から、型引数を除いた版を作って比べる（要件1.7、2.5、2.6、3.3〜3.5、4.3）。
- 解析の経路: `std` を使う非genericのプログラムで、同名の非generic関数 `fn min(x: i32)` を呼ぶだけでは診断が変わらない（サイズの診断が増えない）。`std.min(a, b)` と `std.min::<i32>(a, b)` で診断とCが一致する（要件1.7、4.1）。
- 互換性: 既存の `cargo test` と `tests/generic_functions/` の行列を通す。加えて、`origin/main` で作った `cytlusc` と変更後の `cytlusc` で、既存の受理例（`tests/` の `.cyt` で型引数を書いた呼び出しを含むもの）のCの出力と、既存の拒否例の診断が一致することを確かめる（要件4.1）。`compare_baseline.ps1` は固定のコミットがこのリポジトリにないので使わない。
- 文書: `python3 tests/run_docs.py` を全部通す（要件5）。

## 設計上の判断

- 推論を下見の型検査に置き、準備と本番を共有する。本番で推論して具体化する案は、型検査の途中で具体化を作る仕組みが要るので採らない（research.md）。
- generic本体の推論は抽象のまま一度だけ行い、具体化ごとに推論し直さない。段階Bの worklist の順序を変えずに済む。
- 推論が成立しない呼び出しは記録しない。成立しない呼び出しは具体化を持たないので、本番で診断して `Poisoned` にするだけでよい。
- 汎用関数の解析に入る条件は名前で広めに取る。std をimportしただけのプログラムに下見を足さないため。

## 危険と確かめ方

- 下見と本番の推論の食い違い: 未確定の実引数があれば記録しない規則で、記録した型引数は後の回でも変わらない。準備済みの呼び出し（`source_uses.calls`）は範囲ごとに1件で、`collect_body_calls` は既に準備した範囲を集め直さない。この性質を、入れ子の推論の単体テストで確かめる。
- 下見の費用の増加: 下見の各回で `function_size_limits` も計算する。また推論の入れ子の深さだけ回数が増える。既存の型引数を書いた入れ子と同じ性質で、`run_compact` の所要時間を変更の前後で比べる。
- 未準備の内側の呼び出しの検出: 結果の型だけでは分からない式（値の `if` など）があるので、`call_signature` が準備済みの呼び出しを見つけられなかった回数で判定する。この回数を数え漏らす経路（呼び出しの型検査を経ない、generic呼び出しの準備の参照）が増えたら、この規則を見直す。
- 参照なしの参照の仮引数の期待型: 推論が成立しない呼び出しで、置き換えた仮引数の型に、まだない名前付き型の具体化が要る場合は、その型仮引数を置き換えずに型検査する。このとき、型引数を書いた場合に期待型から出る診断（要素の範囲外など）が、参照の診断に置き換わることがある。呼び出しはどちらでも拒否され、ほかの実引数の推論に失敗した場合だけに起きる。
- 推論の失敗時の診断と、型引数を書いた場合の診断の一致: 分類の順を `type_argument` の判定の順に合わせて手で保つ。`type_argument` の判定の順を変えたら、等価性の検査の拒否例で気づける。
