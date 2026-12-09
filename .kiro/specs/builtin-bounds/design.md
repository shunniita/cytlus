# Design Document: builtin-bounds

## Overview

汎用関数に `Copy`、`Eq`、`Ord` の組み込み境界を追加する。宣言時は型仮引数の名前と同一性を保ち、解決済みの境界からコピーと比較の可否を決める。呼び出しでは型引数ごとに境界を検査し、合格した具体化を既存のワークリストへ登録する。具体化した本体は、具体型で直接書いた本体と同じ型検査、評価計画、C生成を通る。

コード参照の基準は `spec/method-syntax` と `spec/builtin-bounds` の開始版 `61b590ae6ca40a9a3d5b04c12a0affe8f99c8c06`。具体型の可否と出力の観測は[調査記録](research.md)にある。

## Architecture

```mermaid
flowchart LR
    AST[既存の境界構文] --> Bounds[宣言モジュールでの境界解決]
    Traits[TraitTable] --> Bounds
    Bounds --> Decl[不透明な型仮引数の本体検査]
    Bounds --> Args[型引数ごとの境界検査]
    Types[引数別の型形成・サイズ検査結果] --> Args
    Decl --> Args
    Args --> Worklist[具体化と再入検査]
    Worklist --> Body[具体型での本体再検査]
    Body --> Eval[既存の評価計画と直接呼び出し辺]
    Eval --> C[既存のC生成]
```

## Boundary Commitments

- 意味解析が関数境界の名前を解決し、利用者定義トレイトと組み込み境界の同一性を区別する。宣言順を保持し、`Ord` による `Eq` の充足は判定時に扱う。
- 宣言時の型検査とmove検査は、明示した境界で保証される操作だけを許す。組み込み境界の関わる呼び出しは、型引数ごとの妥当性と具体型の境界を検査してから具体化へ渡す。従来のトレイト境界だけの呼び出しは6.1の経路を通る。
- method-syntax 要件3.2に、`T: Copy` の参照仮引数から値レシーバをコピーする場合を加える。トレイトの選択、借用、再入、到達可能性、C名は既存の契約に従う。
- 比較器とコピーの実行は具体型の処理に従う。`str` の比較を含め、具体化の出力は既存の具体型向け経路を通る。

## Out of Boundary

- 算術境界、`Clone`・`Hash`・`Default`、利用者定義の演算子オーバーロード、組み込み境界への `impl` と `derive`。
- 型引数付きstruct・enumの宣言への境界、`where` 節、トレイトオブジェクト。クロージャ、スライス、型引数、matchの対象型に関する既存の制約の緩和。

## Allowed Dependencies

- 名前解決は `TraitRef`、宣言モジュール、`TraitTable`、既存の可視性検査を使う。具体型の境界判定は `ResolvedType`、名前付き型の具体化済みスキーマ、`MoveKinds`、既存の具体型の比較規則を使う。
- 本体の検査は `TypingContext`、`ReferenceTable`、既存のmove解析を使う。具体化は `InstanceKey`、`GenericCall`、`Worklist` を使う。出力は `ValidatedProgram`、評価計画、`KeepSet` と既存のC名を使う。現行のRust・テストツール構成で実施する。

## Revalidation Triggers

- 境界の構文、宣言モジュールの探索、可視性、トレイトパスの書き換えを変更したら、要件1、4.1、6.1を再検証する。
- 型引数の形成、スキーマの状態、copy/moveの伝播、place・レシーバ・match・`defer` の解析を変更したら、要件2、3、4.3、4.4を再検証する。
- 境界順、ワークリスト、呼び出し辺、評価計画、C生成の変更では、要件4、5、6.1を再検証する。掲載例の変更では、6.2と6.3を再検証する。

## Components

### 境界の解決とトレイト表

- `src/parser/generic_types.rs` の `parse_type_parameters` と `parse_type_parameter_bounds` は、`src/parser/traits.rs:parse_trait_ref` を使い、既に識別子と `+` で境界を読める。`FunctionDef.bounds` と `TraitRef` を使い続ける。名前の意味は意味解析で確定する。
- `src/semantic/traits.rs:ResolvedGlobals::resolve_function_bound` で、解決結果を `Bound::Trait(TraitId)` または `Bound::Builtin(BuiltinBound)` にする。`BuiltinBound` は `Copy`、`Eq`、`Ord` の3値。`src/semantic.rs` の `function_bounds` と `bounds_of` はこの型を使い、型仮引数順と記述順を保つ。`resolve_function_bounds` の既存の無効境界管理を引き継ぎ、名前解決に失敗した型仮引数への連鎖診断を抑える。
- `TraitTable::named` で関数の宣言モジュールの同名トレイトを先に調べる。見つかったトレイトと修飾名は `resolve_trait_ref_with_visibility` で検査する。非修飾の3名で同名トレイトがなければ、型・関数・定数・importの名前とは独立に組み込み境界を選ぶ。重複は解決済みの境界の同一性で判定し、2回目を指す。`Eq + Ord` は両方を格納する。
- `resolve_impls` は非修飾の3名と同じモジュールに利用者定義トレイトがない場合、名前を指す診断を出してその実装を登録しない。`TraitTable::lookup`、`signature`、`trait_methods` と `src/semantic/typing.rs:trait_call_target` は `TraitId` を使う。宣言時の探索では境界リスト中の `Bound::Trait` のみを候補とする。
- `src/trait_paths.rs:Rewriter::rewrite_constructor` は実在するトレイト名でのみ式を書き換える現行経路を使い、`Copy::<i32>::Make(42)` は同名トレイトがなければ既存のenumコンストラクタ検査を通る。

### 具体型の分類と宣言時のコピー保証

- `ResolvedGlobals::missing_impl` の型仮引数順・境界順の走査を再利用し、個々の境界の判定を分岐させる。`Trait` は `TraitTable::lookup`、`Copy` は妥当な具体値型に対する `MoveKinds::contains_move`、`Eq` と `Ord` は `BinaryKind::accepts` の具体型の等値・順序の述語を使う。`src/semantic/typing.rs` から具体比較の可否を狭い関数で共有し、型の一覧はそこで管理する。`Tag<Owned>` の値の分類は格納内容で決まり、型引数 `Owned` の妥当性は別途検査する。
- `src/semantic/generic_types.rs:TypeDeclarations::bind` の型引数の制約と、`src/semantic/generic_types/instances/validation.rs:validate` の型形成の検査を先に適用する。参照、スライス、関数型、`Unit`、move型を要素とする配列・タプルを境界判定で救済しない。配列長とオブジェクトサイズにも既存の上限を適用する。
- 宣言本体の解析に使う `MoveKinds` には、有効な境界から得た `Copy` の保証を `OpaqueParameter { declaration, index }` ごとに渡す。現行の `MoveKinds::for_declarations` は `opaque_is_move` を一律に `true` とし、`contains_move` が型仮引数を動かし得る値として扱う。`src/semantic/generic_types/globals.rs:finish_globals` で境界を解決した後、宣言用のmove分類に保証を反映する。`MoveKinds::from_flags` の伝播を明示の `#[move]` と格納型から計算し直し、配列の要素や具体化済みスキーマのフィールド・ペイロードへ伝える。型形成に使う `definite_moves` と妥当性の結果は維持する。具体化した本体は従来どおり具体型を分類する。
- `src/semantic/moves/flow.rs` の `MoveFlow::check_expression` は要素・フィールドの値読み取りを、`check_assignment` は要素・フィールドの置換を検査する。`check_identifier` は参照先の値読み取り・全体置換と、所有する束縛の消費を検査する。どれも宣言本体用のmove分類を使う。`register_defer` はmove型の外側の束縛を保護する。生成Cでは返却値を先に退避し、`unwind` と `src/codegen.rs:render_defer` の経路で脱出時に遅延式を評価する。`src/semantic/patterns.rs:check_binding` は既知のenumの観察matchでコピーできるペイロードを束縛する。`src/semantic/tagged_unions.rs:check_match_subject` は `T` 自体を引き続き拒否する。
- メソッドの値レシーバは `type_method_call` → `check_call_arguments` → `type_receiver` を通る。`type_receiver` が参照仮引数の `OpaqueParameter` を早期に拒否する条件に、`MoveKinds::contains_move` による判定を加える。パス形式の `type_trait_call` は `ResolvedSignature::substitute` で `Self` を置き換え、`check_call_arguments` と `type_argument` へ渡す。値渡し時の参照先の読み取りは `MoveFlow::check_call` と `check_identifier` の既存経路で検査する。どちらも宣言時に選択した `TraitId` から具体化後の実装関数を得る。
- `TypeDeclarations::bind` にあるスライス要素・コールバック署名の具体性要件と、`src/semantic/closure_typing.rs:type_literal` / `copy_type` にある捕捉・リテラル署名の制約を維持する。`T: Copy` の `T` も型としては不透明である。

### 不透明な型仮引数の比較

- `src/semantic/typing.rs:type_infix` では、現行の `BinaryKind::accepts` が `OpaqueParameter` を比較オペランドとして拒否する。比較に限り、両辺の解決後、同じ `(declaration, index)` の型仮引数について `bounds_of` から保証を引く。`==`・`!=` は組み込み `Eq` または `Ord`、順序比較は組み込み `Ord` で受理し、`BinaryKind::result` により `bool` を返す。既存の具体型のリテラル型推論、型の一致検査、非比較演算の可否を使い続ける。
- `moves/flow.rs:MoveFlow::check_expression` の `Infix` は現行では両辺を `UseMode::Value` で調べる。受理済みの不透明型の比較について、比較の直接のオペランドが所有する束縛の識別子なら `PlaceRead` で利用可能性を検査する。参照仮引数、フィールド、添字は `Value` のままとし、`Copy` がなければ既存の読み取り診断を出す。呼び出し引数などオペランド内部の値使用も既存のモードで調べる。左辺から先に状態を進めるので、`id::<T>(x) == x` は右辺で失敗する。
- `TypingContext::record_expression_type` が既に書き込む `BodyAnalysis::expression_types` を使い、比較式の結果が `bool` で両辺が同じ不透明型と確認できる場合に限り、このモード選択を行う。`check_expression` と `expression_uses` が同じ選択を使い、`consumed_roots` の借用との競合判定と実際の消費を揃える。参照仮引数の判別には `ReferenceTable` を使う。比較で束縛が読まれる事実は `defer` の保護にも渡す。
- `type_checked_operation` の既存規則を維持する。`checked_*` の引数は整数型で、二項演算では型が一致し、`checked_neg` には符号付き整数が必要となる。具体整数の呼び出しは既存の補助関数への直接呼び出しを使う。同梱 `std` をimportした未使用本体でも、`T: Ord` だけの `checked_add(x, x)` は `T` の両引数で拒否する。

### 型引数の検査と具体化

`type_call` の `check_concrete_bounds_at_declaration` と `check_forwarded_bounds`、`src/semantic/generic_types/uses.rs:prepare_call` の境界検査を拡張する。既存の汎用関数の探索と `FunctionTypeScope::arguments` による置換を使う。

| 型引数 | 宣言時 | 呼び出し元の具体化中 |
|---|---|---|
| 転送する `T` | 呼び出し先の境界を記述順に照合する。組み込み `Ord` は組み込み `Eq` を満たす。利用者定義トレイトの境界は `TraitId` が一致するものを求める。 | 置換後の型を既存の具体型検査で確認する。 |
| `bool` などの閉じた型 | 本体が未使用でも、型の妥当性と境界を確認する。別の型引数の置換を待たない。 | ワークリストに登録する時点で、具体型を同じ判定に通す。 |
| `Box<T>`、`[T; N]` など | 構文とこの時点で確定する型の制約を検査する。型仮引数への依存は `ResolvedGlobals::depends_on_type_parameter` で判定する。 | 置換で得た形の妥当性を確認し、具体型の境界を検査する。 |

- 呼び出し元の宣言または呼び出し先に解決済みの組み込み境界がある場合に、4.3と4.4の検査を使う。この経路では、宣言時に直接転送と閉じた型の検査を独立に実施する。転送の不足は型引数ごとに最初の未充足境界を1件、妥当な具体型の境界違反は検査段階ごとに先頭の1件とする。双方に組み込み境界がない呼び出しには、現在の型・境界検査と診断順を適用する。具体型の違反で転送の診断を短絡する場合と、`outer<T>` が `leaf::<[T; 1]>()` を呼んで `outer::<Owned>()` の具体化時に `Score` 不足と配列のmove要素違反が両方出る場合も6.1で保護する。
- 新しい経路では、収集した型引数の解決結果に、型引数の番号とソース位置を対応させる。宣言時は呼び出し先の探索と置換署名の準備が収束した後の `function_check_inputs` の結果を使う。`validate` による型形成と `function_size_limits` のサイズ計測から、引数ごとに妥当・無効・置換待ちを記録する。サイズの可否には、`check_sizes` と同じ集約サイズと過大な名前付き型への依存の判定を使う。最終の宣言本体検査で `check_concrete_bounds_at_declaration` にこの結果を渡す。探索用の検査では置換署名を使って呼び出し先を確定し、仮の境界診断は採用しない。宣言時には既存の最終検査のスナップショットを全本体で共有する。
- 具体化では `check_instances_with_constants` が組み込み境界だけのプログラムにも `builder.bound_globals` を用意する。これは解決済み境界と利用者定義トレイトの実装の参照に使う。型引数の収集と `prepare_call` の境界判定・確定した置換署名の作成を分ける。対象の本体（リテラル本体を含む）で型引数を置換・収集し終えた後、辺を登録する前に、組み込み境界の関わる呼び出しがある場合だけ現在のビルダーを `freeze_for_function_check` と同じ型形成・サイズ判定に通す。この追加スナップショットを、その本体で今回収集した対象呼び出し間で共有する。別の本体や具体化には使い回さず、署名の準備などで追加された型は次の対象本体の収集後に取り込む。型IDは維持し、開始時の境界表から新規型の妥当性やcopy/move分類を引かない。
- どちらの段階でも、境界走査は引数別の妥当性結果を受け取り、無効または置換待ちの引数を飛ばす。残りは仮引数順、同じ仮引数内では境界の記述順に調べる。型形成・サイズの診断は元の `TypeProvenance` と既存の型診断・サイズ診断の経路で一度報告する。具体化時の追加スナップショットは判定に使い、診断の出力元は既存の最終経路に置く。無効な型引数から置換署名の派生診断を増やさない扱いを保つ。無効な型引数があっても、別の妥当な型引数の境界違反を報告できる。
- `GenericCall::bound_failed` は具体型の境界違反を伝える。これとは別に、無効な型引数があることを登録前に参照できるようにする。`Worklist::add_edges` は違反・未確定の呼び出しに `reserve` や辺の追加を行わない。宣言時に報告済みの型・境界エラーは既存の診断キーで照合する。
- トレイトのパス形式の辺は `trait_call_dependency`、メソッドの辺は `check_instances_with_constants` が収集する宣言時のメソッド解決を使う。合格した呼び出しは `Worklist::reentries` と `InstanceKey::conflicts_with` に渡す。同じキーへの再帰を許し、異なる型引数列に戻る辺には `reentry_diagnostics` でパス形式またはメソッド形式を含む静的な経路を出す。

### 評価計画とC生成

- `functions/worklist.rs:check_body` で型引数を置換した本体を検査し、`type_infix` が既存の `ValueCandidate::Comparison` と、`str` の場合は文字列比較の事実を記録する。`InstanceAnalysis::plan_evaluations` から `src/semantic/evaluation.rs:EvaluationPlanner::values` と `value_operands` を通り、評価順が観測できる式を必要に応じて退避する。`src/codegen/sequencing.rs` の順序付き評価と `src/codegen/propagation.rs` の `?` の展開を流用する。左辺、右辺の順に1回ずつ評価し、左辺に伝播またはtrapがあれば右辺の評価に進まない。
- `src/codegen.rs:render_expression_with` と `render_expression_without_ordered_values` が、同じ具体型の通常の比較と同じ分岐を使う。数値と `bool` は既存のC演算子を使い、`str` は `src/codegen/strings.rs:string_support` が生成する等値ヘルパーを直接呼ぶ。ヘルパーは長さと全バイトを確認し、`!=` は結果を反転する。配列・集約のコピーは既存の値の退避・代入・引数渡しを使い、変更後もコピー元とコピー先は独立する。
- 選択済みの実装関数は `type_trait_call` または `type_method_call` の `CallTarget::Direct` として `ValidatedProgram` を通り、`src/reachability.rs:KeepSet::compute` がその関数を保持する。既存の具体関数のC名で直接呼び出す。組み込み境界の判定は意味解析で完結する。

## Requirements Traceability

| 要件 | 実現と主な検証 |
|---|---|
| 1.1 | 既存の `parse_type_parameter_bounds`、混合境界の受理例 |
| 1.2 | `resolve_function_bound`、同名トレイト・型・importと非公開トレイトの各例 |
| 1.3 | `resolve_trait_ref_with_visibility`、修飾名の解決・可視性診断 |
| 1.4 | 解決済み `Bound` の重複検査、`Eq + Ord` の受理 |
| 1.5 | 既存の識別子と宣言規則、同名の型・トレイトの互換入力 |
| 1.6 | `resolve_impls`、非修飾の禁止診断と同名トレイトへの有効な `impl` |
| 1.7 | `rewrite_constructor`、同名enumと既存のトレイトパスの互換入力 |
| 2.1 | 妥当な具体値型に対する `MoveKinds`、型分類テスト |
| 2.2 | 具体スキーマの格納型へのmove伝播、`Tag<Owned>` と `Box<Owned>` |
| 2.3 | `BinaryKind::accepts` の等値規則、数値・`bool`・`str` と集約型 |
| 2.4 | `BinaryKind::accepts` の順序規則、浮動小数点の受理と `bool`・`str` の拒否 |
| 2.5 | `TypeDeclarations::bind`、`validate`、不適格型引数と配列・タプルの型診断 |
| 3.1 | 宣言本体の型付けとmove検査、未使用の関数の受理・拒否 |
| 3.2 | `MoveKinds`、観察matchの `check_binding`、`register_defer` と脱出時の実行 |
| 3.3 | `MoveFlow::check_expression` / `check_assignment`、配列のコピー・読み取り・置換 |
| 3.4 | `MoveFlow::check_identifier`、共有・可変参照先の読み取りと可変参照先の置換 |
| 3.5 | `type_receiver` と `type_trait_call`、参照種別と呼び出し形式の組み合わせ |
| 3.6 | `type_infix` の等値判定、`Eq` と `Ord` の両方の受理例 |
| 3.7 | `type_infix` の順序判定、4演算子の受理と `Eq` のみの拒否 |
| 3.8 | `UseMode` の選択、`x == x`、比較内の値渡し、参照先・要素・フィールドの拒否 |
| 3.9 | 型・境界の同一性、match・クロージャ・スライスの既存制約、誤演算の診断 |
| 4.1 | `check_forwarded_bounds`、`Ord`→`Eq` と逆方向・同名トレイトへの転送 |
| 4.2 | 転送不足の先頭選択、未使用本体の複数位置と旧診断の互換入力 |
| 4.3 | `check_concrete_bounds_at_declaration`、`prepare_call`、引数別の型形成・サイズ検査と無効引数の読み飛ばし |
| 4.4 | 境界順の走査、`bound_failed`、診断件数と要求位置、トレイトパス・メソッド経由の再入検査 |
| 5.1 | 具体型の値コピーと比較のC生成、コピーの独立性と文字列の全バイト比較 |
| 5.2 | 具体型の浮動小数比較、NaN・正負のゼロ・無限大の実行結果 |
| 5.3 | `ValueCandidate::Comparison` と評価計画、順序・回数・左辺からの早期返却・trap |
| 5.4 | `CallTarget::Direct` と `KeepSet::compute`、生成Cの直接呼び出し |
| 6.1 | 開始版 `61b590a` との終了コード・stderr・生成Cのバイト比較 |
| 6.2 | 言語仕様の汎用関数節、汎用関数ガイド、トレイトガイド |
| 6.3 | 既存の文書検査ハーネス、固定終了値と診断件数・位置・理由 |

## File Structure Plan

| ファイル | 区分 | 責務 |
|---|---|---|
| `src/ast.rs`、`src/parser/generic_types.rs`、`src/parser/traits.rs`、`src/trait_paths.rs` | 流用 | 既存の境界宣言・式パス・enum構文 |
| `src/semantic/traits.rs`、`src/semantic.rs` | 変更 | 解決済みの境界、利用者トレイト表との接続、混合境界の先頭違反判定 |
| `src/semantic/typing.rs` | 変更 | 宣言時の呼び出し・比較検査 |
| `src/semantic/bodies.rs`、`src/types.rs` | 流用 | `BodyTable` と `BodyAnalysis` の本体別の式の型 |
| `src/semantic/references.rs` | 流用 | `ReferenceTable` による参照仮引数の識別 |
| `src/semantic/moves.rs`、`src/semantic/moves/flow.rs` | 変更 | コピー保証の伝播と比較オペランドの読み取りモード |
| `src/semantic/generic_types/globals.rs`、`src/semantic/generic_types/instances/validation.rs` | 変更 | 宣言本体へのコピー保証の受け渡し、具体型の妥当性検査の再利用 |
| `src/semantic/generic_types/instances.rs`、`src/semantic/generic_types/instances/provenance.rs` | 流用 | `resolve_source` の型引数解決と `TypeProvenance` の既存の診断位置・所有者 |
| `src/semantic/generic_types/functions.rs`、`src/semantic/generic_types/functions/worklist.rs`、`src/semantic/generic_types/uses.rs` | 変更 | 型引数の収集・置換と境界検査、登録前のゲート、既存の具体化文脈 |
| `src/semantic/generic_types.rs`、`src/semantic/patterns.rs`、`src/semantic/tagged_unions.rs`、`src/semantic/closure_typing.rs` | 流用 | 型の制約、matchと捕捉の検査 |
| `src/semantic/evaluation.rs`、`src/validated.rs`、`src/reachability.rs`、`src/codegen.rs`、`src/codegen/strings.rs` | 流用 | 具体型の評価計画、直接呼び出し、到達可能性、C生成 |
| `src/codegen/sequencing.rs`、`src/codegen/propagation.rs` | 流用 | 比較の順序付き評価と `?` の伝播 |
| `tests/builtin_bounds.rs` | 新設 | コンパイラ入口の受理・診断・直接呼び出しの検査 |
| `tests/builtin_bounds/compat.py`、`tests/builtin_bounds/compat/inventory.json`、同ディレクトリの `.cyt` | 新設 | 開始版との互換比較と固定入力 |
| `tests/builtin_bounds/matrix.ps1`、`tests/builtin_bounds/matrix/` | 新設 | Cの32構成の実行と入力に基づく固定期待値 |
| `tests/traits/compat.py`、`tests/traits.rs`、`tests/match_patterns/compat.py`、`tests/method_syntax/compat.py`、`tests/method_syntax/matrix.ps1`、`tests/test_support/CargoArtifact.psm1`、`tests/test_support/CapturedCommand.psm1` | 手本・流用 | 互換観測と行列の手順、E2Eの警告フラグ、コンパイラ取得と実行ログ |
| `docs/LANGUAGE_SPEC.md`、`docs/GENERIC_FUNCTIONS.md`、`docs/TRAITS.md`、`tests/generic_functions/examples.json`、`tests/traits/docs.py` | 変更 | 言語契約と実行例、掲載例の終了値と診断位置 |
| `tests/generic_types/docs.py`、`tests/run_compact.ps1` | 流用 | 汎用関数の文書検査、標準検証セット |

## Error Handling

| 条件 | 診断と打ち切り |
|---|---|
| 非公開・未解決の利用者定義トレイト | 既存の名前と位置を使う。見つかった同名トレイトの可視性違反は境界の位置に出す。 |
| 同じ解決済み境界の再記述、または組み込み境界への `impl` | 再記述した境界、または `impl` の名前に1件。後者の理由は組み込み境界を明示実装できないこと。 |
| 本体で必要な保証が不足 | 比較は許されないオペランドまたは型不一致の位置、読み取り・所有権違反は既存の操作位置を指す。 |
| 直接転送の不足 | 4.2の対象では不足した型引数ごとに1件。その型仮引数が満たさない最初の境界を示す。呼び出し元・先に組み込み境界がなければ6.1の診断に従う。 |
| 型形成またはサイズの違反 | 4.3の対象では既存の型・サイズ診断を使い、無効な引数だけを境界検査から除外する。他の妥当な引数は検査する。 |
| 妥当な具体型の境界違反 | 4.3の対象では呼び出しに1件。型仮引数順・記述順で最初の具体型と境界を示す。利用者定義トレイトは従来の `` `X` does not implement `Score` `` を使い、組み込み境界は `` `X` does not satisfy built-in bound `Copy` `` とする。具体化中は `in f::<X>, requested at …` を既存の経路で付ける。 |
| 呼び出し元・先に組み込み境界がない呼び出し | 6.1に従い従来の型・境界診断と順序を維持する。 |
| 異なる型引数列への再入 | 違反する辺の呼び出しを指し、`Worklist::reentry_diagnostics` の静的な呼び出し経路を示す。 |

## Testing Strategy

- **名前と型の分類。** 3名をそれぞれ組み込み、同名の自モジュールのトレイト、型、importの名前として使う。可視性違反、`module.Copy`、重複と `Eq + Ord`、組み込みへの `impl` と同名ユーザートレイトへの `impl` を確認する。`enum Copy<T> { Make(T) }` のコンストラクタを実行する。8整数型、`f32`・`f64`、`bool`・`str`、各集約型、同じ型引数を持つ `Tag<Owned>` と `Box<Owned>` を分類する。参照・スライス・関数型・`Unit`・move要素の配列とタプルは境界より前の型診断を検査する。
- **未使用の宣言と評価。** `T: Copy` の配列全体・要素・参照先・フィールド、観察match、`defer` と `return`、参照2種と呼び出し2形式の `Copy + Score` を検査する。対応する保証なしの版、`defer` で保護した外側の `#[move]` 型の値の取り出し、`T` 自体のmatch、`T: Copy` のスライス・捕捉・クロージャ署名は拒否を固定する。`T: Eq` で `x == x` を受理し、比較での参照先・要素・フィールドの値読み取りと `id::<T>(x) == x` を拒否する。異なる型仮引数同士の比較や `T` の算術も拒否する。同梱 `std` をimportし、`Ord` 単独での `checked_add(x, x)` の引数位置での拒否と、具体整数での既存の直接呼び出しを確認する。
- **型引数の検査時点。** `leaf::<T, bool>()` を未使用本体に置き、前者は転送不足、後者は閉じた型の不足を同時に検査する。複数の直接転送、両順序の `Copy + Score`、複数の具体型引数で最初の診断を固定する。`leaf::<Box<T>>()` と `leaf::<[T; N]>()` では置換後に成功する型、境界に違反する型、形成に失敗する型を分ける。`Ord`→`Eq`、逆方向、同じ綴りの利用者定義トレイトへの転送を検査する。具体化の要求位置、同一キーの再帰と、トレイトパス・メソッドを経由する別キーへの再入経路を固定する。
- **無効な型引数と後続の境界違反。** 未使用本体から `leaf::<[i64; 1152921504606846976]>()` を `leaf<U: Eq>()` に渡すときは、`i64::MAX` を超えるオブジェクトサイズの診断1件を期待する。第2仮引数に `Ord` を要求して `bool` も渡す版では、同じサイズ診断と `bool` の境界診断を各1件期待する。具体化では `leaf::<[T; 1152921504606846976]>()` に `T = i64` を代入する版でサイズ診断1件を確認する。第2引数に `[T; 1]` を加えて `Ord` を要求する版では、置換後に妥当な第2引数に対してのみ境界診断を追加する。開始版の `Score` 不足とmove要素違反の組は互換入力として件数・位置・順序を固定する。
- **互換。** `tests/traits/compat.py` を手本に、開始版を `61b590ae6ca40a9a3d5b04c12a0affe8f99c8c06` に固定し、独立したビルド出力から開始版・現行版の `cytlusc` を取得する。開始版の既存入力一覧にトレイト・メソッドの入力と同名トレイト、同名enumコンストラクタ、識別子、旧診断、具体型直書きの比較を加える。ファイルと補助モジュールをハッシュつきで固定し、共通の入力パスで両版をhosted/freestandingで動かす。`tests/match_patterns/compat.py` の `stage_inputs`、`baseline`、`run_compiler`、`assert_compatible` と負対照を流用し、終了コード・stderr・生成Cをバイト比較する。1.2と1.6の例外は専用の固定入力を用意し、各版の期待結果を指定する。開始版で観測した件数・理由・位置と新仕様の期待結果を確認し、一般の比較対象から例外を一括除外する仕組みは設けない。入力、実行ファイル、実行条件、観測値をログに保存し、生成Cの1バイト変更、入力欠落、入力ハッシュ違反に加え、拒否入力のstderrの1バイト変更で比較が失敗することを確かめる。退避した元のstderrに復元すると比較が通ることも確認する。
- **実行行列。** `tests/method_syntax/matrix.ps1` と同じく GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestandingで、ケースごとに32構成の警告ゼロと終了値を検査する。freestandingは `-ffreestanding -fno-builtin` でオブジェクトを作り、既存のテスト用trapハンドラをリンクする。`select` の終了値42、配列と集約のコピー後の独立性、可変参照先の置換、観察match、`defer` の脱出時評価、トレイト呼び出しを含める。比較は同じ長さで末尾のバイトが異なる `str`、長さが異なる `str`、全バイトが一致する `str`、`bool`、数値を使う。両浮動小数点幅でNaN・正負のゼロ・無限大を確認する。副作用の記録で左→右の各1回を確認し、左辺の `?` による早期返却と実行時の添字範囲外によるtrapの両方で、右辺の副作用が起きないことを確認する。trapではテスト用ハンドラの終了値43と副作用の記録を照合する。各期待値はCytlusの入力から定め、同じ具体型で直接書いた対照も実行する。生成Cは対象の実装関数を直接呼ぶ箇所を検査し、境界のための関数ポインタ、ディスパッチ表、実行時の型判定がないことを確かめる。
- **文書。** `LANGUAGE_SPEC.md` の汎用関数節で比較と境界の規則を更新し、実行可能なプログラムはガイドに掲載してリンクする。`GENERIC_FUNCTIONS.md` の受理・拒否例を `tests/generic_functions/examples.json` に登録し、`python tests/generic_types/docs.py --generic-functions` で `check_runtime` / `check_rejection` を通す。`TRAITS.md` の例は `python tests/traits/docs.py` で両profileを検査する。既存のトレイト用チェッカーは理由の行だけを比較するため、新規の拒否例にファイル・行・列の期待値を加え、同じチェッカーで件数と位置も照合する。既存の汎用関数specの承認済み要件・検証表は既存チェッカーのまま参照する。混合境界、`Copy`・`Eq`・`Ord` それぞれの拒否を掲載例に含める。
- **標準検証。** 互換比較、機能の実行行列、文書検査を実行し、`pwsh -NoProfile -File tests/run_compact.ps1` で既存の検証を通す。
