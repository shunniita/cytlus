# Design Document: arithmetic-bounds

## Overview

汎用関数の型仮引数に、組み込み境界 `Add`、`Sub`、`Mul`、`Div`、`Rem`、`Neg` を指定できるようにする。宣言時に境界と演算子の対応、オペランドの型、所有権を検査する。具体化後は既存の数値型の演算計画を使い、評価順序を確定してCを生成する。

開始版は `0ef51c8f2b240a118cbd718d808b0d52c53fa862`。以下で「現行」と記す箇所は、この版のソースまたは[調査記録](research.md)で確認した挙動を指す。

## Architecture

```mermaid
flowchart LR
    AST[既存の算術式と境界構文] --> Bounds[名前解決と境界表]
    AST --> Decl[汎用本体の宣言時検査]
    Bounds --> Decl
    Decl --> Flow[所有権と参照の検査]
    Decl --> Worklist[型引数の置換と具体化]
    Bounds --> Worklist
    Worklist --> Typed[具体型での本体検査]
    Decl -->|宣言時に受理した演算の位置| Typed
    Typed --> Plans[数値演算と評価の計画]
    Flow --> Validated[検証済み本体]
    Plans --> Validated
    Validated --> C[到達可能な本体のC生成]
```

## Boundary Commitments

- 本仕様は、6つの境界名の解決、具体型による充足、型仮引数の値を使う算術と複合代入、算術オペランドの所有権を扱う。演算子の構文と優先順位、具体型の算術の型検査、既存のcopy/moveと参照の規則を引き継ぐ。
- 型引数の検査時点と診断件数は4.1〜4.4に従う。呼び出し元・先の双方に解決済みの組み込み境界がない呼び出しには6.1の従来の検査を適用する。
- 具体化後は型、演算、評価順、停止経路を確定した本体をC生成へ渡す。6.1の入力は開始版と生成Cおよび診断をバイト比較する。新しい算術の実行では、5.4・5.5の順序をソースで表した具体型版と、結果、副作用とその順序、停止・早期返却の条件と位置を比較する。

## Out of Boundary

- `wrapping_*`、`checked_*`、`saturating_*`、ビット演算、シフト、型変換を型仮引数に対して拡張すること。型仮引数を型とするリテラルや、数値型どうしの暗黙変換。
- 利用者による組み込み境界の実装、利用者定義型の演算子オーバーロード、動的ディスパッチ、算術境界によるメソッドや関連関数の追加。

## Allowed Dependencies

- 構文は既存の `TraitRef`、`Expression::Prefix`、`Expression::Infix`、`Expression::CompoundAssign` を使う。名前と境界は `ResolvedGlobals`、`TraitTable` と `Bound`、所有権は `MoveKinds`、`ReferenceTable` と既存のフロー検査を使う。
- 具体化は `FunctionSizeLimits` と `Worklist`、生成は既存の算術・評価計画、`ValidatedProgram`、`KeepSet`、`NameRegistry` を使う。検証はリポジトリのCargo、Python、PowerShell、GCC、Clangの既存の入口を使う。

## Revalidation Triggers

- 境界の解決順、可視性、`Bound` の同一性、実装ヘッダー、式の候補収集を変更した場合は1.1〜1.7、4.1〜4.2、6.1を再検証する。
- 型の形成、サイズ、`Copy` 判定、型引数の状態、具体化の登録または診断順を変更した場合は2.1〜2.4、3.5〜3.9、4.1〜4.5、6.1を再検証する。
- 宣言時・具体化後の型検査、場所やオペランドの走査、`?`、`defer`、算術ヘルパー、C一時変数の登録を変更した場合は3.1〜3.10、5.1〜5.5、6.1を再検証する。掲載例と診断表示を更新した場合は6.2〜6.3を再検証する。

## Components

### 境界の構文と名前解決

- 現行の `parse_trait_ref` と型仮引数の境界リストで6名を識別子として読む。`BuiltinBound` に6種を追加し、`Bound::Builtin` と `Bound::Trait(TraitId)` を区別する。新しい予約語やASTの型は不要である。 [境界リスト](../../../src/parser/generic_types.rs)・[境界の解決と実装](../../../src/semantic/traits.rs)
- `unshadowed_builtin_bound` の非修飾名に6名を追加する。宣言モジュールに同名トレイトがあれば可視性を含む既存のトレイト解決を使う。型・関数・定数・importの同名宣言はこのトレイトの検索条件に含めない。修飾名には既存のトレイト解決だけを使う。解決済み境界は記述順に保持し、既存の重複検査で2つ目の境界名を指す。
- `resolve_impls` は同じ判定で組み込み境界への明示実装を拒否し、`NAME` を指す。同名の利用者定義トレイトの `impl` は従来どおり登録する。トレイトパスの書き換え、メソッド、関連関数、列挙子は既存の候補表を使う。算術境界に対応するトレイト宣言や関数をそこへ登録しない。 [式のトレイトパス](../../../src/trait_paths.rs)・[宣言と呼び出しの型検査](../../../src/semantic/typing.rs)

### 具体型の充足判定

`BuiltinBound::accepts_concrete` に6種の判定を加える。型として使用可能かは前段の `TypeArgumentState` が決める。判定は既存の `ResolvedType` の数値型分類と、具体型に対する算術演算子の受理条件を共有する。

| 境界 | 演算子 | 具体型 |
|---|---|---|
| `Add`、`Sub`、`Mul`、`Div` | 二項 `+`、`-`、`*`、`/` と対応する複合代入 | `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`、`f32`、`f64` |
| `Rem` | `%`、`%=` | 上の固定幅整数8型 |
| `Neg` | 単項 `-` | 符号付き固定幅整数4型、`f32`、`f64` |

`Bound::is_guaranteed_by` は算術境界の転送に境界の同一性を使う。`Ord` による `Eq` の保証と、`Copy` の所有権判定は既存の規則に従う。具体型が自動充足する事実は、型仮引数の宣言時に `Copy` を保証しない。 [数値型の分類](../../../src/types.rs)・[組み込み境界の具体型判定](../../../src/semantic/typing.rs)・[move型の分類](../../../src/semantic/moves.rs)

### 汎用本体の算術と複合代入

- `check_function_bodies_with_constants` は未具体化の汎用本体も検査する。`type_infix`、`type_prefix` の単項 `-`、`type_compound_assign` でオペランドを型付けし、対応する演算で型が `ResolvedType::OpaqueParameter` の場合に境界を検査する。型の同一性には宣言IDと仮引数の位置を使う。二項と複合代入では左右の型が同じ `T` であること、単項では `T: Neg` を確認する。結果型は算術式では `T`、複合代入では `Unit` とする。
- 対応する `Bound::Builtin` を持つ不透明型がオペランドに現れた演算だけを新しい型付けに入れる。該当するオペランドがなければ `BinaryKind::accepts`、単項 `-` の数値型判定、既存の複合代入の検査で診断する。無境界、`Copy` のみ、利用者定義 `Add` のみの `T` に対する `x + x` では、開始版と同じく左右の `x` にそれぞれ `` `+` does not accept `T` `` を出す。
- リテラルの保留解決に `T` を数値型として渡さない。`x + 1`、`x += 1`、異なる型仮引数どうしを宣言時に拒否する。新しい型付けに入った演算の不一致は演算子を指す。`Box<T>` の `i32` フィールドへの演算は、フィールドの具体型による既存の型付けを通る。
- 複合代入の場所は `assignment_place` と `check_place_update` で検査する。式文とC形式 `for` の初期化節・更新節では既存の `Expectation::Statement` を使う。値の位置は従来の `Unit` の規則で拒否する。
- 宣言時に受理した算術の式全体の `Span` と演算の種類を、その時点の `BodyId` の `BodyAnalysis` に記録する。所有権検査は同じ本体の記録を引く。`BodyTable::declarations` で保持する宣言本体は `BodyId::Function(BodyOwner::Declaration(declaration))`、リテラルは `BodyId::Literal { owner: BodyOwner::Declaration(declaration), site }` で引く。リテラルの `site` はリテラル式全体の位置とする。
- `Worklist` は `InstanceKey::declaration` と採番済みの具体化 `FunctionId` を本体の再検査に渡す。再検査の `BodyId` は `BodyOwner::Concrete(instance_id)` を使い、その `BodyId` の所有者を宣言所有者に置き換えて元の記録を引く。リテラルは入れ子も `site` を保ったまま対応付け、`BodyTable` の親子関係に従う。具体化本体へ渡すのは対応する演算の位置と種類であり、型と評価計画は本体ごとに具体型で作り直す。同じ関数およびリテラルの同じ演算位置を `i32` と `f64` で具体化し、各 `BodyId` で整数計画と浮動小数点計画を引き、型の異なる退避要求と生成Cを照合する。 [本体の識別](../../../src/semantic/bodies.rs)・[宣言時検査](../../../src/semantic/generic_types/functions.rs)・[演算の型付け](../../../src/semantic/typing.rs)・[C形式のfor](../../../src/semantic.rs)

### オペランドの読み取り・move・defer

- `moves/flow.rs` の不透明型の比較には、所有束縛を `UseMode::PlaceRead` で評価する既存経路がある。算術も宣言時に受理した演算について、直接の所有ローカルと値仮引数に同じモードを使う。参照仮引数の識別子と要素・フィールドからの値読み出しは既存の値使用として検査し、`Copy` のない `T` は拒否する。モードは直接のオペランドに適用する。呼び出しの実引数、添字式など子の式の値使用は通常の規則で検査する。
- 複合代入は旧値の読み取りで場所の利用可能性を確認し、右辺にも同じオペランド規則を使う。右辺を検査した後、ローカル全体への正常な格納の経路で既存の `Availability::Available` へ戻す。`x += id::<T>(x)` では旧値を読み、`id` への値渡しで `x` を消費し、格納が完了した経路で `x` を利用できる。右辺の途中で早期返却する経路には格納の状態を反映しない。参照先・要素・フィールドへの格納は `Copy` と既存の場所の検査を要求する。投影の根全体には再初期化を適用しない。
- 同じオペランドモードをフロー検査と `expression_uses` に適用し、`register_defer` に演算で参照する外側の束縛を渡す。`defer` が読む所有値を登録後に移動しようとした場合は既存の保護の診断を出す。参照の重なりは `ReferenceTable` の完全式の検査を通し、旧値の退避を理由に重なりを許さない。 [所有権とdefer](../../../src/semantic/moves/flow.rs)・[参照と場所](../../../src/semantic/references.rs)

### 型引数の検査と具体化

`checks_builtin_call_bounds` は、呼び出し元または先の解決済み境界に組み込み境界がある場合に成立する。この判定で既存の2経路を選び、算術境界にも同じ処理を使う。適用時は引数ごとに次のように検査する。 [適用条件](../../../src/semantic/traits.rs)・[宣言時の境界検査](../../../src/semantic/typing.rs)・[型引数の状態](../../../src/semantic/generic_types/functions/sizes.rs)

| 型引数 | 宣言時 | 外側の関数の具体化後 |
|---|---|---|
| 裸の型仮引数 `T` | `check_forwarded_bounds` が各引数を記述順に検査し、失敗した引数ごとに最初の不足境界をその引数に1件報告する | 転送が成功した場合は既存の具体化経路へ進む。宣言時に不足した保証は繰り返し報告しない |
| 閉じた型 `bool`、`Box<i32>` など | 型形成・サイズを検査し、有効な引数だけを `first_missing_bound` で引数順・境界順に調べる。転送の失敗があっても検査し、その呼び出しについて最初の境界違反を1件報告する | 宣言時の違反は繰り返し報告しない |
| 置換待ちの `Box<T>`、`[T; N]` など | 置換後に判定できるものを引数ごとに `Deferred` として扱う | 具体型の形成とサイズを検査し、有効な引数の最初の境界違反を呼び出し位置に1件報告する |

- 宣言時に同じ呼び出しの別引数が失敗した場合も、閉じた型の検査を実行し、置換待ちの複合型の位置を `GenericCallTarget::deferred_after_error` に残す。外側の関数にインスタンスがあれば `prepare_call` がその位置の境界を検査する。`GenericCall::can_instantiate` は宣言時に拒否した呼び出し、無効な引数、境界違反のある呼び出しについて、呼び出し先の登録を止める。
- `type_call` で型引数検査に失敗し、呼び出し元または先の解決済み境界に組み込み算術境界があるときは、外側の署名を使わずに各実引数内の独立した呼び出しを検査する。具体化した呼び出し元の境界は `InstanceKey::declaration` の宣言から引く。実引数をソース順にたどり、内側の呼び出しは自身の型引数と呼び出し元の境界で既存の検査を通す。外側の型が必要なリテラルや参照は、その型の確定や一致検査を行わず、子式の検査に進む。ラッパー式や関数リテラルを経由する場合も、既存のスコープと本体IDを使う。外側は `Poisoned` を返し、正常な呼び出し先や評価計画を記録しない。`deferred_after_error` は置換後の独立した検査に使う。内側の呼び出しの記録は各呼び出しの位置で保持するため、外側からの辺を張れなくても、具体化した本体で置換待ちの型引数を検査できる。算術境界が関与しない既存呼び出しの失敗経路には従来の早期リターンを使う。
- 次の未使用本体を `main.cyt` に置く。診断はソース位置順に2件とし、4行19列の型引数 `T` に `` type parameter `T` is missing built-in bound `Add` ``、4行22列からの呼び出し `make::<bool>()` 全体に `` `bool` does not satisfy built-in bound `Mul` `` を出す。両呼び出しの具体化は0件とする。`g::<i32>()` から要求しても宣言時の2件は増やさず、内側に置換待ちの別ケースを置いたときは該当する不足だけを要求元付きで報告する。

  ```cytlus
  fn take<V: Add>(x: i32) -> i32 { return x; }
  fn make<U: Mul>() -> i32 { return 0; }
  fn g<T>() -> i32 {
      return take::<T>(make::<bool>());
  }
  fn main() -> i32 { return 0; }
  ```

- たとえば `leaf<A: Add + Neg, B: Sub, C: Mul + Div, D: Add>()` に未拘束の `T, U` を持つ `outer<T, U>` から `leaf::<T, U, bool, [T; 1]>()` と渡す。宣言時は直接転送の `Add` と `Sub` の不足を各1件、閉じた `bool` の `Mul` 不足を1件報告する。`outer::<i32, i32>()` が要求された場合は `[i32; 1]` の `Add` 不足も要求元付きで1件報告する。これらの選択順とCLIの出力順は別であり、出力は既存のソース位置順に従う。
- 呼び出し先が `Score` だけを要求しても、呼び出し元 `outer<T, V: Copy>` から `leaf::<[T; 1]>()` を呼べば4.3の経路を使う。`T` がmove型なら型形成で拒否し、その引数には `Score` 不足を重ねない。両側に組み込み境界がない呼び出しは既存の検査順を使う。
- 置換は `Worklist` の既存の宣言ID・型引数によるキーと再入検査を使う。同一型引数の再入と、異なる型引数による禁止された再入は既存の判定に従う。宣言時と具体化後の診断を集約してから、診断がない場合に `InstanceAnalysis::into_codegen` を呼ぶ。 [具体化前の呼び出し準備](../../../src/semantic/generic_types/uses.rs)・[Worklist](../../../src/semantic/generic_types/functions/worklist.rs)・[CLIから呼ばれる検証経路](../../../src/validated.rs)

### 具体化後の評価計画とC生成

- 具体化した本体を再検査し、整数では `ArithmeticPlan`、浮動小数点の二項と複合代入では `FloatPlan` を既存の型付けから得る。符号付き整数の単項 `-` は `CheckedOp::Neg` で検査し、浮動小数点の単項 `-` は既存の出力を使う。C生成は `ValidatedProgram` の具体型の演算計画を使い、境界のための実行時型検査・間接呼び出し・テーブルを生成しない。 [数値型付け](../../../src/semantic/typing.rs)・[整数ヘルパー](../../../src/codegen/arithmetic.rs)・[浮動小数点ヘルパー](../../../src/codegen/floats.rs)
- 整数の二項と浮動小数点の除算は既存の左オペランド退避を使う。宣言時に受理した位置から具体化した浮動小数点の二項 `+`・`-`・`*` は、通常の評価計画で、左右の順序付け要否にかかわらず `ValueCandidate::FloatArithmetic` の左オペランドを具体型の `OrderedValues` に1件退避する。Cでは退避代入を右の評価より前に出し、ヘルパーに左の一時変数と右の値を渡す。既存の順序付けは退避が必要と分類したオペランドを複数見つけたときに使うため、`x + rhs()` の `x` の読み取りはこの追加の退避で先に確定する。単項は既存の方法でオペランドを1回評価する。
- 宣言時に受理した位置から具体化した複合代入は、通常の評価計画で場所を一度確定し、旧値を一度退避する。投影では既存の場所アンカーを再利用し、最終アドレスを一度確保して旧値の読み出しと格納に共用する。整数と浮動小数点の `/=` が持つ旧値退避は再利用する。浮動小数点の `+=`・`-=`・`*=` は、右辺の順序付け要否にかかわらず旧値を退避する。現行の具体型版ではこの3演算の旧値と右辺がC関数引数に直接渡ることがある。
- 通常経路で追加する一時変数は評価計画が `EvaluationTempRequest` を作る。場所のアドレスは `PlacePointer`、旧値は `Value` とし、複合代入全体の位置と用途で `TempKey` を区別する。`NameRegistry` は具体化本体の要求から宣言と名前を割り当て、`render_compound_assignment` は同じ計画のキーで名前を引く。計画の検証で退避の型・件数、場所と旧値の対応を確認する。生成Cでは、場所の計算と境界検査、旧値の退避、右辺、算術ヘルパー、同じ場所への格納の順に対応する式を照合する。二項では識別子を左、呼び出しを右に持つ例で、各 `+`・`-`・`*` の左退避が右より前に出ることを照合する。 [評価順の決定](../../../src/semantic/evaluation.rs)・[Cの一時変数](../../../src/cnames.rs)・[複合代入の描画](../../../src/codegen/sequencing.rs)
- `?` や値の `if` などで展開する部分式は既存の伝播評価計画で描画する。二項の左・右の計画と複合代入のアドレス・旧値の退避を使い、その部分式に通常経路の退避を重ねない。早期返却時は未実行の評価・演算・格納を飛ばし、スコープの内側から既存の実行条件と逆登録順で後始末する。算術を含む遅延本体は `render_defer` から実行する。算術または添字のtrapは既存の停止経路へ進み、未実行の後始末を開始しない。hostedでは `abort()`、freestandingでは `cytlus_trap_handler` を呼ぶ。 [伝播の評価計画](../../../src/semantic/evaluation/propagation.rs)・[C生成時の伝播](../../../src/codegen/propagation.rs)・[deferの描画](../../../src/codegen.rs)・[停止経路](../../../src/codegen/runtime.rs)
- 具体型を直接書いた演算は現行の描画経路を使う。5.1の参照例は、例えば浮動小数点の `x + rhs()` に対し `let left = x; let right = rhs(); return left + right;` と書く。複合代入に対しては添字の値と旧値を先に束縛し、右辺と演算の後で同じ添字の要素に格納する。早期返却・停止の例でも各評価を分け、実行結果と観測順を汎用版と個別に照合する。具体型の参照例で添字を再利用するときは、副作用付き添字は一度だけ評価し、書き戻しまで同じ配列と有効な添字を使う。動的境界検査の生成回数は汎用版のCで別に検査する。
- 静的な整数ゼロ除数は `report_constant_zero_divisor` と `eval_integer_const` の既存判定を使う。括弧と単項負号付きの整数リテラルを含む。通常の実行時式 `1 - 1` のように、計算するとゼロになる式はこの静的検査の対象外である。浮動小数点の正負ゼロによる除算はリテラルでも実行時に停止する。 [ゼロ除数の型検査](../../../src/semantic/typing.rs)・[既存の実行記録](research.md#実行結果と評価順序)

## Requirements Traceability

| 要件 | 実現する箇所と検証 |
|---|---|
| 1.1, 1.5 | 既存の境界構文と `BuiltinBound`。単独・混合境界、同名の通常宣言を検査する |
| 1.2, 1.3 | `unshadowed_builtin_bound` とトレイトの可視性。非修飾・修飾・同名宣言を区別する |
| 1.4, 1.6 | `resolve_function_bounds` の重複検査と `resolve_impls`。診断件数とspanを検査する |
| 1.7 | 式の候補表、トレイトパス、メソッド、関連関数、列挙子の回帰検査 |
| 2.1, 2.2, 2.3 | `BuiltinBound::accepts_concrete`。整数・浮動小数点・非対応型に対する受理表 |
| 2.4 | `FunctionSizeLimits::argument_state` と妥当な引数への境界検査。形成・サイズ違反を境界診断より優先する |
| 3.1, 3.2, 3.3, 3.4 | 宣言時の本体検査と `type_infix`・`type_prefix`・`type_compound_assign`。未使用本体と混在型を検査する |
| 3.5, 3.6, 3.7 | `UseMode`、`MoveKinds`、`expression_uses`、`register_defer`。読み取り、投影、値渡しと移動保護 |
| 3.8, 3.9 | `Expectation::Statement`、場所・参照・moveの検査。複合代入の位置、旧値、右辺、正常格納後の状態 |
| 3.10 | 既存のビット演算、シフト、変換、明示的整数演算の型検査 |
| 4.1, 4.2 | `checks_builtin_call_bounds`、`check_forwarded_bounds`、`Bound::is_guaranteed_by`。引数ごとの不足境界 |
| 4.3, 4.4 | `TypeArgumentState`、`first_missing_bound`、`deferred_after_error` と実引数内の独立した呼び出し。検査時点ごとの診断数、位置、順序、要求元 |
| 4.5 | `Worklist`、既存のキーと再入検査。失敗した呼び出し先の登録抑止 |
| 5.1 | 具体型の演算計画、直接のC出力、評価を明示した具体型版との実行行列 |
| 5.2, 5.3 | 静的ゼロ除数判定、整数・浮動小数点のヘルパーと両プロファイルの停止検査 |
| 5.4, 5.5 | 値と場所の評価計画、旧値退避、伝播と `defer`。順序、回数、格納の有無を観測する |
| 6.1 | 従来の型引数検査、開始版に対するバイト比較と許可された差分の固定期待値 |
| 6.2, 6.3 | 3つの利用者向け文書、ゼロ除数のsteering記述、`tests/traits/docs.py`。終了値と拒否の件数・位置・理由を照合する |

## File Structure Plan

| ファイル | 変更 | 責務 |
|---|---|---|
| `src/semantic/traits.rs`、`src/semantic/typing.rs` | 変更 | 境界の登録・識別・具体型判定、算術の宣言時の型付け、具体化後の演算計画 |
| `src/semantic.rs`、`src/types.rs`、`src/semantic/bodies.rs`、`src/semantic/generic_types/functions/worklist.rs` | 変更 | 本体単位の型検査結果、宣言の `BodyId` と具体化した本体・リテラルの対応、具体化後の検査 |
| `src/semantic/moves/flow.rs` | 変更 | オペランドの読み取りモード、複合代入後の利用可能性、遅延本体の束縛の使用 |
| `src/semantic/evaluation.rs`、`src/cnames.rs`、`src/codegen/sequencing.rs` | 変更 | 具体化した二項と複合代入の評価計画、退避の要求・命名・描画 |
| `src/parser.rs`、`src/parser/generic_types.rs`、`src/parser/traits.rs`、`src/trait_paths.rs`、`src/semantic/associated_paths.rs` | 流用・検証 | 既存の名前、式、境界構文、列挙子・関連関数を含む式の候補 |
| `src/semantic/moves.rs`、`src/semantic/references.rs`、`src/semantic/closure_typing.rs` | 流用・検証 | `Copy` とmove型、場所と参照の重なり、関数リテラルの本体と所有者 |
| `src/semantic/generic_types/functions.rs`、`src/semantic/generic_types/functions/sizes.rs`、`src/semantic/generic_types/uses.rs` | 流用・検証 | 宣言時の本体検査、型引数の妥当性、置換後に検査する位置、具体化登録の条件 |
| `src/lib.rs`、`src/validated.rs` | 接続・検証 | 単一入力とモジュール・CLIの通常入口、検証済み本体、段階実装のテスト入口 |
| `src/reachability.rs`、`src/codegen.rs`、`src/codegen/arithmetic.rs`、`src/codegen/floats.rs`、`src/codegen/runtime.rs` | 流用・検証 | 到達可能性、演算、停止、遅延処理 |
| `src/semantic/evaluation/propagation.rs`、`src/codegen/propagation.rs` | 流用・検証 | 早期返却時の場所と旧値の退避、格納前の分岐と既存の後始末 |
| `tests/arithmetic_bounds.rs` | 新設 | 通常のコンパイル入口で受理表、所有権、具体化と診断を検査 |
| `tests/arithmetic_bounds/compat.py`、`tests/arithmetic_bounds/compat/inventory.json`、`tests/arithmetic_bounds/compat/expectations.json`、`tests/arithmetic_bounds/compat/README.md`、`tests/arithmetic_bounds/compat/cases/` | 新設 | 開始版と現行版の比較、凍結入力、版別期待値、実行方法 |
| `tests/arithmetic_bounds/matrix.ps1`、`tests/arithmetic_bounds/matrix/inventory.json`、`tests/arithmetic_bounds/matrix/expectations.json`、`tests/arithmetic_bounds/matrix/order_driver.c`、`tests/arithmetic_bounds/matrix/float_values_driver.c`、`tests/arithmetic_bounds/matrix/*.cyt` | 新設 | 構成別の実行、固定期待値、汎用版と具体型版、浮動小数点の分類・副作用・停止の観測 |
| `tests/method_syntax/compat.py`、`tests/match_patterns/compat.py`、`tests/builtin_bounds/matrix.ps1`、`tests/builtin_bounds/matrix/order_driver.c`、`tests/float/numeric_harness.c`、`tests/traits.rs` | 流用 | 互換比較部品、行列と警告フラグの手本、浮動小数点とhostedの停止を観測する方法 |
| `tests/test_support/CargoArtifact.psm1`、`tests/test_support/CapturedCommand.psm1`、`tests/traits/matrix/handler.c`、`tests/run_compact.ps1` | 流用 | コンパイラの特定、コマンドの記録、freestandingの停止観測、標準検証 |
| `docs/GENERIC_FUNCTIONS.md`、`docs/TRAITS.md`、`docs/LANGUAGE_SPEC.md`、`.kiro/steering/tech.md` | 更新 | 利用案内、型ごとの境界、規範の説明、ゼロ除数の説明 |
| `tests/traits/docs.py` | 変更 | 実行可能な掲載例の検査、実行行列と同じコンパイラの指定 |
| `.kiro/specs/arithmetic-bounds/validation.md` | 実装後に新設 | 要件ごとの観測結果と最終版の検証記録 |

最初に開始版のビルドと互換比較を確立する。次に境界の解決と具体型の判定、宣言時の算術と所有権、型引数の検査と具体化、評価計画とC生成の順に検証する。接続前の機能は内部テスト用の切り替えから対象段の入口まで通す。通常入口は、これらの処理とC生成がそろった時点で一度に有効にする。実行行列を通した同じコンパイラで掲載例を検査し、標準検証を実施する。

## Error Handling

- 算術境界名の重複は2つ目の名前、明示実装の拒否は `impl NAME for X` の `NAME` を指す。汎用本体で対応する組み込み境界がなければ、開始版の文言・位置・件数・順序で拒否する。新しい型付けに入った演算のオペランド型の不一致は演算子を指す。参照先・投影・moveの違反は該当する場所または値使用を指す。子式が型付けに失敗した場合は、その失敗に由来する算術の診断を重ねない。
- 直接転送の不足は型引数ごとに1件、妥当な具体型の境界不足は各検査時点で呼び出しにつき最大1件とする。組み込み境界には現行の `is missing built-in bound` と `does not satisfy built-in bound` を使う。置換後の診断には直近の外側のインスタンスと要求位置を `(in f::<X>, requested at …)` で付ける。型形成に失敗した引数の境界診断は出さず、独立した引数を検査する。CLIの診断は既存の `Span` による順序に従う。診断があればCを出力しない。 [診断の集約](../../../src/semantic.rs)
- 具体型の整数ゼロ除数の静的診断は既存の除数位置と文言を維持する。実行時のtrapは該当プロファイルの停止経路を使い、以降の評価や格納に進まない。

## Testing Strategy

- 型と名前。6つの境界と5つの複合代入について、固定幅整数8型、浮動小数点2型、`bool`・`str`・struct・enum・配列・タプルの可否を固定する。閉じた型として妥当かを別に確認し、型引数として使えない場合は型形成・サイズ違反を期待する。宣言モジュールの同名トレイト、修飾名と可視性、同名の型・関数・定数・import、重複、明示実装、同名の列挙子と型の関数を検査する。
- 宣言と所有権。未使用の本体で、境界の不足、異なる型仮引数、`x + 1` と `x += 1` を拒否し、`Box<T>` の具体型フィールドの算術を受理する。`x + x` とその後の `x`、`x += y; return y;`、`x += id::<T>(x); return x;`、`id::<T>(x) + x`、移動済みの左辺を試す。参照先・配列要素・フィールドの読み取りと更新で `Copy` の有無、可変性、可変参照との重なり、`for` の両節と値位置の拒否を検査する。`defer { let sum = x + x; } return x;` は `Add` だけの場合に `return x` で1件、`Add + Copy` の場合に受理を期待する。
- 具体化と診断。2つの直接転送、閉じた型、置換待ちの複合型を混在させた例で、外側が未使用の場合に宣言時3件、具体化された場合に計4件を検査する。閉じた引数が複数失敗する場合も1件とし、最初の候補が型形成またはサイズで無効な場合は次の妥当な候補を検査する。`Score` しか要求しない呼び出し先と `Copy` がある呼び出し元の例、両側に組み込み境界がない対照例、失敗した呼び出しの実引数内にある呼び出し、関数リテラル、同じ型と異なる型での再入を検査する。診断本文、span、件数、順序、要求位置と登録結果を比較する。

### 互換比較

- `git worktree add --detach target/arithmetic-bounds/start-source 0ef51c8f2b240a118cbd718d808b0d52c53fa862` で開始版を取得し、チェックアウトのHEADを照合する。`cargo build --locked --manifest-path target/arithmetic-bounds/start-source/Cargo.toml --bin cytlusc --target-dir target/arithmetic-bounds/start-build --message-format=json-render-diagnostics` でビルドする。Cargoの成果物から開始版と現行版の実行ファイルを別々に特定し、それぞれのSHA-256を記録する。比較の入口は `python -B tests/arithmetic_bounds/compat.py START_EXE CURRENT_EXE LOG_ROOT RUN_DIR --negative-controls` とし、`RUN_DIR` は毎回未作成のパスを渡す。
- `compat/inventory.json` に入口、支援ファイル、入力のSHA-256、両プロファイル、通常比較か版別比較かを記録する。開始コミットの `tests/match_patterns/compat/inventory.json` と `tests/method_syntax/compat/inventory.json` の入力・ハッシュを読み込む。重複は入力と支援ファイルの一致を確かめて統合する。過去の診断期待値は再利用せず、たとえば `impl Box<i32> {}` の型全体を指す拒否は開始版で採取する。
- `compat/cases/` に無境界、`Copy` のみ、利用者定義 `Add` のみで `x + x` を拒否する `reject_unbounded.cyt`、`reject_copy_only.cyt`、`reject_user_add.cyt` を置く。3件とも通常比較とし、左右の `x` に出る2件の診断を開始版で固定する。ほかに同名の列挙子・関連関数、旧組み込み境界、両側が利用者定義トレイトだけの呼び出し、旧組み込み境界だけの入れ子の失敗、具体型の整数・浮動小数点の算術と複合代入を凍結する。具体型の対照には、加減乗算の右辺が呼び出しとなる入力を含める。
- `compat/expectations.json` に1.2と1.6による差分を入力ID・プロファイルごとに根拠付きで列挙する。開始版と実装版の終了コード、標準出力・標準エラーの期待値をそれぞれ固定する。拒否は診断の全バイト列とC出力なし、受理は警告なしと生成Cのハッシュを照合する。新規受理の期待値は算術計画と生成Cの検査を通した出力から固定する。通常入口に接続するまでは差分予定の入力も開始版とバイト比較する。`compat/README.md` に実行方法、開始版の取得方法、版別期待値の切り替え条件を記す。
- `tests/match_patterns/compat.py` の入出力の採取・通常比較・保存を流用する。同じ入力バイト列と相対パスで両プロファイルの終了コード、標準出力、標準エラーを比較する。`summary.json` に開始コミット、両実行ファイル・ハーネス・入力一覧と入力のハッシュ、コマンド、観測結果を保存する。負の対照では生成Cと標準エラーを個別に1バイト変え、失敗を検知してから元の出力で成功することを確認する。

### 実行行列

`tests/arithmetic_bounds/matrix.ps1` は `-Compiler` に検証対象の `cytlusc` のパスを受け取り、`matrix/inventory.json` の各IDについて、汎用版、評価順を明示した具体型版、Cドライバーの要否と実行引数を引く。`matrix/expectations.json` にIDごとの終了値、標準出力、標準エラーを入力の意味から固定し、両版をそれぞれ照合する。

| `matrix/` の入力 | 具体型版 | ケース |
|---|---|---|
| `introduction.cyt` | `introduction_concrete.cyt` | `arithmetic-bounds-introduction`。混合境界と複合代入で42を返す |
| `integer_values.cyt` | `integer_values_concrete.cyt` | 符号付き整数の商・剰余・負号、固定幅整数8型の通常結果 |
| `float_values.cyt` | `float_values_concrete.cyt` | `f32`・`f64` の丸め、符号付きゼロ、無限大、NaN |
| `integer_traps.cyt` | `integer_traps_concrete.cyt` | 各整数型の範囲外結果、実行時のゼロ除数、`MIN / -1`・`MIN % -1` |
| `float_traps.cyt` | `float_traps_concrete.cyt` | 両方の浮動小数点型で `/` と `/=` の正負ゼロによる停止 |
| `order.cyt` | `order_concrete.cyt` | 二項・単項、場所と旧値、停止・早期返却・遅延実行の観測 |

- GCC・Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestandingの32構成を各ID・各版で実行する。警告フラグは `tests/traits.rs` の `run_c` と同じにする。freestandingの生成Cは `-ffreestanding -fno-builtin` でオブジェクトにし、`tests/traits/matrix/handler.c` とリンクする。既存の `tests/builtin_bounds/matrix.ps1` と同様に、コマンド、警告と実行結果、処理系の版、使用したコンパイラの実体とSHA-256を記録する。
- `matrix/order_driver.c` が停止系と評価順の入力で `main` を提供し、生成Cの公開入口を引数で選ぶ。hostedでは `SIGABRT` を捕捉して `_Exit(43)` で終了し、freestandingでは既存ハンドラーから43を返す。停止前の観測値は標準出力に書き、観測ごとにflushする。左、右、添字、各後始末を別の印で表し、回数と順序を固定する。
- `matrix/float_values_driver.c` は `tests/float/numeric_harness.c` に倣って、生成Cと同じ翻訳単位で通常の具体型関数を呼ぶ。型幅に合うビット列と `signbit`、NaN・無限大の分類を観測する。freestandingでもこの翻訳単位をオブジェクトにしてハンドラーとリンクする。
- 順序のケースは、正常時のオペランドと添字の評価回数、格納先の最終値、範囲外添字または左でのtrap、二項の左の `?`、複合代入の場所・右辺それぞれの `?`、算術後の格納を飛ばすtrapを含む。早期返却では遅延処理の逆登録順と旧値の保持を観測する。trapでは以後の観測と後始末の印がないことを確かめる。登録後に値を変え、遅延した算術が実行時の値を読む例も入れる。
- 静的な整数ゼロ除数は実行行列とは別に拒否テストで検査する。整数リテラルと括弧・単項 `-` 付きの入力について、除数の位置と診断1件を照合する。`1 - 1` は整数の実行時停止行に含める。境界付き算術の生成Cは、数値ヘルパーと具体化した関数への直接呼び出しを検査し、境界の実行時型検査・間接呼び出し・テーブルが生成されないことを確かめる。

### 掲載例と統合検証

- `docs/TRAITS.md` に、`arithmetic-bounds-introduction` の行列入力と終了値を `traits-example` としてそのまま掲載する。境界不足と不適格な具体型の拒否例も掲載する。`docs/GENERIC_FUNCTIONS.md` と `docs/LANGUAGE_SPEC.md` は掲載例にリンクし、適用型、名前解決、所有権、評価順、停止条件、対象外を説明する。
- `docs/LANGUAGE_SPEC.md` の `/=`・`%=` と `wrapping_div`・`wrapping_rem` の説明、および `.kiro/steering/tech.md` のゼロ除数の和文・英文を、通常の算術式では括弧と単項 `-` を含む整数ゼロリテラルが静的診断の対象となるようにそろえる。`1 - 1` は実行時に検査する例として示す。`checked_div`・`checked_rem` の `None()` は既存の説明を使う。
- `tests/traits/docs.py` にオプションの `--compiler PATH` を追加し、指定時はビルド済みの実体を使う。オプションなしでは既存どおりCargo成果物を特定する。行列と文書検査には、後続のCargoビルドで置き換わらない場所に保存した同じ実行ファイルの絶対パスを渡す。双方のログのSHA-256を照合する。拒否例の `error:` 行とファイル・行・列はその実体で採取する。両プロファイルで診断件数、位置、理由を照合し、受理例はGCC・ClangのC11で実行する。掲載コード、ID、終了値を行列の入力と期待値に照合する。
- 最終版で `pwsh -NoProfile -File tests/run_compact.ps1`、互換比較、実行行列、文書検査を通す。`.kiro/specs/arithmetic-bounds/validation.md` に、要件ごとの根拠、開始版と実装版の識別、実行ファイルのSHA-256、コマンド、環境、終了コード、ログ、観測件数と未確認範囲を記録する。
