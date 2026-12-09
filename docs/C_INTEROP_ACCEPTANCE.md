# C連携の合格条件

Cytlusから合格用Cライブラリを直接呼び出し、ライブラリの中からもCytlusの公開関数を呼び出せることを確かめる。宣言は [cia.h](../tests/c_interop/library/cia.h) と [cia_export.h](../tests/c_interop/library/cia_export.h) にある。宣言と以下の振る舞いを変更する場合は、[C連携の合格条件の仕様](../.kiro/specs/c-interop-acceptance/design.md) を改訂し、承認を得る。

## Cライブラリの振る舞い

| API | 振る舞い |
|---|---|
| `cia_checksum` | `data[0..len)` の各バイトを足し、`unsigned int` の範囲で折り返した和を返す。`len` が0なら読み取らずに0を返す。バッファを借りる期間は呼び出し中だけ。 |
| `cia_fill_letters` | `out[0..len)` に `'a'` から `'z'` までを繰り返し書き、`len` を返す。書き込むのは指定範囲内だけで、バッファを借りる期間は呼び出し中だけ。 |
| `cia_counter_new` | 0以上の `initial` でカウンターを作り、その所有権を呼び出し側へ渡す。`initial` が負、またはメモリを確保できなければ `NULL` を返す。負の値で失敗を再現できる。 |
| `cia_counter_add` | カウンターを可変で借用し、`delta` を足した値を返す。結果が `int` の範囲に収まる入力に限る。 |
| `cia_counter_get` | カウンターを読み取り用に借用し、現在の値を返す。 |
| `cia_counter_free` | カウンターの所有権を受け取り、解放する。引数が `NULL` なら何もしない。 |
| `cia_counter_live` | 生成済みで未解放のカウンターの数を返す。 |
| `cia_divide` | 成功時は0を返し、0に向けて丸めた商を `*quotient` に書く。分母が0なら1、`INT_MIN / -1` なら2を返す。どちらの失敗でも `*quotient` は呼び出し前の値を保つ。 |
| `cia_scale` | `value * factor` を `double` で返す。 |
| `cia_count_up` | `from` 以上 `to` 未満の整数を昇順に `visit(i, user_data)` に渡し、呼んだ回数を返す。`visit` が0以外を返したら、その呼び出しを数えて止まる。`from >= to` なら0回。`to - from` は `int` の範囲に収まる必要がある。`user_data` は呼び出し中だけ使い、戻った後は保持しない。 |
| `cia_set_handler` | 次の `cia_dispatch` で使う関数を保存する。`NULL` を渡すと登録を解除する。 |
| `cia_dispatch` | 保存済みの関数に `event` を渡し、その戻り値を返す。未登録なら-1を返す。 |
| `cia_apply_transform` | Cytlusの `cytlus_transform(value)` を呼び、その結果に1を足して返す。`cytlus_transform` の結果が `INT32_MAX` になる入力は契約の対象外。 |

## Cytlusとの対応

| 仕様 | 必要な対応 |
|---|---|
| `c-scalar-types` | Cの `int`、`unsigned int`、`size_t` を外部関数の引数と戻り値に使う。可変参照で `cia_divide` に `int *` を渡す。 |
| `c-float-boundary` | `cia_scale` の引数と戻り値で `f64` を `double` として受け渡す。 |
| `opaque-handles` | 中身のない `cia_counter` の所有権を生成と破棄で移し、借用を `const cia_counter *` または `cia_counter *` として渡す。生成時の `NULL` を `Option` で受け取る。 |
| `c-buffers-and-strings` | `&[u8]` を `const unsigned char *` と `size_t` の組、`&mut [c_char]` を `char *` と `size_t` の組で渡す。呼び出し側は長さを指定しない。 |
| `c-callbacks` | トップレベルの `fn` をCの関数ポインターとして渡す。呼び出し中のコールバックでは `void *user_data` を `&mut T` として受け渡し、Cの宣言と合う入口をコンパイラが生成する。保存するコールバックには状態を持たない関数を渡す。登録解除はC側のAPI契約に含まれる。 |
| `export-headers` | `#[export] fn cytlus_transform(value: i32) -> i32` のC宣言を `cytlus_exports.h` に生成する。 |

## シナリオの状態

| シナリオ | 有効化する仕様 | 状態 |
|---|---|---|
| `export_handwritten` | なし | 退役 |
| `export_generated` | `export-headers` | 必須 |
| `buffer_checksum` | `c-scalar-types` `c-buffers-and-strings` | 必須 |
| `buffer_fill_letters` | `c-scalar-types` `c-buffers-and-strings` | 必須 |
| `handle_lifecycle` | `c-scalar-types` `opaque-handles` | 必須 |
| `handle_create_failure` | `c-scalar-types` `opaque-handles` | 必須 |
| `error_code_success` | `c-scalar-types` | 必須 |
| `error_code_failure` | `c-scalar-types` | 必須 |
| `double_scale` | `c-float-boundary` | 必須 |
| `callback_during_call` | `c-scalar-types` `c-callbacks` | 必須 |
| `callback_stored` | `c-scalar-types` `c-callbacks` | 必須 |

## 後続仕様の完了時

1. [完了の記録](../tests/c_interop/completed-specs.txt) に仕様名を1行追加する。シナリオが必要とする仕様がすべてそろったら、同じ変更で表の状態を「必須」にする。
2. `export-headers` の完了時は `export_handwritten` を「退役」、`export_generated` を「必須」にする。生成したヘッダーを使うビルドが通り、そのヘッダーを除くとビルドが失敗することを確かめる。
3. 標準検証とCIの全構成で新たに必須となったシナリオが通ってから、仕様を完了とする。保留のシナリオが成功した場合や、表と記録が食い違う場合もランナーは失敗を報告する。失敗した段階のログは `target/test-logs/c-interop/` に残る。
