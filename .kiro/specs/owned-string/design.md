# 所有する文字列の設計

## 概要

[要件](requirements.md)の対象は、[`alloc`](../allocator/requirements.md) の固定領域またはヒープから確保した領域に UTF-8 バイト列を持ち、後から伸ばせて既存の文字列と同様に読める所有文字列である。コンパイラ同梱の `string` モジュールから、両プロファイル共通で `string.String` と操作関数群を提供し、あわせて既存の借用文字列（`strview`）仮引数へ `str` およびリテラルを直接渡せるように広げる。以降の名前と構文はこの設計での提案である。

```cytlus
import alloc;
import string;
import io;
import std;

fn greet<A: alloc.Allocator>(a: &mut A, name: strview) -> std.Result<string.String, alloc.Error> {
    let mut s = string.create(&mut a, 0)?;
    errdefer string.free(&mut a, s);
    string.push(&mut a, &mut s, "Hello, ")?;
    string.push(&mut a, &mut s, name)?;
    string.push_char(&mut a, &mut s, '!')?;
    return std.Result::<string.String, alloc.Error>::Ok(s);
}

fn show(text: strview) {
    io.print_bytes(&text.bytes);
}

fn run<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> {
    let mut msg = greet(&mut a, "Cytlus")?;
    defer string.free(&mut a, msg);
    show(&msg);
    for c in msg {
        c;
    }
    return std.Result::<Unit, alloc.Error>::Ok(());
}
```

`greet` は確保・追加の途中で失敗したら `errdefer` で解放し、成功時は呼び出し元へ所有を返す。呼び出し元は `show(&msg)` で失敗分岐なしに全体を読み、`for c in msg` で文字単位に走査した後、`defer` で解放する。`greet` の第2引数にはリテラル `"Cytlus"` をそのまま渡せる。

### Goals

- 確保先に依存しない汎用関数から、固定領域・ヒープ・利用者ラッパーのいずれでも同じ所有文字列を組み立て・読み出し・解放できるようにする。
- 所有文字列の中身（`0..len`）の UTF-8 妥当性と、契約に反するラッパーに対する領域外アクセス防止を、既存の `str` / `strview` 出力を壊さずに保証する。
- リテラル、`str`、借用文字列、所有文字列を1つの `strview` 仮引数で受け取れるようにし、未使用プログラムへの影響をゼロに保つ。

### Non-Goals

途中への挿入・置換・削除、大文字小文字変換、正規化、書式付き追加、NUL 終端 C 文字列への変換、`match` での照合、容量縮小、`io.Print` 実装、`impl` へのジェネリックメソッド導入、組み込み境界 `Copy`・`Eq`・`Ord` への対応は扱わない。

## Boundary Commitments

### This Spec Owns

同梱 `string` モジュールの読み込みと由来保持、`string.String` の内部表現の保護、作成・容量拡張・追加・消去・解放の仕様と契約違反ラッパー対策、`string.String` の読み出し（`.len`・`.capacity`・`[i]`・`for` 走査・比較・`&s` 全体借用・`s[a..b]` 部分文字列・`&s.bytes` バイト列借用）、`for` 走査中の借用保護、`str` / リテラルから `strview` 仮引数への直接渡し、検証・互換性・文書例を扱う。

### Out of Boundary

`alloc` の確保元実装（`Fixed`・`Heap`・`Block`）の契約変更、`str` への変換や `strview` の保存・返却・型引数化の緩和、`io` モジュールへの依存追加、ユーザー定義のローカル `string.cyt` の上書き、契約に反するラッパーの結果や内容の正当性保証、外部 C によるポインターの不正な保持の検証は扱わない。

### Allowed Dependencies

Rust 側は既存のモジュール解決、反復構文の再解析、ジェネリック関数の単相化、`AllocBindings`、型検査・参照・評価計画・移動解析、`KeepSet`、`CNames`、`str-operations` の C 補助関数群（`cytlus_str`・`cytlus_str_sub`・`cytlus_str_eq`・`cytlus_str_cmp`・`cytlus_str_at_*`・`cytlus_str_bytes`・`cytlus_str_next`）を使う。C 側は既存の標準 C99 以上とプロファイル別の停止経路だけを前提とし、追加の crate・C 標準ライブラリ関数・外部ランタイムは導入しない。

### Revalidation Triggers

- 同梱モジュールの解決順序・`import alloc;` の内部解決を変えたときは、ローカル `string.cyt`・ローカル `alloc.cyt`・未使用時の生成 C 完全一致を再確認する。
- `str` → `strview` の実引数規則・`for` 走査の借用保護・比較の評価順を変えたときは、`str-operations` の既存試験・移動解析・完全式競合・`defer`/`errdefer`/`?` を再検証する。
- `next_char_helper` の生成分岐・`string.String` の内部表現を変えたときは、hosted・freestanding、GCC・Clang・MSVC、ASan・UBSan、固定比較を再実行する。

## Architecture

### Existing Architecture Analysis

現行コンパイラは `parser/traits.rs` で `impl` 内関数の型引数を禁止しているため、`<A: alloc.Allocator>` を取る操作はモジュール関数として提供する。一方で、トップレベルの汎用関数は型推論と単相化を完全に備えており、[`alloc`](../allocator/design.md) の `Block` と `Allocator` trait 上で、作成・伸長・追加・解放を Cytlus 本体として書ける。

また、`str` と `strview` の C 表現は同一の `cytlus_str { const unsigned char *bytes; i64 len; }` である。そのため、`string.String` から `cytlus_str` への1行の変換補助関数 `cytlus_string_view` を設ければ、全体借用・部分文字列・比較・文字走査・1バイト添字・バイト列借用の7経路すべてが既存の `str-operations` の C 補助関数へ接続できる。

### Architecture Pattern & Boundary Map

```mermaid
graph LR
    Load[ModuleInput] --> Bind[StringBindings]
    Bind --> Access[StringAccess]
    Bind --> Coerce[StrViewCoercion]
    Access --> Check[ValidatedProgram]
    Coerce --> Check
    Check --> Keep[StringNeeds]
    Keep --> Names[StringNames]
    Names --> Emit[StringEmitter]
    Check --> Emit
    Emit --> RT[StringRuntime]
```

### Technology Stack

| 層 | 選択 | 制約 |
|---|---|---|
| 公開 API | 同梱 `string` モジュールの `#[move] pub struct String` と公開関数6本 | 同梱元 ID で保護。ローカル `string.cyt` 優先 |
| 操作本体 | `src/stdlib/string.cyt` の Cytlus 関数。停止用の非公開関数 `stop` も通常の Cytlus で書く | 既存の単相化で任意の `Allocator` とラッパーに対応 |
| 意味解析 | Rust 2024 edition、型付き計画（`StringAccess`・`Loan`・`StringComparison`） | 未検証の AST だけで生成を決めない |
| 出力 | C99 以降の単一翻訳単位、内部リンケージ | `cytlus_str` 補助群を再利用。未使用時は生成 C 不変 |

## File Structure Plan

### Directory Structure

| 新規ファイル | 担当 | 責務 |
|---|---|---|
| `src/stdlib/string.cyt` | ModuleInput、StringRuntime | `String` 型、公開関数6本（`create`・`reserve`・`push`・`push_char`・`clear`・`free`）、非公開 `stop` |
| `src/semantic/owned_string.rs` | StringBindings | 同梱 `string` の宣言照合、内部使用の拒否 |
| `src/semantic/owned_string/access.rs` | StringAccess | `.len`・`.capacity`・`[i]`・`&s`・`&s.bytes`・一時値拒否の記録 |
| `src/codegen/owned_string.rs` | StringEmitter、StringRuntime | `cytlus_string_view`・検査付き `next_char` 補助の出力 |
| `src/semantic/owned_string/tests.rs`、`src/codegen/owned_string/tests.rs` | StringBindings、StringAccess、StringEmitter | 型・所有・借用・生成単位の試験 |
| `tests/owned_string.rs`、`tests/owned_string/compat.py`、`tests/owned_string/run.py` | ValidatedProgram、StringEmitter、StringRuntime | CLI・ライブラリ、契約違反ラッパー、両プロファイル、互換比較 |

### Modified Files

| 既存ファイル | 担当 | 変更範囲 |
|---|---|---|
| `src/modules.rs`、`src/source_map.rs`、`src/iterator_syntax.rs` | ModuleInput | `ModuleInput::BundledString` の読込、同梱内 `import alloc;` の直接解決、再解析への由来維持 |
| `src/semantic.rs`、`src/semantic/iterator_for.rs`、`src/semantic/generic_types/instances.rs` | StringBindings | 宣言時と具体化後の `StringBindings` 接続 |
| `src/semantic/typing.rs`、`src/semantic/patterns.rs` | StringBindings、StringAccess、StrViewCoercion | 内部構築・分解・`block` 参照の拒否、`.len`/`.capacity`/`[i]`/`&s`/`&s.bytes`/比較、`str` → `strview` 仮引数渡し |
| `src/semantic/borrow_text.rs`、`src/semantic/range_foreach.rs` | StringAccess | `if let sub = s[a..b]` と `for c in s` の所有文字列対応および一時値拒否 |
| `src/semantic/references.rs`、`src/semantic/evaluation.rs`、`src/semantic/moves/flow.rs` | StringAccess、StrViewCoercion | `for` 走査の `Loan` 保護、比較の `PlaceRead`（フィールド含む）と感受性、評価順計画 |
| `src/types.rs`、`src/validated.rs` | ValidatedProgram | `StringAccess`・`ReferenceArgumentKind`・`SubsliceSource` の型定義と生成前整合検査 |
| `src/reachability.rs`、`src/cnames.rs` | StringNeeds、StringNames | 到達する型・補助関数・停止経路・検査付き `next_char` の収集と決定的命名 |
| `src/codegen.rs`、`src/codegen/strings.rs`、`src/codegen/borrow_text.rs`、`src/codegen/subslices.rs`、`src/codegen/sequencing.rs` | StringEmitter、StringRuntime | `cytlus_string_view` 経由の読み出し・比較・走査・部分文字列・バイト列借用、検査付き `next_char` |
| `docs/LANGUAGE_SPEC.md`、`docs/STD.md`、`README.md` | StringEmitter | 所有文字列の操作、`str` → `strview` 渡し、容量0解放・`defer`/`errdefer`・失敗回復・秘密残存の例 |

## System Flows

### 容量拡張と契約違反ラッパー対策（`reserve` / `push` / `push_char`）

```mermaid
flowchart TD
    Start["reserve(a, s, extra)"] --> CheckNeg{"extra < 0 ?"}
    CheckNeg -- Yes --> OwnerNeg["a.resize(&mut s.block, s.block.len)"]
    OwnerNeg --> TrapNeg["stop(&s.block)"]
    CheckNeg -- No --> CheckOvf{"extra > i64::MAX - s.len ?"}
    CheckOvf -- Yes --> OwnerOvf["a.resize(&mut s.block, s.block.len)"]
    OwnerOvf --> CheckShrink1{"s.block.len < s.len ?"}
    CheckShrink1 -- Yes --> Trap1["stop(&s.block)"]
    CheckShrink1 -- No --> ErrOvf["Err(OutOfMemory)"]
    CheckOvf -- No --> Need["need = s.len + extra"]
    Need --> Enough{"need <= s.block.len ?"}
    Enough -- Yes --> OwnerEq["a.resize(&mut s.block, s.block.len)"]
    OwnerEq --> CheckInv1{"s.block.len < s.len || s.block.len < need ?"}
    CheckInv1 -- Yes --> Trap2["stop(&s.block)"]
    CheckInv1 -- No --> Ok1["Ok(())"]
    Enough -- No --> Target["target = max(min(cap*2, i64::MAX), need)"]
    Target --> Grow1["a.resize(&mut s.block, target)"]
    Grow1 -- Ok --> CheckInv2{"s.block.len < s.len || s.block.len < need ?"}
    CheckInv2 -- Yes --> Trap3["stop(&s.block)"]
    CheckInv2 -- No --> Ok2["Ok(())"]
    Grow1 -- Err --> CheckShrink2{"s.block.len < s.len ?"}
    CheckShrink2 -- Yes --> Trap4["stop(&s.block)"]
    CheckShrink2 -- No --> SameTarget{"target == need ?"}
    SameTarget -- Yes --> Err1["Err(OutOfMemory)"]
    SameTarget -- No --> Grow2["a.resize(&mut s.block, need)"]
    Grow2 -- Ok --> CheckInv3{"s.block.len < s.len || s.block.len < need ?"}
    CheckInv3 -- Yes --> Trap5["stop(&s.block)"]
    CheckInv3 -- No --> Ok3["Ok(())"]
    Grow2 -- Err --> CheckShrink3{"s.block.len < s.len ?"}
    CheckShrink3 -- Yes --> Trap6["stop(&s.block)"]
    CheckShrink3 -- No --> Err2["Err(OutOfMemory)"]
```

すべての経路で、確保元の照合が長さ・増分・空き容量の結果確定より先に走る。`target` による2倍成長が失敗しても、`target > need` なら必要量ちょうど `need` で再試行するため、固定領域の残りを最後まで使い切れる。また `a.resize` から戻った直後に `s.block.len < s.len` を必ず検査するため、契約違反ラッパーが領域を縮小しても範囲外アクセスに進まない。

### `for c in s` 走査と借用保護の寿命

```mermaid
sequenceDiagram
    participant Caller
    participant Flow as MoveFlow
    participant Runtime as ForEach/C
    Caller->>Flow: for c in s { body }
    Flow->>Flow: PlaceRead(s), push Frame(loan = s)
    Note over Flow: body と body 内の defer で s の変更・移動を拒否
    Flow->>Flow: ループ本体の defer を検証後に Frame(loan) を pop
    Note over Flow: 外側の defer free(&mut a, s) やループ後の変更を受理
    Runtime->>Runtime: snapshot = cytlus_string_view(&s) を1回捕捉
    Runtime->>Runtime: index < snapshot.len の間 checked_next_char で復号
```

## Requirements Traceability

| 要件 | 振る舞い | 担当 | 契約 | 検証経路 |
|---|---|---|---|---|
| 1.1, 1.2, 1.3, 1.4 | 容量指定・容量0・確保失敗・負の容量 | StringRuntime、StringBindings | `string.create` | T1・T2 |
| 1.5, 1.6, 1.7 | 容量0を含む解放、移動・後始末・C境界、汎用関数とラッパー | StringBindings、StringRuntime | `string.free`、`#[move]` | T1・T4・T5 |
| 2.1, 2.2, 2.3, 2.4 | 文字列・`char` 追加、伸長、必要量失敗・`i64` 溢れ時の保持 | StringRuntime | `push`・`push_char`・`reserve` | T2 |
| 2.5, 2.6, 2.7, 2.8, 2.9 | 空追加、余裕あり追加、`reserve` の基準・負数・失敗時保持 | StringRuntime | `reserve`・`push` | T2 |
| 2.10, 2.11 | 自己追加・借用元追加の拒否、対数的な再確保回数 | StringAccess、StringRuntime | 参照競合・2倍成長＋フォールバック | T2・T4 |
| 3.1, 3.2 | 失敗分岐なしの全体借用文字列、文字境界検査付き部分文字列 | StringAccess、StringEmitter | `&s`（`strview`）・`s[a..b]` | T3・T4 |
| 3.3, 3.4 | 長さ・1バイト添字・`for` 走査、容量の読み出し | StringAccess、StringEmitter | `.len`・`.capacity`・`[i]`・`for` | T3 |
| 3.5, 3.6, 3.7 | 6演算子比較、`&s.bytes` 全体/範囲と C 境界、容量残部の非露出 | StringAccess、StringEmitter | `cytlus_string_view` | T3・T4 |
| 3.8, 3.9 | `str` への取り出し拒否、一時的な所有文字列と一時構造体フィールドの拒否 | StringBindings、StringAccess | `place_path` 検査 | T1・T3 |
| 4.1, 4.2, 4.3, 4.4 | 借用中・`for` 走査中の保護、別文字列/別フィールド許可、完全式競合、終了時期 | StringAccess | `Loan`・`ReferenceTable` | T4 |
| 5.1, 5.2, 5.3 | UTF-8 不変条件、偽造・分解・内部書換・可変バイト借用拒否、allocator 不要の消去 | StringBindings、StringAccess、StringRuntime | 内部保護・`clear` | T1・T2 |
| 5.4, 5.5 | 契約違反ラッパーでの領域外アクセス防止と停止、読み取り専用への変更拒否 | StringAccess、StringEmitter、StringRuntime | 長さ検査・検査付き `next_char`・可変性 | T1・T5 |
| 6.1, 6.2 | 伸ばさない追加・0/負増分・溢れを含む確保元優先照合、別ラッパー・同一ヒープ許可 | StringRuntime | 同長 `resize` 照合 | T5 |
| 7.1, 7.2, 7.3, 7.4 | `str`/リテラル→`strview` 値渡し、1回評価、保存制限、汎用推論と境界非充足 | StrViewCoercion、StringBindings | `type_argument`・組み込み境界 | T1・T3・T4 |
| 8.1, 8.2, 8.3, 8.4 | 両プロファイル同結果、文書例、未使用時の生成 C 完全一致、既存名の保全 | ModuleInput、StringNeeds、StringNames、StringEmitter | ローカル優先・到達性・固定比較 | T6 |

## Components and Interfaces

| 担当 | 層 | 関連要件 | 入力と依存 | 責務と出力 | 契約 |
|---|---|---|---|---|---|
| ModuleInput | 読込 | 8.1, 8.3, 8.4 | Inbound P0 モジュール探索、External P0 出力環境 | Outbound P0 同梱 `string` 宣言と由来 | API |
| StringBindings | 意味解析 | 1.1, 1.5, 1.6, 1.7, 3.8, 5.2, 7.4 | Inbound P0 同梱元 ID・`AllocBindings` | Outbound P0 保護対象型 | State |
| StringAccess | 意味解析 | 2.10, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.9, 4.1, 4.2, 4.3, 4.4, 5.2, 5.5 | Inbound P0 型・参照・移動・評価計画 | Outbound P0 読み出し計画・`Loan`・競合診断 | State |
| StrViewCoercion | 意味解析 | 7.1, 7.2, 7.3, 7.4 | Inbound P0 仮引数型と実引数式 | Outbound P0 `str` → `strview` 値渡し受理 | API |
| ValidatedProgram | 検証 | 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 5.4 | Inbound P0 意味解析完了モデル | Outbound P0 検証済み計画と整合検査 | API |
| StringNeeds | 到達性 | 5.4, 8.1, 8.3 | Inbound P0 `KeepSet` と到達本体 | Outbound P0 補助関数・検査付き `next_char` 要否 | State |
| StringNames | 命名 | 8.3, 8.4 | Inbound P0 `StringNeeds`・既存名集合 | Outbound P0 衝突しない C 識別子 | State |
| StringEmitter | 生成 | 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 5.4, 8.1, 8.2, 8.3, 8.4 | Inbound P0 計画と名前 | Outbound P0 ビュー変換・操作生成・文書例 | API |
| StringRuntime | 同梱/生成 C | 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 2.11, 5.1, 5.3, 5.4, 6.1, 6.2 | Inbound P0 `Allocator` と `String`、External P0 停止経路 | Outbound P0 確保・伸長・追加・消去・解放・安全復号 | State |

### ModuleInput

- `import string;` はローカルの `string.cyt` があれば常にそちらを読む。存在確認や読み込みの失敗を同梱版で覆わない。見つからないときだけ `ModuleInput::BundledString` を選ぶ。
- 同梱 `string` モジュール内の `import alloc;` は、利用者のディレクトリにローカルの `alloc.cyt` があっても常に `ModuleInput::BundledAlloc` へ解決する（`!active.user_file` の同梱間依存）。ローカル `string.cyt` は通常のユーザーファイルとして扱う。
- `SourceMap` へローダーが付けた `bundled_string_module: Option<ModuleId>` を反復構文の再解析（`iterator_syntax.rs`）以降も維持する。ファイル名や表示パスだけで特権を与えない。

**公開面**（`src/stdlib/string.cyt`）

```cytlus
import alloc;
import std;

#[move] pub struct String {
    block: alloc.Block,
    len: i64,
}

pub fn create<A: alloc.Allocator>(a: &mut A, capacity: i64) -> std.Result<String, alloc.Error>
pub fn reserve<A: alloc.Allocator>(a: &mut A, s: &mut String, extra: i64) -> std.Result<Unit, alloc.Error>
pub fn push<A: alloc.Allocator>(a: &mut A, s: &mut String, text: strview) -> std.Result<Unit, alloc.Error>
pub fn push_char<A: alloc.Allocator>(a: &mut A, s: &mut String, c: char) -> std.Result<Unit, alloc.Error>
pub fn clear(s: &mut String)
pub fn free<A: alloc.Allocator>(a: &mut A, s: String)
```

### StringBindings

- 宣言段階と具体化後の双方で、同梱 `string` モジュールの `String`（`StructId`、`#[move]`、フィールド `block: alloc.Block`・`len: i64`）、公開関数6本を照合する。欠落や型不整合は `import string;` の位置で内部エラーとして打ち切り、連鎖診断を抑える（`AllocBindings` と同一方式）。
- 同梱 `string` モジュールの**外側**からは、`String` のリテラル構築、構造体パターン分解、`s.block` の参照を解決済み `StructId` で拒否する。別名、型引数、`Result` ペイロード、無名関数、未使用関数でも同じ判定を行う。`String` を含む通常のユーザー構造体は全体を分解できる。
- `String` は `block: alloc.Block` と `len: i64` の実フィールドを持つため、`MoveKinds`（非 `Copy`・C 外部 ABI 拒否・配列要素拒否）と `object_size_lower_bound`（18 + 8 = 26 バイト）は既存規則で自動伝播する。組み込み境界 `Copy`・`Eq`・`Ord` はいずれも満たさない。

### StringAccess

- `string` モジュールの外側で `String` に対する読み出しと借用を次のように扱う。すべての入口で `cx.references.place_path(base).is_none()` を検査し、束縛していない一時的な所有文字列（`make().text.len` のような一時的な構造体フィールドを含む）を拒否する。
  - **`s.len`（`i64`）** と **`s.capacity`（`i64`）**：`StringAccess::Length` / `StringAccess::Capacity` として記録する。値であり、代入・複合代入・共有/可変参照の取得を解決済み型と `StringAccess` の `Span` で拒否する（`s.len`・`x.text.len`・`s.capacity`・`x.text.capacity` のすべてに適用）。
  - **`s[i]`（`u8`）**：`StringAccess::Element` として記録し、`str` の添字と同じ整数型・定数負数拒否・動的範囲検査（`0 <= i < s.len`）を適用する。代入・複合代入・参照取得は `str` と同じく拒否する。定数添字でも動的範囲検査を省かない（評価順の退避を保つため）。
  - **`&s`（`strview` 仮引数への全体借用）**：仮引数が `ResolvedType::StrView`（値渡し）かつ実引数が `Expression::ReferenceArgument { access: Shared, place, .. }` で `place` の型が `String` のとき、`ReferenceArgumentKind::OwnedStringView` として受理する。`&mut s` は拒否、`&` なしの `s` は `&s` で借りるよう診断する。`&string.String` 仮引数への `&s` は通常の共有参照のまま、汎用関数の未確定型仮引数 `T` に対しては暗黙の `strview` 化を行わない。`ReferenceArgument` として記録するため、同一呼び出しでの `&mut s` との重なり（`string.push(&mut a, &mut s, &s)`）や別引数での移動（`f(&s, string.free(&mut a, s))`）、完全式内の変更競合は既存の参照・移動検査が自動で拒否する。
  - **`if let sub = s[a..b] { ... } else e { ... }`**：`borrow_text.rs` の `TextSource::Substring` に `String` を追加する。`str` と同じ `i64` 端点検査と `std.SubstrError` 分岐、および `moves/flow.rs` の `Loan` 保護（成功ブロック終了・失敗側解除・`defer` 順序）を適用する。
  - **`&s.bytes` / `&s.bytes[a..b]`**：`typing.rs` の `type_bytes_argument` に `String` を追加する。`&mut s.bytes` は拒否し、共有のみ `ReferenceArgumentKind::OwnedStringBytes` / `SubsliceSource::OwnedStringBytes` として `&[u8]` 仮引数と外部 C 長さ付き引数へ渡す。不正な範囲には `&s.bytes[a..b]`（`str` バイト列）と同じ定数拒否・実行時停止を適用する。
  - **`for c in s { ... }`**：`range_foreach.rs` の `LegacyForEach` と `evaluation.rs` の `ForEachSourcePlan::Text` に `String` を追加し、ループ変数型を `char` とする。`moves/flow.rs` では `source` を `UseMode::PlaceRead` で検査したうえで `Frame { deferred: Vec::new(), loan: Some(Loan { path, name }) }` を積み、ループ本体と本体内の `defer` の間、`s` および重なる場所への変更・可変借用・移動・上書きを拒否する。ループ外で先に登録された `defer string.free(&mut a, s)` は、`return` 時にループの `Loan` フレームが先に pop されるため受理する。
  - **比較（`==`, `!=`, `<`, `<=`, `>`, `>=`）**：`typing.rs` の `text_comparison` に `String` を加え、`str`・`strview`・`String` の任意の組（自己比較 `s == s` を含む）を受理し、`StringComparison` を記録する。`moves/flow.rs` の `infix_operand_modes` では `StringComparison` の所有文字列オペランドを（識別子だけでなく構造体フィールド等も含め）`UseMode::PlaceRead` とする。既存の `operand_mode` は参照の仮引数を除外し、そのままでは `s: &string.String` や `s: &mut string.String` の比較を「参照から移動できない」と拒否するため、所有文字列の比較では参照の仮引数も `PlaceRead` にする。型検査では、構造体を拒否する `report_refused_operands` より先に所有文字列の比較を判定する。`evaluation.rs` では所有文字列を含む比較式を感受的（`sensitive = true`）とし、`f(s == "abc", string.free(&mut a, s))` のような式でも比較結果が先に確定・退避されてから後続引数が評価されるようにする。
  - **移動検査の維持**：`moves/flow.rs` の `aggregate_type` は、構造体に実在しないフィールドを解決情報の欠落とみなし、関数全体の所有検査を黙ってやめる。`s.capacity` と `s.bytes` は実フィールドではないので、`alloc.Block` の長さと同じく、所有に関係しない値（`Some(None)`）として先に判定する。この判定を欠くと、これらを読む関数で二重解放や解放後の使用を受理してしまう。
  - **読み取り専用の保護**：`string.reserve`・`string.push`・`string.push_char`・`string.clear` は `&mut String` を取るため、不変束縛や `&String` 参照引数に対する変更操作は既存の `check_place_update` が拒否する。

### StrViewCoercion

- `typing.rs` の `type_argument` で、仮引数が `ResolvedType::StrView`（値渡し）かつ実引数が `ReferenceArgument` でないとき、`text_operand` の結果が `ResolvedType::Str` なら `ResolvedType::StrView` として受理する（リテラル、変数、関数戻り値、`if` 式等すべて対象）。
- `ReferenceArgument` を作らず `CallOperand::Value` として記録するため、元の `str` 変数を借用せず通常の値渡しと同じ競合規則・左から右の1回評価が適用される。受け手側の仮引数は `ResolvedType::StrView` のままなので、保存・返却・型引数化の禁止は従来どおり維持される。
- 汎用関数の型推論（`declared.ty.contains_unknown()`）ではこの変換を通らず、`str` とリテラルは `str`、所有文字列は所有文字列（移動）として推論される。

### ValidatedProgram

- `StringAccess`（`Length`, `Capacity`, `Element`）、`ReferenceArgumentKind::OwnedStringView`、`ReferenceArgumentKind::OwnedStringBytes`、`SubsliceSource::OwnedStringBytes` を `src/types.rs` に追加する。
- `ValidatedProgram` に `owned_string_type() -> Option<StructId>`、`string_access(BodyId, Span) -> Option<StringAccess>` を追加し、計画の欠落・重複・型不整合があれば生成前に内部エラーで中止する。

### StringNeeds

- `KeepSet::compute_for_entry` に `OwnedStringNeeds` を追加する。
  - `uses_owned_string`：到達する型または本体に同梱 `string.String` が含まれるか。
  - `needs_view_helper`：`OwnedStringView`・`OwnedStringBytes`・`SubsliceSource::OwnedStringBytes`・`String` の添字/比較/部分文字列/`for` のいずれかが到達したか。
  - `needs_checked_next_char`：`uses_owned_string && needs_next_char`（到達時は停止経路 `trap` を残す）。
- 同梱 `string` を使わないプログラムではすべて `false` となり、到達集合に影響しない。

### StringNames

- `CNames` に `OwnedStringNames` を追加する。`uses_owned_string` が `false` のときは識別子を1つも割り当てない。
- `needs_view_helper` が `true` のときだけ `cytlus_string_view`（および引数名 `cytlus_string_value`）を既存名・予約名を避けて決定的に割り当てる。

### StringEmitter

- `String` の構造体定義は通常の `format_struct` で出力する（`alloc.Block` と `i64` の2フィールド）。`String` の型定義の後、利用側の関数の前に `cytlus_string_view` を出力する。
- 各読み出し・借用は `cytlus_string_view(&place)` を経由して既存の `str-operations` 補助関数へ渡す。
  - `s.len`：`place.<len_member>`
  - `s.capacity`：`place.<block_member>.<block_len_member>`
  - `s[i]`：`cytlus_str_at_i64/u64(cytlus_string_view(&place), index)`
  - `&s`（`OwnedStringView`）：`AccessRender::address()` を `cytlus_string_view` に渡して `cytlus_str` を得る（基底を1回だけ評価）
  - `&s.bytes`（`OwnedStringBytes`）：`cytlus_str_bytes(cytlus_string_view(&place))`
  - `&s.bytes[a..b]`（`SubsliceSource::OwnedStringBytes`）：`subslice_base_capture` で `cytlus_string_view(&place)` を `cytlus_str` として捕捉し、既存の `subslice_result` を使う
  - `if let sub = s[a..b]`：`cytlus_string_view(&place)` を `sub.input` に捕捉して既存の `cytlus_str_sub` に渡す
  - `for c in s`：`ForEachSourcePlan::Text` の `snapshot` に `cytlus_string_view(&place)` を捕捉する
  - 比較：`StringComparison` の所有文字列オペランドを `cytlus_string_view(&place)` にして既存の `cytlus_str_eq` / `cytlus_str_cmp` に渡す
- `str` → `strview` 仮引数渡し（要件 7.1）は C 型が同一の `cytlus_str` なので変換コードを追加せずそのまま渡す。

## Data Models

### 所有文字列と不変条件

| 項目 | 生成 C の表現 | 不変条件 |
|---|---|---|
| `string.String` | `struct { cytlus_alloc_Block block; i64 len; }` | `0 <= len <= block.len`。`block.data` は容量0でも常に非 NULL（`alloc.Block` の不変条件）。`block.data[0..len]` は有効な UTF-8 |
| `cytlus_string_view(const String *s)` | `(cytlus_str){ s->block.data, s->len }` | `len` までの範囲のみを公開し、`len..block.len`（容量残部）を露出しない。空でも `bytes != NULL` |

### StringRuntime

#### 停止（`src/stdlib/string.cyt`）

```cytlus
fn stop(b: &alloc.Block) { if b[b.len] == 0 { } }
```

長さと同じ添字は必ず範囲外なので、既存の範囲検査から範囲外の添字と同じ停止処理に入る。専用の識別、計画、本体の差し替えは要らない。表の「停止」もこの関数を使う。

#### 操作別の振る舞い（`src/stdlib/string.cyt`）

| 操作 | 振る舞い |
|---|---|
| `create(a, capacity)` | `a.alloc(capacity)?` で確保（負数は `alloc` が停止、失敗は `Err`）。成功後に `b.len < capacity` なら `stop(&b)`。`String { block: b, len: 0 }` を返す |
| `reserve(a, s, extra)` | 1. `extra < 0`: `a.resize(&mut s.block, s.block.len)` で確保元を先に照合し、`stop(&s.block)` で停止。<br>2. `extra > i64::MAX - s.len`: `a.resize(&mut s.block, s.block.len)` で照合し、`s.block.len < s.len` なら停止、そうでなければ `Err(OutOfMemory)`。<br>3. `need = s.len + extra <= s.block.len`: `a.resize(&mut s.block, s.block.len)` で照合し、`s.block.len < s.len \|\| s.block.len < need` なら停止、そうでなければ `Ok(())`。<br>4. `need > s.block.len`: `doubled = if cap > i64::MAX / 2 { i64::MAX } else { cap * 2 }`、`target = max(doubled, need)` で `a.resize(&mut s.block, target)` を試す。`Err` 時は `s.block.len < s.len` なら停止、`target > need` なら `a.resize(&mut s.block, need)` で再試行する。`Ok` 時は `s.block.len < s.len \|\| s.block.len < need` なら停止 |
| `push(a, s, text)` | `reserve(&mut a, &mut s, text.len)?` を呼ぶ（`text.len == 0` でも確保元照合が走る）。成功後に `0..text.len` を `s.block[s.len + i] = text[i]` でコピーし、最後に `s.len += text.len` を確定する |
| `push_char(a, s, c)` | `c as u32` から UTF-8 バイト長 `size`（1〜4）を求め、`reserve(&mut a, &mut s, size)?` を呼ぶ。成功後に 1〜4 バイトを `s.block[s.len..]` へ書き込み、最後に `s.len += size` を確定する |
| `clear(s)` | `s.len = 0;`（allocator 不要、容量維持） |
| `free(a, s)` | `let String { block: b, len: _ } = s; a.free(b);`（容量0でも `alloc` の `free` で確保元照合と解放を行う） |

#### 検査付き `next_char_helper`（要件 5.4 と要件 8.3 の両立）

- `needs_checked_next_char == false`（同梱 `string` 未使用）：既存の `next_char_helper` を1バイトも変えずに出力する。
- `needs_checked_next_char == true`（同梱 `string` 到達かつ文字走査あり）：`next_char_helper` の先頭バイト `b0 >= 0x80` の経路で、継続バイト数（1〜3）と先頭バイトの範囲（`0xC2..=0xF4`）、各継続バイト読み取り前の `*index >= value.len` 境界、各継続バイトの `(b & 0xC0) != 0x80`、過長形式・サロゲート（`0xD800..=0xDFFF`）・`> 0x10FFFF` を検査し、違反があれば `trap()` を呼ぶ。ASCII（`< 0x80`）の高速経路は変えない。これにより、契約違反ラッパーが `resize` 中に `Block` の内容を不正バイトへ書き換えても、領域外読み取りや不正な `char` の生成を起こさず停止する。

## Error Handling

| 段階 | 対象 | 応答 |
|---|---|---|
| 読み込み・宣言 | ローカル `string.cyt` の読込失敗、壊れた同梱宣言 | `import` 位置で原因を示し生成しない |
| 型・所有・借用 | 偽造、構造体分解、内部フィールド参照、`.len`/`.capacity`/`[i]` への代入・参照、`&mut s.bytes`、読み取り専用への変更、`str` 化、一時値アクセス、借用中・`for` 走査中の変更/解放、自己追加、完全式競合、境界 `Copy`/`Eq`/`Ord` 指定 | 違反位置で既存の診断（または専用の公開操作案内）を出して拒否 |
| 実行時に回復可能 | 確保失敗、`need` ちょうどの伸長失敗、`len + extra > i64::MAX`、対象環境の `size_t` 超過 | `Result::Err(alloc.Error::OutOfMemory())` を返し、内容・長さ・容量を保つ |
| 実行時に停止 | 負の容量/増分、確保元不一致、動的添字/範囲違反、契約違反ラッパーによる領域縮小・容量不足・不正 UTF-8 復号 | 既存の `trap_entry`（hosted は `abort()`、freestanding は `cytlus_trap_handler` 1回呼び出し後に無限ループ）に入る |

## Testing Strategy

各試験は生成 C から期待値を作らず、正常系と違反系を対にして検査する。

### T1 宣言、所有、保護、プロファイル

- CLI とライブラリの両方で、汎用関数からの `Fixed`・`Heap`・ラッパー利用、移動・返却・`defer`・`errdefer`・構造体分解後の解放・解放後の使用・二重解放・C 外部 ABI 持ち出しを検査する。
- 偽造（`string.String { ... }`）、構造体パターン分解、`s.block` 参照、`s.len = 0`・`&s.len`・`s.capacity = 0`・`&s.capacity`・`s[0] = 65`・`&s[0]`・`&mut s.bytes`、読み取り専用束縛および `&string.String` への `push`/`reserve`/`clear`、`str` 化、一時値（`string.create(&mut a, 0)?.len`・`make().text.len`・`show(&make())`・`for c in make()`・`make() == "a"`）、`Copy`/`Eq`/`Ord` 境界への指定をすべて拒否する。
- 無関係な同名型を使うローカル `string.cyt` の対照例は受理する。

### T2 作成、追加、容量拡張、消去

- 容量 0・正・負（停止）・確保失敗（`Err`）・対象環境超過（`Err`）を検査する。
- リテラル、`str`、`strview`、別 `string.String` の追加（空・ASCII・NUL 埋め込み・結合文字・2〜4 バイト UTF-8）、`push_char`（1〜4 バイト境界 `U+0000`, `U+007F`, `U+0080`, `U+07FF`, `U+0800`, `U+FFFF`, `U+10000`, `U+10FFFF`）、`clear` 後の容量維持と再利用を検査する。
- **固定領域フォールバック（H2）：** 容量 24 バイトの固定領域で 18 バイト追加後に 4 バイト追加すると、2 倍（36）失敗後に必要量（22）で成功することを検証する。25 バイト目では `Err` となり内容・長さ・容量が不変であることを検証する。
- **対数成長：** 十分な空きのある確保元で容量 0 から 1 文字ずつ n 回（例：n = 1024）追加し、容量が変わった再確保回数が `O(log2 n)` 以下であることを記録ラッパーで検証する。
- **`reserve` の基準と境界：** 長さ 4・容量 10 で増分 0・増分 6 は容量不変で成功、増分 7 は拡張、負の増分は停止、`i64::MAX - len + 1` はオーバーフロー停止せず `Err` で内容・長さ・容量を保持することを検証する。

### T3 読み出しと `str` → `strview` 共通化

- `&s` の失敗分岐なし `strview` 渡し、`if let sub = s[a..b]`（成功・`OutOfRange`・`NotBoundary`）、`s.len`・`s.capacity`・`s[i]`（正常・定数負数拒否・動的範囲外停止）、`for c in s`（空・NUL・結合文字・4 バイト文字・`break`/`continue`）、6 演算子比較（`str`・`strview`・別 `String`・自己比較 `s == s`・NUL を含む辞書順）、`&s.bytes` と `&s.bytes[a..b]`（空と末尾空範囲の非 NULL・外部 C 長さ付き引数・不正範囲の定数拒否/実行時停止）を検査する。
- 容量残部（`len..capacity`）が添字・スライス・部分文字列・比較・走査から一切読めないことを検査する（`clear` 後の残存データも含む）。
- `str` リテラル・`str` 変数・関数戻り値・`if` 式の `strview` 仮引数渡し、左から 1 回評価、`f(&mut s_str, s_str)` の値渡し規則、受け手側での保存・返却・型引数化拒否、汎用関数での `T = str` / `T = string.String` 推論維持を検査する。

### T4 借用・走査中の保護と評価順

- `&s` 借用中、`if let sub = s[a..b]` 成功ブロック中、`&s.bytes` 借用中、および `for c in s` ループ本体（および本体内 `defer`）での `push`/`reserve`/`clear`/`free`/移動/上書きを、別名や親構造体経由も含めて拒否する。
- 失敗分岐、`for` 終了後、外側に先に登録した `defer string.free(&mut a, s)` があるループ内 `return`、同じ allocator の別 `String` の操作、親構造体の別フィールド更新を受理する。
- `s.len`・`s.capacity`・`s[i]`・`&s`・`&s.bytes`・`&s.bytes[a..b]`・部分文字列・`for`・比較をそれぞれ1つ含む関数で、その後の二重解放と解放後の使用が拒否されることを検査する。`aggregate_type` の判定を外した変異では、この試験が失敗することも確かめる。
- 変数、構造体のフィールド、`&string.String` と `&mut string.String` の仮引数で、6演算子の比較を左右どちらに置いても受理し、比較後も所有を保つ。
- 自己追加（`string.push(&mut a, &mut s, &s)` および `if let v = s[0..1] { string.push(&mut a, &mut s, v)?; }`）を拒否する。
- `f(s == "abc", string.free(&mut a, s))`、`f(s[0], string.free(&mut a, s))` を GCC・Clang の O0/O2 と ASan で実行し、比較・添字が解放より先に評価されて領域外読み取りが起きないことを検証する。

### T5 確保元の対応と契約違反ラッパー

- 異なる固定領域間・固定領域とヒープ間で、容量不足時だけでなく、余裕あり追加・空追加・増分 0・負の増分・`i64` 溢れ・解放のすべてで、状態を変更する前に停止することを検証する。同じヒープの別値・同じ固定領域の別ラッパーでは成功させる。
- 契約違反ラッパーを複数作成して実行する：
  1. `alloc` が要求より小さい `Block` を返す → 停止
  2. `resize` が `Block` を `s.len` 未満へ縮めて `Ok` または `Err` を返す → 停止（範囲外読み書きなし）
  3. `resize` が `Block` の末尾を `0xFF`・サロゲート・過長バイトへ書き換えて返す → `for c in s` で領域外を読まず停止（ASan/UBSan 検出 0）

### T6 互換性、環境、文書、統合

- `allocator` で確立した固定比較（Windows・WSL の 13,590 観測＋`alloc` 入力＋ローカル `string.cyt` 入力）を拡張し、`import string;` を使わない入力で生成 C・ヘッダー・終了値が完全一致することを検証する。`str` → `strview` 拡張で既存の拒否例・文書に変化があれば開始版との差を明示して更新する。
- 固定領域を使う同一操作列が hosted と freestanding で一致し、freestanding でヒープ・標準入出力・ロケールに依存しないことを検証する。
- 文書から抽出した例（作成〜解放、容量 0 解放、`defer`/`errdefer`、失敗回復、`&s.bytes` 出力、秘密残存の注意）を CLI とライブラリの両経路で実行し、通常例に解放漏れがないことを検証する。
- GCC・Clang（C99/C11/C17/C23 × O0/O2）、MSVC、ASan・UBSan、および `pwsh -NoProfile -File tests/run_compact.ps1` を実行して完全ログを保存する。

## Integration & Migration Notes

- `allocator` と同じく、公開前に非公開の試験用入口で型検査・生成・実行試験を固め、全操作と文書例が揃った段階で `import string;` を公開経路へ切り替える。
- `docs/LANGUAGE_SPEC.md` の `strview` 節は、`str` / リテラルを `strview` 仮引数へ直接渡せるようになった変更に合わせて更新し、既存の `str-operations` 仕様からの拡張箇所を明記する。
- 確保元の照合のため、伸ばさない追加でも allocator の `resize` を1回呼ぶ。呼び出しを数えるラッパーでは回数が増えることを `docs/STD.md` に書く。
- 同梱 `string` は常に同梱 `alloc` を使う。利用者が自分の `alloc.cyt` を置いた場合、その `alloc.Allocator` は同梱版とは別の trait なので `string` の操作には渡せない。このことも `docs/STD.md` に書く。
- `clear` や `free` は中身をゼロ消去しないため、秘密情報を扱う場合の注意を `docs/STD.md` へ明記する。
