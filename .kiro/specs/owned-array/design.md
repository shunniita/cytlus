# 可変長の所有配列の設計

## 概要

[要件](requirements.md)の対象は、コピー可能な要素型 `T` の値を連続して持ち、後から長さを変えられる所有配列である。コンパイラ同梱の `array` モジュールから、所有配列 `array.Array<T>`、型付き確保元 `array.Source<T>`、操作関数群を提供する。`Source<T>` は固定領域とヒープの両方を表す1つの型で、同じ関数をどちらでも使える。以降の名前と構文はこの設計での提案である。

```cytlus
import alloc;
import array;
import std;

fn repeat<T: Copy>(a: &mut array.Source<T>, value: T, n: i64) -> std.Result<array.Array<T>, alloc.Error> {
    let mut xs = array.create(&mut a, 0)?;
    errdefer array.free(&mut a, xs);
    for i in 0..n {
        i;
        array.push(&mut a, &mut xs, value)?;
    }
    return std.Result::<array.Array<T>, alloc.Error>::Ok(xs);
}

fn double_all(xs: &mut [i32]) {
    for i in 0..xs.len { xs[i] *= 2; }
}

fn total(a: &mut array.Source<i32>) -> std.Result<i32, alloc.Error> {
    let mut xs = repeat(&mut a, 3, 4)?;
    defer array.free(&mut a, xs);
    xs[0] = 5;
    double_all(&mut xs);
    let mut sum = 0;
    for x in xs { sum += x; }
    return std.Result::<i32, alloc.Error>::Ok(sum);
}

#[export]
fn handle() -> i32 {
    let mut a = array.fixed::<i32>(64);
    defer array.finish(a);
    return match (total(&mut a)) {
        std.Result::Ok(sum) => sum,
        std.Result::Err(_) => -1,
    };
}
```

`total` は確保元の種類を知らない。hostedでは `array.fixed::<i32>(64)` を `array.heap::<i32>()` に替えるだけでヒープ上で動く。型引数を書くのは確保元を作る1箇所だけで、以後の操作は確保元の型から推論する。

### Goals

- 要素を並べ替えたり集計したりする処理を、確保元に依存しない関数として一度だけ書けるようにする。
- 有効な要素だけを型付きで読み書きし、既存のスライス関数へコピーなしで貸す。C99の実効型規則に反するアクセスをしない。
- 固定領域だけを使うプログラムの生成Cに、ヒープ関数と確保元を見分ける分岐を残さない。

### Non-Goals

move型・タプル・Cの整数型の要素、`alloc.Allocator` ラッパーの流用、1つの固定領域の共有、ジェネリックなスライス引数、スライスの `for` 走査、途中への挿入・削除、容量の縮小、比較演算子、`match` での照合は扱わない。

## Boundary Commitments

### This Spec Owns

同梱 `array` モジュールの読み込みと由来の保持、`Source<T>`・`Array<T>` の内部表現の保護と要素型の検査、公開関数9本の仕様、固定領域の位置と要素型の組ごとの記憶域、所有配列の読み書き・借用・`for` 走査とその間の保護、要素型ごとの実行時補助、検証・互換性・文書例を扱う。

### Out of Boundary

`alloc` と `string` の契約と生成Cの変更、`Copy` の判定規則の変更、型引数に使える型の拡張、ローカルの `array.cyt` の上書き、外部Cが呼び出し後もポインターを保持した場合の検証は扱わない。

### Allowed Dependencies

Rust側は既存のモジュール解決、ジェネリック型と関数の具体化、`AllocBindings`、定数評価、型検査・参照・評価計画・移動解析、`KeepSet`、`CNames` を使う。同梱 `array` は同梱の `alloc`（`alloc.Error` だけ）と `std` を読み込む。C側はC99以降の単一翻訳単位とプロファイル別の停止経路だけを前提とし、ヒープを使う場合に限り `malloc` と `free` を使う。crateや外部ランタイムは追加しない。

依存の向きは「読み込み → 宣言の照合 → 型検査 → 移動・評価計画 → 検証済みモデル → 到達性 → 命名 → 生成」の一方向とする。生成側で型検査の判断をやり直さない。

### Revalidation Triggers

- 同梱モジュールの解決順序を変えたときは、ローカルの `array.cyt`・`alloc.cyt` と、`array` を使わない生成Cの完全一致を再確認する。
- `alloc.Block` の添字・範囲・スライス借用の経路を変えたときは、所有配列と `alloc.Block` の両方の試験を再実行する。
- `for` 走査の保護（`Loan`）、`Copy` の判定、ジェネリック型の具体化の順序を変えたときは、要件4.4・4.9・5.4の拒否例を再確認する。
- ジェネリックなスライス引数または型別プールを後続仕様で加えるときは、要件4.5と7.6の契約を見直す。

## Architecture

### Existing Architecture Analysis

- `alloc` は、同梱の宣言を通常のCytlusとして型検査し、生成時に型の内部表現と一部の関数の本体だけを差し替える。`string` は、同梱の型をIDで保護し、残りをCytlusで書く。所有配列はこの2つを組み合わせる。
- `alloc.Block` はすでに、所有する連続領域への添字・範囲・スライス借用・競合検査を備える。所有配列との違いは要素型だけである。
- 空のジェネリック構造体には要素型への依存が残らない。現行コンパイラで試すと、`Array<[i32; 3]>` で要素の配列型の定義が出力されず、`struct Node { kids: Array<Node> }` の再帰も受理された。宣言に `element: T` を1つ持たせると、定義の順序・到達する型・再帰の拒否が既存の仕組みで正しく決まる。
- 型だけに現れる `Array<string.String>` と、`Copy` のない `fn f<T>(b: &Bag<T>)` は、現行の型引数の検査を通る。要素型の専用の検査が要る。
- 関数の具体化はソース位置と型引数の組ごとに行われる。`f<T, U>` の中の固定領域は、`T` が同じで `U` が異なる複数の本体から参照され得る。

### Architecture Pattern & Boundary Map

```mermaid
graph LR
    Load[ModuleInput] --> Bind[ArrayBindings]
    Bind --> Elem[ElementCheck]
    Bind --> Site[FixedSite]
    Bind --> Access[BufferAccess]
    Elem --> Check[ValidatedProgram]
    Site --> Check
    Access --> Check
    Check --> Needs[ArrayNeeds]
    Needs --> Names[ArrayNames]
    Names --> Emit[ArrayEmitter]
    Check --> Emit
    Emit --> RT[ArrayRuntime]
```

### Key Decisions

| 決定 | 理由 |
|---|---|
| `Source<T>` と `Array<T>` の宣言に `element: T` を置き、生成時に内部表現へ差し替える | 型の定義順・到達性・再帰の検査に専用の処理を足さずに済む |
| 成長方針（`reserve`・`push`・`pop`・`clear`）はCytlusで書き、領域に触れる最小の関数だけを差し替える | 桁あふれや再試行の分岐を要素型ごとのCに複製しない。`string` と同じ分担 |
| `alloc.Block` の添字・範囲・借用の経路を「所有する連続領域」へ一般化して共有する | 評価順と競合の規則を2組に分けない |
| 失敗の型に `alloc.Error` を使う | 所有文字列と所有配列を1つの関数で使うとき、`?` で同じ失敗型を返せる |
| 固定領域の世代番号を持たない | 生存中の配列があれば使用終了で停止するので、終了後に古い配列は残らない |
| ヒープの伸長は新しい領域への型付き代入で行い、`realloc` を使わない | 有効な要素だけを移すという要件4.6を、要素型によらず満たす |

### Technology Stack

| 層 | 選択 | 制約 |
|---|---|---|
| 公開API | 同梱 `array` モジュールの型2つと関数9本 | ローカルの `array.cyt` を優先 |
| 操作本体 | `src/stdlib/array.cyt`、hosted専用の `src/stdlib/array_heap.cyt` | 領域に触れる関数の仮本体は生成時に差し替える |
| 意味解析 | Rust 2024 edition、型付きの計画 | 綴りではなく解決済みのIDで判定する |
| 出力 | C99以降、内部リンケージ | 要素型ごとに具体的なCの型で出力する |

## File Structure Plan

### Directory Structure

| 新規ファイル | 担当 | 責務 |
|---|---|---|
| `src/stdlib/array.cyt`、`src/stdlib/array_heap.cyt` | ModuleInput、ArrayRuntime | 共通の宣言とCytlusで書く本体、hosted専用の `heap` |
| `src/semantic/owned_array.rs` | ArrayBindings | 宣言の照合、要素型と操作の対応、内部使用の拒否 |
| `src/semantic/owned_array/elements.rs` | ElementCheck | 要素型の `Copy` 検査と診断位置の決定 |
| `src/cnames/owned_array.rs` | ArrayNames | 要素型ごとの制御構造体・記憶域・メンバーの名前 |
| `src/codegen/owned_array.rs` | ArrayEmitter、ArrayRuntime | 型の内部表現、固定領域、差し替える関数本体 |
| `src/semantic/owned_array/tests.rs`、`src/codegen/owned_array/tests.rs` | ArrayBindings、ElementCheck、ArrayEmitter | 型・診断・生成単位の試験 |
| `tests/owned_array.rs`、`tests/owned_array/driver.c`、`tests/owned_array/compat.py`、`tests/owned_array/run.py`、`tests/owned_array/docs.py` | ValidatedProgram、ArrayRuntime | CLI・ライブラリ、Cからの反復呼び出し、開始版との比較、文書例 |

### Modified Files

| 既存ファイル | 担当 | 変更範囲 |
|---|---|---|
| `src/modules.rs`、`src/modules/references.rs`、`src/source_map.rs`、`src/iterator_syntax.rs` | ModuleInput | `ModuleInput::BundledArray`、由来の維持、freestandingでの `array.heap` の診断 |
| `src/semantic.rs`、`src/semantic/traits.rs`、`src/semantic/generic_types/globals.rs`、`src/semantic/iterator_for.rs`、`src/semantic/generic_types/instances.rs`、`src/semantic/generic_types/instances/provenance.rs`、`src/semantic/generic_types/functions.rs`、`src/semantic/generic_types/functions/worklist.rs` | ArrayBindings、ElementCheck、FixedSite | 宣言時と具体化後の照合・検査、型サイズの下限 |
| `src/semantic/const_eval.rs`、`src/semantic/const_eval/uses.rs`、`src/semantic/const_eval/check.rs` | FixedSite | `array.fixed` の引数の定数評価 |
| `src/semantic/allocator.rs`、`src/semantic/allocator/access.rs` | FixedSite、BufferAccess | 位置の記録に要素型を追加、`alloc.Block` 専用の判定を一般化 |
| `src/semantic/typing.rs`、`src/semantic/patterns.rs`、`src/semantic/range_foreach.rs` | ArrayBindings、BufferAccess | 固定領域の呼び出し、添字・長さ・容量・スライス、内部使用の拒否、`for` の要素型 |
| `src/semantic/references.rs`、`src/semantic/evaluation.rs`、`src/semantic/moves/flow.rs` | BufferAccess | 評価順、`for` 走査中の保護、長さと容量の所有判定 |
| `src/types.rs`、`src/validated.rs` | ValidatedProgram | 操作・計画の型と読み取り口、生成前の整合検査 |
| `src/reachability.rs`、`src/cnames.rs`、`src/cnames/allocator.rs` | ArrayNeeds、ArrayNames | 到達する要素型・操作・固定領域の収集、停止処理の要否、共有名の割当 |
| `src/codegen.rs`、`src/codegen/allocator.rs`、`src/codegen/bounds.rs`、`src/codegen/subslices.rs`、`src/codegen/sequencing.rs`、`src/codegen/range_foreach.rs` | ArrayEmitter | 型定義と本体の差し替え、添字・範囲・借用・走査 |
| `docs/LANGUAGE_SPEC.md`、`docs/STD.md`、`docs/GENERIC_FUNCTIONS.md`、`README.md` | ArrayEmitter | 仕様、利用例、汎用関数での `Copy` の要求 |

## System Flows

### 容量の拡張（`reserve` と `push`）

```mermaid
flowchart TD
    Start[reserve] --> Check{owner matches and extra is not negative}
    Check -- No --> Trap[stop]
    Check -- Yes --> Fits{len plus extra fits i64}
    Fits -- No --> Err[Err]
    Fits -- Yes --> Enough{need is within capacity}
    Enough -- Yes --> Ok[Ok]
    Enough -- No --> Double{doubled capacity exceeds need}
    Double -- Yes --> TryDouble{resize to doubled}
    TryDouble -- success --> Ok
    TryDouble -- failure --> TryNeed{resize to need}
    Double -- No --> TryNeed
    TryNeed -- success --> Ok
    TryNeed -- failure --> Err
```

確保元の照合は最初に1回だけ行い、増分の正負や空き容量の判定より先に結果が決まる。`resize` は失敗したときに何も変更しないので、`Err` で戻る経路では内容・長さ・容量・確保元が元のまま残る。

### 固定領域の使用期間

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Open: fixed
    Open --> Live: create
    Live --> Live: push reserve pop clear
    Live --> Open: free
    Open --> Idle: finish
    Open --> Trap: fixed again
    Live --> Trap: fixed again or finish
    Trap --> [*]
```

`Live` の間に2本目の `create` を呼ぶと、状態を変えずに `Err` を返す。

## Requirements Traceability

| 要件 | 振る舞い | 担当 | 契約 | 検証経路 |
|---|---|---|---|---|
| 1.1, 1.2 | 要素型の許可と拒否 | ElementCheck | 要素型の検査 | T1 |
| 1.3, 1.4, 1.5 | 確保元に依存しない関数、要素型の推論、取り違えの拒否 | ArrayBindings | `Source<T>` を取る公開関数 | T1 |
| 1.6, 1.7 | 生の領域を受け入れず、渡された確保元だけを使う | ArrayBindings、ArrayRuntime | 公開関数の引数 | T1・T2 |
| 2.1, 2.2, 2.3, 2.4 | 指定どおりの容量、容量0、失敗、負数 | ArrayRuntime | `create` | T2 |
| 2.5, 2.6, 2.7 | 解放、移動と後始末、`defer`・`errdefer` | ArrayBindings、ArrayRuntime | `free`、`#[move]` | T1・T2 |
| 2.8, 2.9 | 包む構造体の分解、内部の保護 | ArrayBindings | 内部使用の拒否 | T1 |
| 3.1, 3.2, 3.3, 3.4 | 末尾への追加、確保なしの追加、失敗時の保持、再確保の回数 | ArrayRuntime | `push`、容量の拡張 | T2 |
| 3.5, 3.6, 3.7 | 増分による容量拡張、負の増分、失敗時の保持 | ArrayRuntime | `reserve` | T2 |
| 3.8, 3.9, 3.10 | 取り出し、消去、読み取り専用への変更拒否 | ArrayRuntime、BufferAccess | `pop`・`clear`、可変性 | T1・T2 |
| 4.1, 4.2, 4.3 | 長さと容量、添字の読み書きと参照、可変性 | BufferAccess、ArrayEmitter | `.len`・`.capacity`・`xs[i]` | T3 |
| 4.4 | `for` 走査 | BufferAccess、ArrayEmitter | 走査の計画 | T3 |
| 4.5 | 汎用関数での利用 | ArrayBindings、BufferAccess | 具体化ごとの計画 | T3 |
| 4.6 | 有効な要素だけに触れる | ArrayRuntime | 不変条件 | T2・T3 |
| 4.7, 4.8 | 単一評価と順序、一時値の拒否 | BufferAccess、ValidatedProgram | 評価計画、場所の検査 | T3・T4 |
| 4.9 | `Copy` のない型仮引数の診断 | ElementCheck | 宣言時の検査 | T1 |
| 5.1, 5.2, 5.3 | 全体と範囲の借用、端点の検査、外部C | BufferAccess、ArrayEmitter | スライス引数 | T3 |
| 5.4, 5.5, 5.6, 5.7 | 借用中と走査中の保護、別の場所の許可、完全式の競合、解除の時期 | BufferAccess | `Loan`、参照の競合 | T4 |
| 6.1, 6.2, 6.3 | 確保元の照合、同じ確保元の受理、ほかの操作からの独立 | ArrayRuntime | 照合、不変条件 | T5 |
| 7.1, 7.2 | hostedのヒープ、freestandingでの診断 | ModuleInput | `heap` の宣言 | T1・T6 |
| 7.3 | 両環境で同じ結果 | ArrayRuntime、ArrayNeeds | 固定領域の実行時補助 | T6 |
| 7.4, 7.5 | 容量の定数検査、位置と要素型ごとの記憶域 | FixedSite、ArrayRuntime | `fixed` | T1・T5 |
| 7.6, 7.7, 7.8 | 同時1本、解放後の再作成、最大要素数 | ArrayRuntime | `create`・`free`・容量の拡張 | T5 |
| 7.9, 7.10, 7.11 | 使用終了、反復呼び出し、暗黙に終了しない | ArrayRuntime、ArrayBindings | `finish` | T5 |
| 8.1 | 不要なヒープ処理と分岐の排除 | ArrayNeeds、ArrayEmitter | 要素型ごとの確保元の集合 | T6 |
| 8.2, 8.3, 8.4 | 既存機能との共存、未使用時の出力、既存名の優先 | ModuleInput、ArrayNeeds、ArrayNames | ローカル優先、到達性 | T6 |
| 8.5, 8.6 | 対応環境、文書 | ArrayEmitter | 生成C、利用例 | T6 |

## Components and Interfaces

| 担当 | 層 | 関連要件 | 入力と依存 | 責務と出力 | 契約 |
|---|---|---|---|---|---|
| ModuleInput | 読込 | 7.1, 7.2, 8.2, 8.4 | Inbound P0 モジュール探索、External P0 出力環境 | Outbound P0 同梱宣言と由来 | API |
| ArrayBindings | 意味解析 | 1.3, 1.4, 1.5, 1.6, 2.6, 2.8, 2.9, 4.5, 7.11 | Inbound P0 同梱元ID、具体化した型と関数 | Outbound P0 要素型と操作の対応、内部使用の診断 | State |
| ElementCheck | 意味解析 | 1.1, 1.2, 4.9 | Inbound P0 具体化した型、`Copy` の判定 | Outbound P0 要素型の診断 | API |
| FixedSite | 意味解析 | 7.4, 7.5 | Inbound P0 定数評価、呼び出し位置 | Outbound P0 位置・要素型・容量 | State |
| BufferAccess | 意味解析 | 3.10, 4.1, 4.2, 4.3, 4.4, 4.5, 4.7, 4.8, 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.7 | Inbound P0 型・参照・移動・評価計画 | Outbound P0 読み書き・借用・走査の計画と診断 | State |
| ValidatedProgram | 検証 | 4.7 | Inbound P0 意味解析の結果 | Outbound P0 検証済みの読み取り口 | API |
| ArrayNeeds | 到達性 | 7.3, 8.1, 8.3 | Inbound P0 到達する関数・型・位置 | Outbound P0 要素型ごとの生成対象 | State |
| ArrayNames | 命名 | 8.3, 8.4 | Inbound P0 `ArrayNeeds`、既存名 | Outbound P0 衝突しないCの名前 | State |
| ArrayEmitter | 生成 | 4.1, 4.2, 4.4, 5.1, 5.3, 8.1, 8.5, 8.6 | Inbound P0 計画と名前 | Outbound P0 型・記憶域・関数本体・読み書き | API |
| ArrayRuntime | 同梱と生成C | 1.7, 2.1, 2.2, 2.3, 2.4, 2.5, 2.7, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 4.6, 6.1, 6.2, 6.3, 7.3, 7.5, 7.6, 7.7, 7.8, 7.9, 7.10 | Inbound P0 確保元と値、External P0 停止経路 | Outbound P0 結果と使用状態 | State |

### ModuleInput

- `import array;` はローカルの `array.cyt` があれば常にそちらを読み、存在確認や読み込みの失敗を同梱版で覆わない。見つからないときだけ `ModuleInput::BundledArray` を選ぶ。
- hostedでは `array.cyt` と `array_heap.cyt` を連結した1つのモジュールとして読む。freestandingでは後者を読まず、同梱 `array` に対する `heap` の参照を `` `array.heap` is not available in freestanding output `` と参照位置で診断する。
- 同梱 `array` の中の `import alloc;` は、利用者がローカルの `alloc.cyt` を置いていても同梱版へ解決する。
- `SourceMap` に `bundled_array_module: Option<ModuleId>` を加え、反復構文の再解析と具体化後の検査まで維持する。

**公開面**（関数本体を省略）

```cytlus
#[move] pub struct Source<T> { element: T }
#[move] pub struct Array<T> { element: T }

pub fn fixed<T: Copy>(n: i64) -> Source<T>
pub fn heap<T: Copy>() -> Source<T>          // hostedだけ
pub fn finish<T: Copy>(a: Source<T>)
pub fn create<T: Copy>(a: &mut Source<T>, capacity: i64) -> std.Result<Array<T>, alloc.Error>
pub fn reserve<T: Copy>(a: &mut Source<T>, xs: &mut Array<T>, extra: i64) -> std.Result<Unit, alloc.Error>
pub fn push<T: Copy>(a: &mut Source<T>, xs: &mut Array<T>, value: T) -> std.Result<Unit, alloc.Error>
pub fn pop<T: Copy>(xs: &mut Array<T>) -> std.Option<T>
pub fn clear<T: Copy>(xs: &mut Array<T>)
pub fn free<T: Copy>(a: &mut Source<T>, xs: Array<T>)
```

所有配列の読み書きは関数ではなく、`xs.len`、`xs.capacity`、`xs[i]`、`&xs`、`&mut xs[a..b]`、`for x in xs` の構文で行う。

### ArrayBindings

- `ArrayBindings` は、同梱元の `ModuleId`、`Source` と `Array` の宣言ID、差し替える関数の宣言IDを持つ。宣言の段階で、型仮引数が1つ、`Copy` 境界、可視性、シグネチャを照合する。欠落や不一致は `import array;` の位置で内部エラーとして打ち切り、連鎖する診断を残さない。
- 具体化した型は `struct_origins` の宣言IDと型引数から判定する。`array_type(StructId) -> Option<(ArrayType, &ResolvedType)>` は `Source` か `Array` かと要素型を返す。汎用関数の宣言を検査するときの `Array<T>` も、型仮引数を要素型とする具体化として同じ関数で扱う。
- 具体化した関数は、元の宣言IDとシグネチャから `array_leaf(FunctionId) -> Option<(ArrayLeaf, ResolvedType)>` で操作と要素型へ対応づける。`ArrayLeaf` は `Fixed`・`Heap`・`Finish`・`Create`・`Check`・`Resize`・`Append`・`Truncate`・`Free` の9つで、`Check` から `Truncate` までの4つは同梱モジュールの非公開関数とする。
- 同梱モジュールの外からは、2つの型のリテラル構築、構造体パターンでの分解、`element` を含むフィールドの参照を、解決済みの `StructId` で拒否する。別名、型引数、`Result` のペイロード、無名関数、未使用の関数でも同じ判定を行う。2つの型を含む利用者の構造体は、通常どおり全体を分解できる。
- 移動、後始末、外部C境界、二重解放の拒否は `#[move]` の既存規則に任せる。型サイズの下限は `element` の大きさではなく内部表現で決め、`Array` は18バイト、`Source` は1バイトとする。`measure_named_sizes` は同梱の2型を `object_field_sum` より先に判別してこの下限を直接返す。`element` は依存順と再帰検査に残し、要素型自体のサイズ超過は独立に検査する。
- 差し替える関数の仮本体は、型検査だけを通すためのものである。`Source<T>` を返す仮本体には、自分自身を呼ぶ非公開関数 `absent<T: Copy>() -> Source<T>` を使う。到達性の収集は差し替える関数の仮本体をたどらないので、`absent` は出力に残らない。

### ElementCheck

- 宣言検査と具体化の両方で、`finish_globals` の `resolve_traits` で同梱型の宣言IDを確定し、`resolve_function_bounds` と `moves.apply_copy_bounds` の直後に検査する。全構造体の生成元と型引数を調べ、同梱の `Source<E>`・`Array<E>` を選ぶ。呼び出しの到達性では絞らない。既存の型引数検査で失敗した型と未解決の型は重ねて診断しない。

| `E` | 検査する時点 | 判定 |
|---|---|---|
| 型仮引数そのもの | 汎用関数の宣言の検査 | 宣言IDと引数位置で `has_builtin_bound` に組み込み `Copy` を問い合わせる。同名の利用者トレイトでは満たさない |
| 型仮引数を含む複合型 | 具体化後 | 置換後の型を下の行の規則で検査する |
| 具体的な型 | 宣言の検査と具体化後 | 既存の `Copy` 判定を満たさなければ `` does not satisfy built-in bound `Copy` `` と診断する |

- 汎用構造体のフィールドや汎用列挙型のペイロードを介した使用も、内側の `Array<T>` が具体化されるので同じ検査で見つかる。汎用構造体・列挙型の宣言だけでは具体化が起こらないため、宣言自体は受理される。
- 違反は、原因の `Source<E>`・`Array<E>` の型IDと診断文だけを `TypeProvenance` に記録し、`diagnostics` へ直接積まない。外側の型からの到達は、既存の要求の記録をそのまま使う。
- 表示位置は、`report` が所有者（`TypeOwner`）ごとに診断を渡す時点で決める。1つの型を複数の関数が使う場合も、それぞれの関数の中を指す。

| 報告の所有者 | 表示位置 |
|---|---|
| 具体化した関数の本体（`Function`）またはシグネチャ（`Signature`） | その関数の引数、戻り値、本体の順に、置換後の型から原因の型に至る最初の型の位置。なければ関数名。両方の所有者で同じ位置を選ぶので、同じ具体化の診断は1件になる |
| 宣言の検査での呼び出し（`Call`） | その呼び出しの位置 |
| 宣言（`Declaration`）、またはどの所有者からも到達しない型 | `source_types` で原因の型に至る最初の位置。なければ、その型を直接書いた構造体のフィールドまたは列挙型のペイロード |

- 具体化した関数の診断には、既存の仕組みで `(in ..., requested at ...)` が付く。宣言の検査での未確定なシグネチャ（`DeferredSignature`）の診断は従来どおり具体化後に回す。
- 同じ関数の同じ型仮引数の境界不足は1件にまとめる。凍結前の `closed_uses` は持ち越さず、検査のために既存の型や署名を `Unknown` に書き換えない。診断があれば生成に進まない。

### FixedSite

- `array.fixed::<T>(N)` は直接の呼び出しに限る。引数は `alloc.fixed` と同じ入口で定数評価し、固定長配列の長さと同じ規則で `1..=i64::MAX` を検査する。定数評価の収集は、同梱 `alloc` に加えて同梱 `array` の `fixed` を対象にする。`prepare_with_alloc` に同梱 `array` のモジュールIDも渡し、`uses` では同梱元と型引数の有無を組にして判定する。`alloc.fixed` は型引数なし、`array.fixed` は明示した型引数1個の直接呼び出しだけを収集する。ローカルの同名関数は対象外とする。
- 型付けでは、要素型が具体的に決まっている場合に限り、`N` 個の要素を持つ固定長配列と同じサイズ下限の検査を行い、言語上限を超えれば容量の位置で診断する。型仮引数のままなら具体化後に検査する。宣言時のサイズ計算と具体化時の `worklist::check_sizes` で得たサイズ下限を、同梱 `array` 使用時だけ `source_types` の専用欄 `fixed_element_sizes` に保存し、各本体の型付けに渡す。通常の汎用呼び出しの検査を切り替える `argument_sizes` には流用せず、具体化時の空の状態を保つ。
- `FixedSite` に `element: Option<ResolvedType>` を加える。`alloc.fixed` は `None` のまま変えない。記憶域は「モジュール、呼び出し位置、要素型」の組で一意とし、同じ組を参照する複数の具体化は1つの記憶域を共有する。並び順はモジュールの読込順、ソース位置、具体化した `Source<T>` の `StructId` 順とする。`check_fixed_sites` と生成側の重複排除はモジュール内で `(call, element)` をキーとし、同じキーで容量が異なる場合だけ不整合とする。

### BufferAccess

`alloc.Block` 専用だった判定を、所有する連続領域の共通の判定に広げる。`buffer_element(&ResolvedType) -> Option<ResolvedType>` は `alloc.Block` に `u8`、`Array<T>` に `T` を返す。`BlockAccess`・`BlockSlice`・`SubsliceSource::Block`・`BoundsLength::Block` は `Buffer` を冠する名前に改め、両方の型で共有する。`alloc.Block` の診断文と生成Cは変えない。

- **長さと容量**: `xs.len` と `xs.capacity` は `i64` の値で、代入・複合代入・参照の取得を拒否する。`capacity` は `Array<T>` だけに加える。移動解析の `aggregate_type` では、所有に関係しない値として先に判定する。この判定がないと、読んだ関数全体の所有検査が黙って止まり、二重解放を受理してしまう。
- **添字**: `xs[i]` の型は `T` で、スライスの要素と同じ整数型・可変性・参照・複合代入の規則を使う。`xs[i].field` や `xs[i][j]` のような入れ子の場所も、スライスと同じ経路で扱う。負とわかる定数は拒否し、定数の添字でも実行時の検査を省かない。検査のある読み取りだけが後続の引数より先に一時変数へ退避されるため、省くと `f(xs[0], array.free(&mut a, xs))` が解放後に読む可能性がある。
- **スライス**: 期待される型が `&[E]` または `&mut [E]` のときだけ、`&xs`・`&mut xs`・`&xs[a..b]`・`&mut xs[a..b]` を既存のスライス引数として貸す。要素型が一致しなければ拒否する。`&array.Array<T>` や未確定の型仮引数には通常の参照として渡す。
- **一時値**: 基底の場所が定まらない式では、変数へ束縛するよう診断して拒否する。
- **`for` 走査**: `for x in xs` は、固定長配列の反復が許す要素型なら受理する。計画 `ForEachSourcePlan::Buffer { ty, snapshot, index }` は、開始時に所有配列の記述子（ポインターと長さなどの4つの値）だけを写し、要素列は写さない。
- **走査中の保護**: `foreach_source_mode` は所有配列を `UseMode::PlaceRead` として扱う。走査する場所を既存の `Loan` に登録し、本体とその中の後始末が終わるまで保つ。`Loan` は重なる場所への代入・可変借用・移動を拒否するので、要素の書き換え、可変スライス、親の構造体の可変借用も同じ検査で拒否される。読み取りと共有借用は妨げない。先に登録した外側の `defer array.free(&mut a, xs)` は、`return` でも走査の保護が先に外れるため受理する。
- **完全式の競合と借用中の保護**: 参照引数・スライス引数・要素参照は、既存の参照の表と移動解析へ基底の場所を登録する。空の範囲でも基底全体を保護する。

### ValidatedProgram

- `array_type`、`array_leaf`、要素型を含む `fixed_site`、`buffer_access` を読み取り口として公開する。
- `alloc` の整合検査を広げ、固定領域の呼び出しと記録、添字・範囲・長さ・容量・走査の計画が1対1に対応することを生成前に確かめる。同じ記憶域の組を指す記録は容量も一致しなければならない。食い違いは内部エラーとして生成を中止する。

### ArrayNeeds

- 到達した要素型ごとに `{ element, leaves, sites, heap, fixed }` を集める。`heap` と `fixed` はそれぞれの初期化への到達を示す。どちらも偽なら固定側のコードだけを選び、架空の固定領域は作らない。差し替え関数では仮本体をたどらず、戻り値を捨てる場合も `function_signature(id)` の全引数型と戻り値型を `type_worklist` に積む。
- `ArrayNeeds::trap()` は `Fixed`・`Create`・`Check`・`Free` または固定側の `Finish` の停止処理を出すときに真とする。要素型ごとの結果の論理和を既存の `needs_trap` に加え、停止関数の命名と生成に同じ条件を使う。`with_keep_set` で `array_needs` の差も比較し、集合が変われば名前を再計算する。
- 要素型ごとに分けるので、`Source<i32>` でヒープ、`Source<f64>` で固定領域を使うプログラムでは、`f64` 側の関数にヒープの処理も分岐も出ない。
- freestandingで `heap` が真になれば生成を中止する。同梱 `array` を使わないプログラムではすべて空になる。

### ArrayNames

- `Source<T>` または `Array<T>` が型としてだけ到達しても制御構造体の前方宣言と必要なメンバー名を用意する。記憶域と制御オブジェクトは到達した固定位置ごとに、空用の静的要素はヒープ側の作成処理が必要なときだけ確保する。関数名は具体化した関数の名前を使う。
- `AllocNames::allocate` の既存の割当位置で、`alloc.Block` または `Array<T>` のどちらかに到達すれば `data` と `len` を一度だけ確保する。`block_members` からも同じ名前を取得できるようにする。名前の共有だけで `alloc.Block` の型や補助関数を到達扱いにしない。同梱 `array` 未使用時は既存の名前、条件、割当順を変えない。

### ArrayEmitter

- 制御構造体を前方宣言し、要素型の定義の後に `Source<T>`・`Array<T>` の内部表現を出力する。固定領域と空の配列用の記憶域は、すべての型定義の後、関数の前に置く。`format_struct` は `struct_fields(id).is_empty()` の判定より先に `array_type(id)` を調べ、該当すれば通常のフィールド出力を丸ごと置き換える。`element` は出力しない。
- `Fixed` だけはCの宣言・定義・呼び出しを要素型ごとの専用補助関数 `static Source fixed(control *site)` に統一する。`array.fixed::<T>(N)` は対応する制御オブジェクトのアドレスを渡す。公開側の `i64` 引数は定数評価で使い、実行時には渡さない。
- 残る8つの差し替え関数は通常のシグネチャを保ち、本体だけを要素型の `heap`・`fixed` に応じて出力する。確保元を見分ける分岐を出すのは、両方に到達した要素型だけである。
- `for` 走査は、写した記述子の長さまで `binding = snapshot.data[index]` を繰り返す。
- 内部の型・関数・記憶域を公開ヘッダーに出さない。

## Data Models

### 生成Cの内部表現

`T` は要素型の具体的なCの型を表す。

```c
typedef struct control control;
struct control { T *data; int64_t capacity; bool active; bool live; };  /* 固定領域1つ */
typedef struct { control *control; } Source;                            /* ヒープではヌル */
typedef struct { T *data; int64_t len; int64_t capacity; control *control; } Array;

static T storage[N];
static control site = { .data = storage, .capacity = N, .active = false, .live = false };
static T empty;                                                         /* ヒープの容量0だけが指す */
```

| 対象 | 不変条件 |
|---|---|
| `Array` | `0 <= len <= capacity`。`data` は常に非NULL。`data[0..len]` だけが有効な値で、`len..capacity` を読まない |
| 固定領域の `Array` | `data` は `storage` の先頭、`capacity <= N`。作成から解放まで `live` が真 |
| ヒープの `Array` | 容量0では `empty` を指し、`free` に渡さない。正の容量では `malloc` の戻り値を指す |
| 確保元の一致 | `Array` と `Source` の `control` が等しい。ヒープはどの値もヌルなので互いに一致する |

`storage` と `empty` は要素型 `T` で宣言し、`malloc` で得た領域には `T` の代入で値を入れてから読む。どちらもC99の実効型規則に従う。全ビット0が有効値かどうかには依存しない。

### ArrayRuntime

**生成Cへ差し替える関数**

| 操作 | 固定領域 | ヒープ |
|---|---|---|
| `Fixed` / `Heap` | 使用中なら停止し、そうでなければ `active` を立てる | ヌルの `control` を返す |
| `Finish` | `live` なら停止し、そうでなければ `active` を下ろす | 何もしない |
| `Create` | 負なら停止。`live` か最大要素数の超過なら `Err`。それ以外は `live` を立て、指定どおりの容量で返す | 負なら停止。0なら `empty` を指す。大きさを表せないか確保に失敗したら `Err` |
| `Check` | 確保元が一致しないか増分が負なら停止する | 同じ |
| `Resize` | 最大要素数以下なら容量だけを変えて真、超えれば偽を返す | 新しい領域を確保し、`0..len` を型付き代入で移し、旧容量が正のときだけ旧領域を解放する。ポインターと容量を更新して真。失敗なら何も変えずに偽を返す |
| `Append` | `data[len]` に値を代入してから `len` を1増やす | 同じ |
| `Truncate` | `len` を指定した値に減らす | 同じ |
| `Free` | 確保元が一致しなければ停止し、`live` を下ろす | 確保元が一致しなければ停止し、容量が正なら `free` を呼ぶ |

ヒープで必要な大きさは、要素数を `min(SIZE_MAX, INT64_MAX) / sizeof(T)` と比べて判定し、乗算の桁あふれを起こさない。`Resize` は正の容量でだけ呼ばれる。`Check` は同梱の `reserve` が呼び、`push` も `reserve` を通る。

非公開関数のシグネチャを次に固定する。`resize` は固定領域のときだけ照合済みの配列の `control` から上限を取得する。ヒープではヌルの `control` を参照しない。[模擬版](prototype/api/array.cyt) は上限を確保元にだけ持つため3引数だが、生成する関数は[実行時補助の試作](prototype/runtime/array_runtime.h)と同じ2引数とする。

```cytlus
fn check<T: Copy>(a: &Source<T>, xs: &Array<T>, extra: i64)
fn resize<T: Copy>(xs: &mut Array<T>, capacity: i64) -> bool
fn append<T: Copy>(xs: &mut Array<T>, value: T)
fn truncate<T: Copy>(xs: &mut Array<T>, len: i64)
```

**Cytlusで書く関数**（`src/stdlib/array.cyt`）

```cytlus
pub fn reserve<T: Copy>(a: &mut Source<T>, xs: &mut Array<T>, extra: i64) -> std.Result<Unit, alloc.Error> {
    check(&a, &xs, extra);
    let len = xs.len;
    let cap = xs.capacity;
    if extra <= 9223372036854775807 - len {
        let need = len + extra;
        if need <= cap { return std.Result::<Unit, alloc.Error>::Ok(()); }
        if cap <= 4611686018427387903 && cap * 2 > need && resize(&mut xs, cap * 2) {
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        if resize(&mut xs, need) { return std.Result::<Unit, alloc.Error>::Ok(()); }
    }
    return std.Result::<Unit, alloc.Error>::Err(alloc.Error::OutOfMemory());
}

pub fn push<T: Copy>(a: &mut Source<T>, xs: &mut Array<T>, value: T) -> std.Result<Unit, alloc.Error> {
    reserve(&mut a, &mut xs, 1)?;
    append(&mut xs, value);
    return std.Result::<Unit, alloc.Error>::Ok(());
}

pub fn pop<T: Copy>(xs: &mut Array<T>) -> std.Option<T> {
    let len = xs.len;
    if len == 0 { return std.Option::<T>::None(); }
    let last = xs[len - 1];
    truncate(&mut xs, len - 1);
    return std.Option::<T>::Some(last);
}

pub fn clear<T: Copy>(xs: &mut Array<T>) { truncate(&mut xs, 0); }
```

容量0から1つずつ追加すると、容量は1、2、4、8と増える。最大要素数10の固定領域では、16への倍増に失敗した後に9、10と必要数ちょうどで伸び、11個目で `Err` になる。

## Error Handling

| 段階 | 対象 | 応答 |
|---|---|---|
| 読み込み・宣言 | ローカルの `array.cyt` の読込失敗、freestandingの `array.heap`、壊れた同梱宣言 | `import` または参照の位置で原因を示し、生成しない |
| 定数評価 | 固定領域の容量が非定数・非整数・0以下・過大 | 容量の式の位置で診断する。`array.fixed` を値として使った場合は、既存の関数値の診断で拒否する |
| 型と所有 | 要素型の違反、`Copy` の不足、要素型の取り違え、偽造、分解、内部の参照、長さと容量への代入・参照、一時値、借用中と走査中の変更、移動後の使用 | 違反した位置で既存の診断を優先し、専用の診断では使える公開操作を示す |
| 実行時に回復可能 | 確保失敗、最大要素数の超過、固定領域の2本目、要素数や大きさを表せない要求 | `Err(alloc.Error::OutOfMemory())` を返し、内容・長さ・容量を保つ |
| 実行時に停止 | 負の容量・増分、確保元の不一致、範囲外、使用中の再初期化、未解放での使用終了 | 既存の停止経路に入る。hostedは `abort()`、freestandingは `cytlus_trap_handler` を1回呼ぶ |

解放漏れは診断も回収もしない。`clear` と `free` は内容を消さないため、秘密の値が領域に残る場合があることを文書に書く。

## Testing Strategy

期待値は生成Cから作らず、受理例と拒否例、成功と停止を対にして検査する。

### T1 宣言、要素型、所有、保護

- 要素型: 固定幅整数、`f32`、`f64`、`bool`、`char`、`str`、`Unit`、空を含む構造体、列挙型、固定長配列を固定領域とヒープの両方で受理する。`string.String`、`Array<i32>`、参照、スライス、`strview`、関数型、不透明型、タプル、`c_char` と、これらを含む型を拒否する。値を作らず型だけに現れる場合も拒否する。
- `Copy` の不足: `fn f<T>(xs: &array.Array<T>)`、戻り値、本体の型、`Bag<T>` のフィールド、`E<T>` のペイロードを、未使用の関数でも宣言時に診断する。`Array<[T; 2]>` は宣言を受理し、`T` が move 型の具体化だけを拒否する。
- 未使用の `struct Bad { xs: array.Array<string.String> }` だけでもフィールド位置で拒否する。構造体と列挙型を多段に介する境界不足、同名の利用者定義 `trait Copy` だけを境界とする使用は拒否し、要素に渡らない型引数には境界を要求しない。反復した使用では不足の診断が1件で、独立の違反は残ることを確かめる。
- `fn make<T>() -> std.Option<array.Array<Box<T>>>` のように違反が具体化後の戻り値にだけ現れる例を、`make` の戻り値の位置と `requested at` 付きで拒否する。同じ型を引数に取る `take` も具体化すると、診断は関数ごとに1件ずつ出て、それぞれ自分の宣言の中を指す。
- `Array<[u8; 1000]>` と対応する確保元のサイズ下限が18と1になり、生成Cに仮フィールドが残らないことを確認する。
- 自分自身を要素に持つ `struct Node { kids: array.Array<Node> }` を拒否する。
- 要素型の推論、`Source<f64>` と `Array<i32>` の取り違え、リテラル構築、分解、`xs.element`、外部C・`#[export]` への直接の受け渡し、二重解放、解放後の使用、読み取り専用の配列への変更を検査する。包む構造体の分解と、その後の解放は受理する。
- `array.fixed` の容量について、定数式の受理と、0・負・非定数・非整数・大きさの上限超過・値としての使用の拒否を検査する。

### T2 作成、追加、容量、取り出し

- 容量0・正・負・表せない大きさで作成し、容量が指定どおりであることを確かめる。
- 最大要素数10の固定領域へ1つずつ追加し、容量が 0、1、2、4、8、9、10 と変わり、11個目で内容・長さ・容量が変わらないことを確かめる。失敗後に取り出し・追加・解放ができることも確かめる。
- ヒープで倍増に十分な空きがある場合、容量0から1,023個と1,024個をそれぞれ追加し、成功した領域確保を初回込みで各11回以下とする。失敗した試行は別に数える。
- 固定領域では追加の領域確保が0回であることと、論理容量の変化を別々に調べる。上限1,023まで追加すると512まで10回、その後は1ずつ511回で計521回、上限1,024では計11回変化する。論理容量の変更回数には要件3.4の再確保回数の上限を適用しない。
- `reserve` の増分0、残り容量以内、不足、負、`i64::MAX` を検査する。`malloc` の失敗を注入し、倍増だけが失敗する場合の再試行と、両方が失敗する場合の状態の保持を確かめる。
- `pop` と `clear` を空と非空で呼び、容量が保たれることを確かめる。途中で失敗した `errdefer` の後に同じ確保元で作り直せることも確かめる。

### T3 読み書き、走査、借用、汎用関数

- 要素の読み取り・代入・複合代入・共有参照・可変参照を、変数、構造体のフィールド、参照引数、入れ子の要素で検査する。負の定数添字の拒否、長さと同じ添字と `u64` の最大値の停止も検査する。
- `T: Copy + Ord` の挿入ソートを `i32`・`f64` などで具体化し、固定領域とヒープで同じ結果になることを確かめる。`Unit` では添字と走査を受理し、要素参照とスライス借用を拒否する。
- `for` を空・1要素・複数要素、`break`・`continue`・`return` で検査し、生成Cに要素列の写しがないことを確かめる。
- `&xs`・`&mut xs`・範囲借用を既存のスライス関数と外部Cの長さ付き引数へ渡す。空と末尾の空範囲で長さ0かつ非NULLになること、不正な範囲の定数拒否と停止を確かめる。
- 一時的な所有配列と一時的な構造体のフィールドに対する読み書き・借用・走査を拒否する。

### T4 競合と評価順

- `for` の本体とその中の `defer` で、要素への代入・複合代入・`&mut xs[i]`・`&mut xs`・`&mut xs[a..b]`・親の構造体の可変借用・`push`・`pop`・`reserve`・`clear`・`free`・移動・上書きを拒否する。長さ・容量・要素の読み取り、共有借用、別の配列や別のフィールドの更新は受理する。
- スライスや要素参照を渡す呼び出しの中での変更、同じ完全式での競合を拒否する。走査と呼び出しが終わった後の変更は受理する。
- `xs.len`・`xs.capacity`・`xs[i]`・借用・走査をそれぞれ1つ含む関数で、その後の二重解放が拒否されることを確かめる。`aggregate_type` の判定を外した変異でこの試験が失敗することも確かめる。
- `f(xs[0], array.free(&mut a, xs))` を最適化の有無とAddressSanitizerで実行し、読み取りが解放より先に終わることを確かめる。

### T5 確保元と固定領域

- 別の固定領域、固定領域とヒープの組み合わせで、余裕のある追加・増分0・負の増分・長さとの和が `i64` を超える増分・容量0の配列の解放がいずれも状態を変える前に停止することを確かめる。別々に作ったヒープの値と、移動した固定領域の値は受理する。
- 生存中の2本目の作成が容量0でも `Err` になり、1本目の内容が保たれること、解放後に最大要素数まで使えることを確かめる。
- ループ・再帰・Cからの再入による再初期化、容量0の配列が残る状態での使用終了の停止を確かめる。
- `f<T, U>` の中の固定領域を、同じ `T` と異なる `U` で入れ子に使うと停止し、異なる `T` なら同時に使えることを確かめる。同じ位置の `T` をプリミティブ型と固定長配列に替え、記憶域の数と出力順の再現性を調べる。容量が定数で要素型の置換後にだけサイズ上限を超える場合、容量の位置で拒否する。
- `#[export]` 関数をCから繰り返し呼び、成功と `?` による早期復帰のどちらでも毎回最大要素数まで使えることを確かめる。

### T6 出力環境、互換性、文書

- `alloc.Block` を使わず所有配列だけで添字とスライスを使う場合、初期化せず `Option` 内の配列型と `clear` だけが到達する場合、作成の戻り値を捨てる場合をそれぞれCまでコンパイルする。仮本体の `absent` が出ないことも検査する。
- 添字や算術のない固定領域の再初期化で、専用補助の引数が制御オブジェクトへのポインターであること、両プロファイルで停止できることを確認する。ヒープ容量0からの初回追加では静的な空用要素を解放しないことを記録する。
- 固定領域だけを使うhosted出力とfreestanding出力に、`malloc`・`realloc`・`free` と確保元の分岐がないことを、リンク後の未解決シンボルと生成Cの両方で確かめる。`alloc.heap()` を同時に使う場合と、要素型によって確保元が異なる場合も検査する。
- `import array;` を使わない入力について、開始版と生成C・ヘッダー・診断が完全に一致することを確かめる。`alloc` と `string` の入力、ローカルの `array.cyt` を使う入力も含める。
- 同じプログラムで `alloc` の利用者定義ラッパー、`string.String`、所有配列を同時に使い、互いの内容が保たれることを確かめる。
- 文書の例を抽出し、CLIとライブラリの両方で実行する。
- WindowsのGCC・Clang・MSVC、LinuxのGCC・Clangで、対応するC規格と最適化の有無、AddressSanitizer・UndefinedBehaviorSanitizer、`tests/run_compact.ps1` を実行する。`-fstrict-aliasing` と警告のエラー化を付ける。

## Integration & Migration Notes

- 実装は次の順に進めると、各段階で全試験を通したまま統合できる。まず `alloc.Block` の経路を `Buffer` へ一般化し、生成Cが変わらないことを確かめる。次に非公開の試験用入口で宣言・要素型・固定領域・実行時補助を固め、読み書き・借用・走査を加える。最後に `import array;` を公開経路へ切り替え、文書を更新する。
- 同梱 `array` は常に同梱 `alloc` の `alloc.Error` を使う。利用者が自分の `alloc.cyt` を置いた場合、その `Error` は別の型になることを `docs/STD.md` に書く。
- 固定領域は1本の配列が全体を占有する。複数の配列を同時に持つには `array.fixed` を必要な数だけ書く。この制限と回避方法を `docs/STD.md` の例で示す。
- ヒープの伸長は、移し終えるまで新旧の領域を同時に持つ。必要量がわかっている場合は `create` か `reserve` で先に確保するよう案内する。
