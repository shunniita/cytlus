# Unit 型引数と値の調査記録

## 概要

初回は `9ca568d` を基準に既存機能との差分を調べた。設計の再調査では `603eb15` のコードと[改訂後の要件](requirements.md)を使った。両版の `src` と `tests` に差分はない。要件書の SHA-256 は `84546fd6a6367eaeb87e30dd2b140d5e826085f0a2360a1579d3df39d8739171` で、[要件2.3の改訂記録](workflow-delegation.md)と一致する。以下の行番号と実測は実装前のものである。

## 調査記録

### 式の入り口と非値

- `src/parser.rs` の反復解析は1745行付近でグループを開き、2041行付近の括弧解析も内部の式を要求する。後者だけ直すと空の括弧が前者で消費される。`src/ast.rs` の `Expression` に両括弧を保持する葉を追加する。
- `src/semantic/typing.rs` の2978行付近は型だけで値を拒否する。同じファイルの代入と複合代入も `Unit` を返す。`src/semantic/typing/call_inference.rs` の298、332、477行付近に推論独自の拒否がある。型判定を単純に削除すると代入まで候補になる。
- `src/semantic.rs` の4687、5060行付近は返却の検査が分かれている。`src/semantic/tagged_unions.rs` の699行付近は候補から `Unit` を外す。通常の返却だけ変更しても後始末内の式と分岐に旧制限が残る。

### 型位置と組み込み境界

- `src/semantic.rs` の `TypePosition` と `src/semantic/generic_types.rs` の記号型解決に同じ許可規則が必要である。記号型は既に `Unit` を表現できる。`src/semantic/typing.rs` の `BuiltinBound::accepts_concrete` はコピー可否にmove判定、等値比較に `BinaryKind::Equality` を使う。新しい比較トレイトは不要である。
- `src/semantic.rs` の1695行付近はオブジェクトの `Unit` を到達不能とし、`src/semantic/generic_types/functions/sizes.rs` の106行付近はサイズ未確定とする。`src/cnames.rs` の1710行付近も配列の最内要素に `Unit` が来ないと仮定している。直接指定と置換後を同じ試験で比較する。

### 評価計画と生成C

- `src/types.rs` の `EvaluationPlan` の説明と `src/semantic/evaluation.rs` の `assert_value_type` は `Unit` を格納から除外する。`src/semantic/evaluation/propagation.rs` の124、126行付近でも分岐結果を除外する。`src/codegen/tagged_unions.rs` の334行付近で腕の出力が結果型に依存する。値を要求する経路を一緒に変更する。
- `src/codegen.rs` の343行付近は `Unit` を `void` に変換する。関数ポインター、ABI宣言、`generate_return` でも出力位置の区別が必要である。`src/codegen/export_header.rs` の既存試験は明示・省略どちらも `void` で固定している。
- `tests/postfix_propagation.rs` には `unit()?` の拒否例がある。成功側の型が `Unit` の場合と、伝播元自体が `Unit` の場合を分けて維持する。

## 設計レビュー後の再調査

### 返却の構文と意味（Astra 1、Gemini 1）

`src/parser.rs:1545–1557` は `return` の次に必ず式を読む。`src/semantic.rs:5047–5068` は `Some` だけを検査し、`src/semantic/returns.rs:39` は式の有無を問わず経路を終了する。構文だけを追加すると、非Unit関数でも値を返さず経路検査を通る。`closure_typing.rs:223–230, 271–273` も本体ごとの戻り型で同じ検査を呼ぶ。そこで、裸の返却の適否を `analyze_statements`、値の照合を `check_returned_value` に分ける。`semantic.rs:5057–5063` は後始末内の経路であり、具体化専用の処理ではない。

`tests/hosted_entry/run.py:37, 269–286, 455–457, 488` は裸の返却と呼び出しの返却をともに拒否で固定している。`runtime_case`（196–205行）と `observer.c` は別のフックを要求する。元の2入力をそのまま実行するため、起動関数の改名とビルドを再利用し、`noop` の回数と終了値を調べる。`tests/type_diagnostics.rs:365–378` では `return noop();` を成功へ、`return 1;` を通常の型不一致へ移す。省略戻りにも同じ診断を使う。`typing.rs:5586–5615` は整数を非整数に確定できなければ既定型で取り直せる。

### 値を要求する位置と推論（Astra 2、Gemini 2）

- `parser.rs:2058` は括弧の内側をそのまま返す。`typing.rs:2242–2248, 6389–6488, 6495–6701` では代入・複合代入の内部結果に `Unit` を使う。`type_expression` が型を記録する前に、代入の枝で値を要求された場合を失敗にする。`resolve_typed_value` の旧拒否だけに頼ると、前置・二項演算、参照不足、直接呼び出し連鎖の引数、演算の引数、複合代入の右辺（2286、2564、3173、3906、5026、5147、6565行）や `range_foreach.rs:191` には届かない。
- `typing.rs:1978` と `tagged_unions.rs:509, 758–765` は伝播元、照合対象、期待型なしの腕へ `Statement` を渡す。`value_if.rs:20, 63` も枝の期待型と本体の要求に依存する。`tests/tagged_unions_codegen.rs:461–477` は式文と更新節での代入を含む腕を実行する。文の結果を捨てる位置にだけ `Statement` を渡せば、この使い方を保てる。
- `typing/call_inference.rs:204–216, 279–281, 376–380, 464–470` は配列を保留する。`typing.rs:4143–4195` の枝刈り走査は一部の呼び出しや束縛、照合を扱うが、代入そのものを検査しない。ここで代入を一度検査すれば、`Checkpoint` の変化が `finish` の結果に残る。`suppressed`（170–189行）は仮引数の型に出現する型変数ごとに判定するため、別の型変数の不足と矛盾を保存できる。
- `tests/compound_assignment.rs:162–166`、`tests/tuple_assignment.rs:507–521` の代入位置の旧診断を改める。不正な左辺は別に残す。`typing/call_inference/tests.rs:405` と `tests/generic_functions/inference/rejections.json:72, 209` は `Unit` 呼び出しを非値としている。`id(unit())` は成功し、`many(unit(), 1u8, 2u8)` は引数1と2で型が矛盾する。`const_eval/uses.rs:580` の列挙には新しい葉が必要で、`const_eval/check.rs:343` の既定の拒否は残る。

### 置換と署名の再利用（Gemini 3）

`src/semantic/generic_types/uses.rs:711–729` は参照の渡し方と参照先の型位置を分ける。`instances.rs:698–717` では位置を記号型の解決に使うが、`resolve_symbolic_use`（516–625行）は `Parameter(index)` をそのまま置換する。`&T` ではこの戻り値が直接の参照先になるため、`substituted_type` に戻った時点で元の位置と照合できる。`std.swap`（`src/stdlib/std.cyt:30`）の `Copy` 境界だけでは `Unit` の直接参照を防げない。

`uses.rs:608–653` は具体化時に同じ宣言と型引数の署名を再利用する。署名作成時だけの診断は2箇所目で失われる。無効状態を保存し、`prepare_call` が各呼び出しの範囲を付ける。`functions.rs:345–393` の探索用診断は破棄されるが、`collect_calls` は本来の診断列を受け取る。`functions/worklist.rs:603–605, 638–651, 710–723` では呼び出し元の具体化に属する誤りと宣言時の誤りを照合できる。予約しない署名のキーからは呼び出し元を復元できないため、位置違反を署名所有の診断にはしない。`functions.rs:25–38` は仮引数型を見ないため、`Unknown` への変更だけでは `worklist.rs:178–190` の予約を止められない。

`semantic.rs:2070–2075, 3740, 3784–3815` の確認では、配列の要素位置へ降りる前にタプル自体の位置制限がある。直接のタプル参照まで許可する案は採らない。`generic_types.rs:808–817` の閉じた型の起点と `instances.rs:190` の表明は同じ条件にそろえる。`#[repr(C)]` のフィールドは `semantic.rs:3286–3318` の許可リストが別にあるため、内部の `Unit` を許しても公開位置の診断が残る。

### 分岐と一時領域（Gemini 4）

`semantic/evaluation/propagation.rs:53–63, 111–138, 151–171` は `ValueIf` と `LetIn` でのみ破棄を調べ、`Match` は自身が所有する。`codegen.rs:1759–1777` は文の `Unit` 型の式 `match` を分岐文にし、`codegen/tagged_unions.rs:308–312` から各腕を文として生成する。型の除外だけを外すと、読み書きしない領域が残る。そこで `Unit` では腕の結果から親へたどり、破棄なら領域を作らない。値を渡すときは `codegen/propagation.rs:971–989` の同一領域の再保存を避ける処理を `codegen/tagged_unions.rs:444–465` でも使う。`validated/closure_evaluation_tests.rs:133` と `validated/value_if_evaluation_tests.rs:117` の表明は文で不要な領域と値に必要な領域を区別する。

### Cの戻り宣言と呼び出し経路（Astra 3、Gemini 5）

- `src/codegen/closures.rs:235, 282, 335` は本体、関数ポインター、前方宣言でそれぞれ `c_type(return_type)` を呼ぶ。`codegen.rs:295` の `CCallback`、`codegen/c_callbacks.rs:50` の入口、`codegen/export_header.rs:74–77, 100–112` から `codegen.rs:1166` へ渡す型名解決も格納型を兼用している。`codegen/extern_calls.rs:210–217` は同じ宣言経路と `Unit` 用の呼び出し文を使う。戻り位置での分岐を共通化し、非Unitのヘッダー用の型名を保つ。
- `codegen.rs:2158–2228` では連鎖と無名関数が通常の呼び出しより先に戻る。`render_sequenced_scalar_calls`（2319–2371行）は引数型と段数で判定するので、最外の戻り型だけが `Unit` でも65段で到達する。`codegen/sequencing.rs:791–804` と `codegen/propagation.rs:504–532` にはメソッドを直接描画する枝がある。通常描画と伝播計画それぞれの外側で値化すれば、置換済みの式や子の退避を再実行せずに済む。

### 現行版での実測

`603eb15` で `CARGO_TARGET_DIR=target/design-rev` を指定し、`cargo build --locked --offline --bin cytlusc` が終了コード0となった。次の結果は新設計の合格判定には使わない。

| 入力・条件 | 現行版の結果 |
|---|---|
| `unit_bare_return.cyt`、明示 `Unit`、`-> T`、`fn() -> i32` の裸の返却 | 各終了1。`;` に式を要求。`unit_value_return.cyt` と省略戻りの `return 1;` は各終了1、値の返却を拒否 |
| 可変 `x` の代入を両辺の比較、配列、参照引数、両腕、伝播元、照合対象に使った入力 | 終了1。比較は両辺の `Unit`、`id([x=1])` は型引数不足だけ、明示形は代入位置だけ。`see` の両形式は参照不足、腕は式全体、伝播は `?`、照合は対象型を診断 |
| `&[i32; 2]`、`&[[i32; 2]]`、`fn([i32; 2]) -> i32` | 終了0。要素を `Unit` にした入力は旧診断。`&(i32, i32)` と `&(Unit, i32)` はいずれもタプルの位置違反 |
| `i32` での `see` の明示・推論、`std.swap` 2回と汎用関数からの `see(&v)` | 終了0。前者の生成Cでは `see` と `swap` が各1定義。`see::<Unit>` は型引数自体で拒否されるため、新しい無効署名の動作はソースから検討した |
| 成功する `?` を含む代入を腕に持つ文の `match`、`fn() -> Unit` の間接呼び出し | 変換は各終了0。前者はアドレス・伝播入力・照合対象の3個の一時変数。後者の呼び出し用ポインター、前方宣言、定義は `void`。GCC・Clangで各ビルド・実行とも終了0 |
| `tick(i32) -> i32` を連ね、最外を `sink(i32) -> Unit` とした式文 | 合計64段では退避列なし、65段では `cytlus_prefix_spills_i64` に退避。`sink` の引数を条件に使うと両構成で変換、GCC・Clangのビルドと実行が各終了0。空の `sink` は両コンパイラで `unused-parameter` によりビルド終了1 |
| Cの文 `((unsigned char)0);`、`(u(), ((unsigned char)0));`、未使用の `unsigned char tmp;` | GCC・Clangとも各終了1。前2件は `unused-value`、後者は `unused-variable`。`(void)(u());` と `(void)((u(), ((unsigned char)0)));` は各終了0 |

Cの検査には `-std=c99 -Wall -Wextra -Werror -pedantic-errors` を使った。末行の小例は `-fsyntax-only` で個別に確認した。

## 第2回設計レビュー後の再調査

### 比較と呼び出し連鎖

- `src/semantic/evaluation.rs:1169–1194` は評価順を守るために必要な辺だけを退避する。`u == u` には退避がなく、`src/codegen.rs:2839–2898` の通常出力では同じC変数同士を比較する。`render_infix_tree`（2445–2518行）なら置換前の両辺の範囲が分かる。そこで型を判定し、生成には退避・伝播後の式を使えば、両辺を再評価せずに比較結果だけを定数にできる。
- `src/semantic/typing.rs:3890–3941` は単引数の直接呼び出しを反復処理するが、`src/codegen.rs:2351–2358` は仮引数が `Unit` だと収集を打ち切る。さらに2419–2443行は中間段の戻り値を退避先へ代入するため、単に `Unit` を退避種別に追加すると `void` を代入してしまう。中間の `Unit` 呼び出しは単独の項にし、次の段に0を渡す。既存の `join_c_expression_groups` を再利用できる。

### Cの小例による確認

実装前のため、次の入力は手書きの等価Cである。GCC 16.2.0 と Clang 23.1.6 で `-std=c99 -Wall -Wextra -Werror -pedantic-errors` を指定した。拒否例は `-fsyntax-only`、成功例は比較と連鎖をまとめたプログラムを `-O0` と `-O2` で検査した。

| 入力 | 結果 |
|---|---|
| `unsigned char u` の `u == u` と `u != u` | GCC・Clang とも各終了1。`-Wtautological-compare` |
| `void f(unsigned char)` を1,024段入れ子にし、内側の各呼び出しにコンマで0を続けた文 | Clang で終了1。括弧の深さが上限2,048を超えた |
| 両辺を `(void)` で捨てて真偽値を返す比較と、32項ずつまとめた1,024段の呼び出し列 | 2コンパイラ × 2最適化の全4構成でビルド・実行とも終了0。自己比較と2関数の比較は等値が真、不等が偽。2関数の記録は各12。連鎖は文と値で各1,024回呼び出し、値は0 |

### 既存試験と文での破棄

- `tests/tuple_assignment.rs:525–532` の3例のうち `()` だけが式になる。`src/semantic/typing.rs:6405–6417` は不正な左辺の範囲に診断し、右辺との型不一致を重ねない。
- `src/semantic/evaluation.rs:3889–3924` は `i32` を退避する要求の型だけを差し替える。`assert_temp_type` が通っても、2636–2653行の計画との照合で失敗する。格納型の許可を直接試し、不一致の拒否も残す。
- `src/codegen/propagation.rs:39–94, 971–989` の `ValueIf` と `LetIn` は結果領域がないとき、末尾を処理した後に `(void)0` を返す。`generate_expression_statement` で改めて破棄する必要はない。

## 方式の比較

| 候補 | 利点 | 採否 |
|---|---|---|
| 全ての `Unit` を消去 | 格納を省ける | 配列の要素、引数個数、入れ子の副作用に専用処理が必要になるため見送る |
| 内部関数も値を返す | 一部の呼び出しが直接値になる | 暗黙の末尾到達、関数ポインター、外部境界の変換箇所が増えるため見送る |
| 格納は1 Cバイト、返却は `void` | 現在の戻り規約と通常の格納処理を再利用できる | 採用する。呼び出しから値への変換を生成器に集約する |

## 設計判断

共通化するのは型位置の許可、代入の識別、Cの戻り宣言である。型推論の別実装、`Unit` 専用の所有権規則、標準列挙型の特別なレイアウトは増やさない。`unsigned char` は既存の標準C出力だけで使え、追加ヘッダーも不要である。Cの格納型が同じでも言語上の `u8` と型同一性を共有しない。

## リスクと対策

- 副作用のある式が消える危険には、順序の記録、失敗時の打ち切り、最適化別の実行結果で対処する。
- 配列では要素数に応じた容量が必要になる。従来のサイズ上限とオーバーフロー検査を適用し、ゼロサイズを仮定しない。
- 古い拒否試験のうち参照や関数型などの範囲外の制限は残す。拒否理由を確認して移行し、まとめて削除しない。

## 参照と調査範囲

[ロードマップ](../../steering/roadmap.md)、[構成と責務](../../steering/structure.md)、[言語仕様](../../../docs/LANGUAGE_SPEC.md)、[前の推論要件](../generic-type-argument-inference/requirements.md)を参照した。初回調査では公開版のコード索引（2026-12-12T17:37:42Z）で `infer_call` の定義と呼び出し関係を調べた。対象に更新情報の差があったため、判断にはチェックアウトの該当ソースを直接使用した。 第2回の再調査では `kiro-spec-design` の既存機能向けの手順に沿い、変更箇所と回帰試験を要件に照らした。索引の世代と対象範囲を確認できなかったため、該当箇所は `603eb15` の実ソースで確認した。
