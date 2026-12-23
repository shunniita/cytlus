# メモリ確保の調査記録

対象は `main` の `94670d9`（2026-12-23、Windows、GCC）。[要件の草案](requirements.md)の根拠。

## 試作の結果

C の補助関数でアドレスを `u64` として受け取り、trait の allocator、move 型のブロック、伸びるバッファを今の言語だけで書いた（[heap_buffer.cyt](prototype/heap_buffer.cyt)、[shim.c](prototype/shim.c)）。20回の追加で伸長が成功し、5,000回の追加では途中で確保に失敗する。どちらも終了後の生存数は0。

```powershell
cytlusc .kiro/specs/allocator/prototype/heap_buffer.cyt > heap_buffer.c
gcc -std=c11 heap_buffer.c .kiro/specs/allocator/prototype/shim.c -o heap_buffer.exe
./heap_buffer.exe   # 終了値0
```

| 調べた点 | 結果 | 要件・設計への影響 |
|---|---|---|
| `trait Allocator` を境界にした汎用関数、`&mut a` の転送、`a.alloc(n)?` | 動く | 関数ポインターの一般化を待たずに trait で表せる |
| `&mut Block` 越しの伸縮（`a.resize(&mut s.block, n)?`） | 動く。copy 可能なフィールドの書き換えなので許される | 伸縮はブロックをその場で更新する形にする |
| `&mut` 越しに新しいブロックで置き換える | `cannot replace a move field` で拒否 | 「新しいブロックを返す」形の伸縮は `owned-string` で使えない |
| `defer buf_free(&mut a, s)` を登録した後の `push(&mut a, &mut s, v)?` | 動く。失敗して抜けても解放される | 解放は `defer` で書ける |
| `errdefer a.free(b)` と成功時の `Ok(b)` | 動く。両経路とも生存数0 | 確保して返す関数を書ける |
| 構造体からブロックだけを取り出す | `a.free(s.block)` は拒否。`let Buf { block: b, used: _ } = s;` なら動く | 文書で分解の書き方を示す |
| ブロックを放置する、上書きする | 受理され、1個漏れる | 決定待ちの2 |
| 同じアドレスから2個目の `Block` を組み立てる | 受理される。フィールドの非公開指定がない | 要件5.4には、利用者が組み立てられない組み込みの型が要る |
| 不透明型 `extern "C" type` を構造体に入れる | `struct fields cannot contain opaque handle values` で拒否 | 不透明型のままでは伸びるバッファを作れない |
| 確保した領域を `&mut [u8]` として渡す | 手段がない。試作では1バイトごとに C を呼んだ | 要件4が本仕様で新しく作る中心部分 |
| 1つの式で `f(&mut a) + f(&mut a)` | 既存の完全式の規則で拒否。文を分ければ動く | 文書に書く。規則は変えない |

## 借用中の保護

ブロックを固定長配列のフィールドで代用し、`if let t = strview::from_utf8(&s.block.bytes[0..s.used])` の成功ブロックで確かめた。

| 操作 | 結果 |
|---|---|
| `a.resize(&mut s.block, 8)`、`h.free(b)`、`b = Block { ... }` | ``cannot change, mutably borrow or move this place while `t` borrows it`` |
| 重ならないフィールドの更新 `s.used = 2` | 受理 |
| 同じ呼び出しに `&mut b.bytes` と `&mut b` | 重なる参照として拒否 |

ブロックのバイト列を、`&s.bytes` と同じく「ブロックの場所の一部」として扱えば、要件4.3と4.4に新しい借用検査は要らない見込み。組み込み型での確認は設計で行う。

## 固定領域

- Cytlus の構造体に配列を持たせ、位置と長さだけのブロックを切り出す形は今でも動く。ただし読み書きのたびに allocator の配列が要るので、`malloc` 版と同じ型にできず、文字列を読むだけの関数にも allocator を渡すことになる。
- 配列へのアドレスをブロックに持たせると、構造体をコピー・移動したときや関数を抜けたときに無効な記憶域を指す。Cytlus には可変の大域変数がないので、終了まで残る領域をどう宣言するか（C 側の静的配列を受け取る、専用の宣言を加えるなど）は設計で決める。

## 設計へ渡す点

- 同梱する場所。std に `impl` を足すと `cytlus_impl_fn_N` の番号がずれる（ロードマップの技術的負債）。`bytes` のような別モジュールなら、同じ名前の利用者のファイルが優先される。
- 利用者の C 関数から、組み立てを許さないブロックをどう受け取るか（要件1.4と5.4の両立）。
- 0で埋める処理をどこで行うか。利用者の allocator に任せると要件2.1を保証できない。
- 境界は型引数付きの構造体に書けない（`struct Own<A: Allocator>` は構文エラー）。allocator を中に持つ文字列型は作れないので、`owned-string` の各操作は allocator を引数に取る。
