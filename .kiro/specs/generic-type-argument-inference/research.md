# generic-type-argument-inferenceの調査記録

## 調査の範囲

既存の意味解析を拡張する仕様なので、軽い調査（既存の拡張点、互換性、危険）を行った。外部の依存は増えない。調査はコードの読解と、`target/debug/cytlusc.exe`（2026-12-12ビルド）での診断の確認による。

## 既存の構成

- 入口は `src/validated.rs` の `requires_function_instances`。型仮引数を持つ関数か、型引数を書いた呼び出しがあれば、`analyze_prepared_function_instances`（`src/semantic.rs`）の汎用関数の経路に入る。
- 段階A `check_declaration_bodies`（`src/semantic/generic_types/functions.rs`）は、`T` を `ResolvedType::OpaqueParameter` のまま全本体を型検査する。その前の `prepare_calls` が、捨てる前提の型検査（下見）と呼び出しの収集（`uses::collect_calls` → `prepare_call`）を、収集済みの呼び出しが増えなくなるまで繰り返す。型引数を書いた呼び出しの入れ子は、この繰り返しで外側へ順に準備される。
- 下見の型検査から収集への受け渡しは `AnalyzedBodies::generic_call_targets()` だけで、呼び出しの範囲から `GenericCallTarget { function, deferred_after_error }` を引く。
- `prepare_call`（`src/semantic/generic_types/uses.rs`）は、解決済みの型引数の列から有効性の状態・境界・置換署名を作り、`GenericCall` を呼び出しの範囲で登録する。型引数の構文が要るのは、型引数を書いた位置（`explicit_span`）と、本体での解決（`collect_body_calls`）だけである。
- 段階B（`functions/worklist.rs`）は非generic関数を根に具体化をworklistでたどる。各具体化で `collect_body_calls` を具体的な型引数で再び走らせ、`add_edges` が `InstanceKey` を作る。再入の検査もここで行う。各具体化の本体は最後に型検査し直す。
- 型検査（`src/semantic/typing.rs`）は、`call_signature` で準備済みの `GenericCall` の置換署名を取り、`check_call_arguments` で各実引数を仮引数の型を期待型として検査する。コード生成は呼び出しの範囲から `FunctionId`（具体化）を引くだけで、型引数の構文に依存しない。
- 同じモジュール、importしたモジュール（`resolve_qualified_callee`）、同梱 `std` の呼び出しは、どれも同じ `call_signature` を通る。

## 確認した事実

- 接尾辞なしのリテラルは、期待型なしの型検査で `TypeResult::PendingInt` / `PendingFloat` になり、`finalize` で期待型があればその型に、なければ `i32` / `f64` に決まる。`wrapping_add` は一方が `Pending*` のとき他方の型で確定させる。要件の「接尾辞なしの数値リテラル式」の範囲は、期待型なしで型検査した結果が `Pending*` になる式と一致する。`-(1 + 2)` は `x: i8` に対して `expected i8, found i32` になり、`Pending*` にならないことを確かめた。
- 型引数を明示した呼び出しの次の診断は、型引数の値によらない。
  - `&T` に参照でない値: `reference parameter requires an explicit reference argument with matching access`
  - `&T` に `&mut x`: `reference argument access does not match the parameter`
  - `Unit` の値: `expected a value, found Unit`
  - 無名関数: `function literals are only allowed in immutable let bindings or matching call arguments`
  - 呼び出し可能な束縛: `callable bindings are only allowed as callees or matching call arguments`
- 型の形の不一致は型引数の値を含む（`f::<u8>(3)` に `expected std.Option<u8>, found i32`）。
- `&T` は型ではなく、仮引数の渡し方 `ParameterPassing::Reference(access)` と型 `T` の組で表される。
- 型引数の位置の規則（`c_int`、タプル型、関数型を型引数に置けない）は、型引数の構文を `TypePosition::TypeArgument` で束縛するとき（`generic_types.rs` の `bind`）に検査され、`prepare_call` には届かない。
- 値の `if` は、条件の型検査が `Poisoned` でも両分岐から `Known` を返しうる（`value_if.rs`）。網羅性の違反は型を保ったまま診断だけを出す（`tagged_unions.rs`）。実引数が診断済みか、未準備の呼び出しを含むかは、結果の型からは分からない。
- 段階Aの `GenericCall.type_arguments` は `OpaqueParameter` を含みうる。段階Bでは `SymbolicType`（`Parameter(index)` を持つ）を `Builder::resolve_symbolic` で具体化する仕組みが既にあり、必要な名前付き型の具体化もそこで作られる。

## 設計の判断

### 推論は下見の型検査で行い、準備は型引数を書いた場合と共有する

- 案1（採用）: 下見の型検査で実引数の型から型引数を推論し、`GenericCallTarget` に推論した型引数を載せる。収集は、型引数の構文を解決する代わりにその型を使って `prepare_call` を呼ぶ。本番の型検査と段階Bは、準備済みの `GenericCall` を型引数を書いた場合と同じ経路で使う。
- 案2（不採用）: 本番の型検査の中で推論と具体化をまとめて行う。具体化と名前付き型の具体化は型検査の前に固定されているので、型検査の途中で新しい具体化を作る仕組みが要り、段階Bの worklist の順序も崩れる。
- 案1の利点: 要件1.7（明示した場合と同じ具体化・検査・生成）が、同じ関数を通ることで成り立つ。要件2.5・2.6の診断も、準備済みの署名でリテラルを検査する既存の経路から出る。

### generic本体の推論は抽象のまま記録する

段階Aで `T` を抽象のまま推論し、`SymbolicType`（名前付き型を由来の宣言と型引数で、呼び出し元の型仮引数を `Parameter(index)` で表す形）で記録する。段階Bは新しい `Builder` を作り、generic宣言を収集の対象から外すので、名前付き型の `NamedTypeId` が段階Aと一致しない（`worklist.rs` の `Builder` の作成、`uses.rs` の収集対象）。`ResolvedType` のまま渡すと別の型を指しうるため、呼び出し元がgenericかどうかによらず、その時点の `Builder` で `resolve_symbolic` にかけて解決する。具体化ごとに推論し直す案は、`add_edges` が本体の型検査より前に走るので、worklistに推論の結果を戻す新しい繰り返しが要るため採らない。

### 汎用関数の経路に入る条件

`has_explicit_calls` は型引数を書いた呼び出しだけを見ている。型引数を省いた呼び出しも、呼び出される名前がいずれかのgeneric関数の名前と一致すれば対象に含める（`has_generic_calls`）。局所の束縛に隠された名前も含むので、条件は広めに取る。std をimportするだけで下見を1回走らせる案（型仮引数を持つ関数があれば常に）は、generic関数を呼ばないプログラムの型検査の時間を増やすので採らない。

## 合成の結果

- 一般化: 推論、型引数を書いた呼び出し、generic本体の呼び出しは、どれも「解決済みの型引数の列から `prepare_call` で準備する」の特別な場合にまとまる。入力の出どころを `TypeArgumentSource`（書いた構文か推論か）で分けるだけにする。
- 採用か自作か: 単一化の部品は既存にない（`traits.rs` の置換は1引数のトレイト署名専用）。対象が `ResolvedType` の構造をたどる照合だけなので、外部のライブラリは使わず小さな関数を作る。
- 簡素化: 推論の結果に専用の型や表は作らず、`GenericCallTarget` に1つ欄を足す。期待型・部分指定・`_` のための拡張点は作らない。

## 危険

- 下見の型検査の回数が増える。入れ子の推論は、内側が準備されるまで外側を記録しないので、入れ子の深さだけ繰り返しが増える。既存の明示した呼び出しの入れ子と同じ性質である。
- 下見の結果と本番の結果が食い違うと、`source_uses.record` の `assert_eq!` に当たる。推論は、推論に使う実引数がすべて型の決まった状態のときだけ記録し、同じ範囲を二度記録しない。
- 型検査の副作用（診断、参照、評価値の記録）を二重にしない。本番で準備済みの呼び出しは、型引数を書いた場合と同じく実引数を一度だけ検査する。推論に失敗した呼び出しは、推論のために型検査した結果をそのまま使い、もう一度検査しない。
- 要件3.3と3.4の両方に当たる混在の場合（形の合わない実引数と配列リテラルにだけ `T` が現れる）は、要件の文どおりに扱う。詳細は design.md の「診断を重ねない条件」。
