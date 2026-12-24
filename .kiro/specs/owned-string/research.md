# 所有する文字列の調査記録

対象は `main` の `3891b04`（2026-12-24、Windows）。[要件の草案](requirements.md)の根拠。

## 今の言語だけで書いた試作

`alloc.Block` と使用バイト数を持つ move 型を、コンパイラを変えずに書いた（[text.cyt](prototype/text.cyt)、[main.cyt](prototype/main.cyt)）。日本語、4バイト文字、ASCII を順に追加し、ヒープと固定領域の両方で同じ23バイトになった。GCC・Clang の C99 で終了値0、`-Wall -Wextra` の警告なし、AddressSanitizer と UndefinedBehaviorSanitizer でも検出なし。

```powershell
cytlusc .kiro/specs/owned-string/prototype/main.cyt > main.c
gcc -std=c99 main.c -o main.exe
./main.exe   # 23バイトの文字列を2回出力し、終了値0
```

| 調べた点 | 結果 | 要件への影響 |
|---|---|---|
| 作成、伸長、`str`・`strview`・`char` の追加、`defer` での解放 | 動く | 確保と後始末には新しい仕組みが要らない |
| allocator を操作ごとに渡す、`Own<A>` に保持する | どちらも動く | 操作ごとに渡す形を基本にする。保持したい利用者は自分で包める |
| 読み出し | `strview::from_utf8` を毎回呼び、起こらない失敗側も書く必要がある | 要件3.1 |
| 利用者による組み立てと、バイト列・使用バイト数の書き換え | 受理される。フィールドを非公開にする手段がない | 要件5.2。`alloc.Block` と同じく型を ID で保護する必要がある |
| 自分から借りた文字列を自分に追加する | 既存の借用検査が拒否する | 要件2.10に新しい検査は要らない見込み |
| 別の所有文字列から借りて追加する | 動く | 要件4.2 |
| `str` のリテラルを `strview` の仮引数に渡す | ``expected `strview`, found `str` `` で拒否 | 追加の関数が `str` 用と `strview` 用の2つ要る。要件7で解消する |
| `strview` を `str` として返す・渡す | 拒否 | 解放後の領域を指す `str` は作れない。要件3.8 |
| 容量が足りているときに別の allocator を渡す | 気づかずに成功する。`resize` を呼ばないため | 伸ばす必要が出たときだけ停止する不安定な誤りになる。要件6.1 |
| `alloc.Block` を `io.sprintf` の出力先に使う | 動く | 書式付きの追加は後の仕様に分けられる |

## 毎回の UTF-8 検査の費用

600,000バイトの文字列を100回検査して30ミリ秒だった（GCC `-O2`）。検査を省く理由は速さではなく、起こらない失敗側を書かずに済むことにある。

## 設計へ渡す点

- 置き場所と名前。`alloc` に加えるか、別の同梱モジュールにするか。後者なら、利用者の同名ファイルが優先される。
- 本体を Cytlus で書き、型の保護だけをコンパイラに加える方法。試作の大部分をそのまま使える可能性がある。
- 全体を `strview` として貸す書き方。ブロックを `&b` で `&[u8]` に貸すのと同じ形が候補になる。
- 確保元の照合を、伸ばさない追加でも行う方法。同じ長さへの `resize` で照合できるが、ラッパーの呼び出し回数が増える。
- `str` を `strview` の仮引数に渡す変更は、`str-operations` で定めた規則を広げる。既存の拒否例の試験と文書を更新する必要がある。
- 試作の `t.used + extra` と `t.block.len * 2` は通常の算術なので、桁あふれすると `Result::Err` を返さずに実行時停止する。要件2.4・2.9を満たすには、符号付きオーバーフロー前に飽和または検査して `Err` へ倒し、2倍伸長に失敗したら必要量ちょうどで再試行する必要がある。
- 契約に反するラッパーが `resize` 中に `alloc.Block` の内容を書き換えたり縮小したりすると、UTF-8 復号（`next_char_helper`）が長さ検査なしで領域外を読む危険がある（要件5.4）。`resize` の戻りで長さと内容の不変条件を守る仕組みを設計で決める必要がある。

## 設計時の調査（2026-12-24）

[設計書](design.md)の判断に使った現行コンパイラ（`d14c044`、PR #22 統合後）の確認結果を記録する。

### 既存処理との接続

| 確認した箇所 | 確認結果と設計への反映 |
|---|---|
| `src/parser/traits.rs` の `parse_impl_function` | `impl` 内関数の型引数は構文で禁止（`impl functions cannot declare type parameters`）。allocator を取る操作はモジュール関数として提供する |
| `src/modules.rs` の `load_import`・`BundledAlloc` | ローカル優先の仕組みを `ModuleInput::BundledString` へ踏襲。同梱 `string` 内の `import alloc;` はローカル `alloc.cyt` に乗っ取られないよう同梱 `alloc` へ直接解決する |
| `src/semantic/typing.rs` の `type_argument`（3217行付近） | `declared.ty == ResolvedType::StrView && passing == Value` の専用入口が既にある。ここに `str` 値渡しと `&s` 全体借用を接続でき、汎用関数の型推論（`contains_unknown()`）を乱さない |
| `src/semantic/moves/flow.rs` の `ForEach`・`infix_operand_modes` | `LegacyForEach` は現在 `Loan` を積まないため、所有文字列の `for` 走査には `Loan` フレームを追加する。`infix_operand_modes` の `operand_mode` は現在 `Identifier` のみ `PlaceRead` なので、所有文字列比較ではフィールド等も含め `PlaceRead` に広げる |
| `src/semantic/evaluation.rs` の `ForEachSourcePlan::Text` | `cytlus_str` を1回スナップショットして文字走査する計画が既にある。`cytlus_string_view(&s)` でそのまま接続できる。所有文字列の比較は解放より先に確定させるため感受的（`sensitive = true`）とする |
| `src/codegen/strings.rs` の `next_char_helper` | 現在は UTF-8 妥当性を前提に継続バイトの境界検査を行わない。同梱 `string` 未使用時の生成 C を変えないため、`uses_owned_string && needs_next_char` のときだけ境界＋UTF-8 スカラー値検査付き `next_char_helper` を出力する |

### 設計判断と代案

- **同梱モジュールの分離（`import string;`）**。`alloc` へ追加する案では全関数に `string_` 接頭辞が必要になり、既存の `import alloc;` 入力への影響も増える。独立モジュール `string` と型 `string.String` にすることで API を簡潔に保ち、未使用時の生成 C 完全一致を自明にした。
- **Cytlus 本体 + 最小の補助関数**。`string.String` は実フィールド `block: alloc.Block, len: i64` を持ち、作成・伸長・追加・消去・解放を `src/stdlib/string.cyt` の Cytlus 汎用関数で書く。これにより既存の単相化で任意の `Allocator` とユーザー定義ラッパーに対応でき、C 生成側の追加は `cytlus_string_view`・検査付き `next_char_helper` の最小構成に抑えられる。
- **2倍成長＋必要量フォールバックと確保元優先照合**。`reserve` の全経路で確保元照合を先に行い、2倍成長が失敗して `target > need` なら `need` で再試行する。固定領域を最後まで使い切れ、十分な空きがあるときは `O(log2 n)` 回の再確保に収まる。
- **全体借用の構文（`&s`）**。`strview` 仮引数へ所有文字列を渡すときは `&s` と明示する。`alloc.Block` の `&b` → `&[u8]` と構文が一貫し、`ReferenceArgument` として記録することで自己追加 `string.push(&mut a, &mut s, &s)` や別引数移動との競合が既存検査でそのまま拒否される。

## 設計レビュー（2026-12-24）

設計 `46800d9` を Opus がレビューし、条件付きで可とした。次の点を設計に反映した。所有文字列は未実装なので、`alloc.Block` とコードの読み取りで確かめた。

| 確認した点 | 結果 | 対応 |
|---|---|---|
| 実フィールドではない `s.capacity`・`s.bytes` と移動検査 | `aggregate_type` が関数全体の検査をやめる。`alloc.Block` の長さに入れてある対策だけを外すと、`b.len` を読んだ後の二重解放を受理した | 先に値として判定し、変異を含む試験を加える |
| 参照の仮引数の比較 | `operand_mode` が参照の仮引数を除外し、値の使用として扱う。移動の診断になる（コードの読み取り） | 参照の仮引数も読むだけとして扱う |
| 停止専用の関数 | `if b[b.len] == 0 { }` が GCC・Clang の C99、O0・O2、`-Wall -Wextra -Werror` で警告なしに停止した | コンパイラ側の `leaf_trap` をなくす |
| 桁あふれ、2倍の伸長の再試行、照合の順序、契約に反するラッパー | 抜けは見つからなかった | 変更なし |
