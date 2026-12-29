# ジェネリックなスライス引数と走査の調査記録

## 進め方

既存機能の拡張なので、公開仕様の調査は行わず、現行コードの読解と使い捨ての試作で確かめた。試作は `c4e7d64` から作り、9ファイル・166行の追加で要件1から3の代表例を動かした。試作のコードは取り込まない。新しい依存は要らない。

## 現行コンパイラで確かめた事実

| 事実 | 設計への影響 |
|---|---|
| 依存する要素型を拒否しているのは `SymbolicType` の束縛と妥当性検査の2か所だけ。外すと、型引数を明示した呼び出しは具体化まで進む | 具体化と生成Cの型の仕組みは既存のものを使う |
| 型推論の照合・置換・包含判定は固定長配列と名前付き型だけをたどる。`&xs` や `&a[i..j]` を値の場所として調べるため、推論できないか、誤った診断になる | 推論の段階で、貸し出すスライスの型を求める経路が要る |
| 移動解析の `aggregate_type` は、添字の基底が固定長配列のときしか要素型を返さない。拒否だけを外すと、`Copy` のない `T` の `let v = xs[0];` と `xs[0] = v;` が受理された | スライスの要素も移動解析の対象にする。変異試験で守る |
| 推論で `T = Unit` になると、具体化後の `&[Unit]` が評価計画の内部検査で異常終了した。`&T` は置換後の位置を検査して診断している | 同じ検査をスライスの要素にも広げる |
| 評価計画は、限られた役割を除いてスライスを一時変数に置くことを禁じる | 走査は控えを取らず、仮引数を直接読む |
| 生成Cのスライスの長さは `int64_t` で、常に非負。`uint64_t` の添字と比べると `-Wsign-compare` の警告になる | 走査の添字は `int64_t` にする |
| 所有配列の走査中の保護（`Loan`）は場所だけを見る。スライス引数を対象に加えると、代入・複合代入・可変借用・`defer`・入れ子の走査の9例をすべて既存の診断で拒否した | 新しい保護の仕組みは作らない |
| `&s.bytes` を推論に使う変更をすべての仮引数に適用すると、`fn f<T>(a: T, b: T)` の診断など既存の4試験が壊れた | スライスの仮引数だけに適用する |

固定長配列の参照で確かめた境界は次のとおり。`T` に `Copy` がなくても、`Tag<T>`（`T` を格納しない構造体）の要素は読み取りも走査もでき、`P<T>` の要素のコピー可能なフィールドも読める。`T`、`[T; 2]`、`std.Option<T>` の要素は、読み取り・代入・走査のどれも拒否する。要件1.3と1.4はこの境界に合わせた。

## 既存の試験への影響

試作でライブラリの単体試験2,241件を実行し、2,236件が成功、5件が失敗した。5件はすべて、今回の要件で受理に変わる入力を「拒否」と期待している。

- `builtin_bounds_tests::copy_guarantees_preserve_type_formation_and_concreteness_restrictions`
- `generic_types::uses::tests::symbolic_slice_binding_and_substitution_preserve_both_access_permissions`
- `mutable_array_slices::mutable_slice_eligibility_and_readonly_restrictions_are_not_weakened`
- `iterator_for::tests::declaration_typing_classifies_visited_non_range_sources`
- `iterator_for::tests::slice_value_diagnostic_is_preserved_alongside_iterator_diagnostics`

影響が見込まれる統合試験3本も実行した。`tests/iterator_for.rs` は全9件が成功した。次の3件は、依存する要素型の宣言を拒否と期待しているため失敗した。

- `tests/readonly_array_slices.rs` の `invalid_slice_declarations_report_at_the_declaration` と `concrete_calls_cannot_erase_slice_element_parameter_dependencies`
- `tests/unit_type_arguments.rs` の `unit_storage_keeps_reference_and_function_type_restrictions`

`tests/` にある `.cyt` 1,273件を、開始版 `c4e7d64`（コンパイラは `1860f99` と同じ）と試作のhosted出力・freestanding出力で1件ずつ比べた。どちらの出力でも、終了値か出力が変わったのは、スライスの走査を拒否する入力 `tests/iterator_for/compat/slice_foreach.cyt` の1件だけだった。この入力の期待値は `tests/iterator_for/compat/inventory.json` にある。ヘッダーの比較、ほかの統合試験、WSLとMSVCは試作では実行していない。

## 検討した案

### 走査の生成方法

| 案 | 判断 |
|---|---|
| A. 所有配列と同じ計画を使い、ポインターと長さの組を一時変数に写す | 評価計画の禁止を緩める必要がある。写しに意味はない |
| B. スライス専用の計画を加え、仮引数を直接読む | 採用。スライスの仮引数は再代入できないので、控えがなくても先頭と長さは変わらない |
| C. 区間の `for` と添字に書き換える | 毎回の境界検査が残り、`Copy` の診断位置も変わる |

### 走査中の書き換え

固定長配列は開始時に全体を写すので、走査中の書き換えが後の要素に影響しない。スライスは長さが実行時に決まり、写すには隠れた確保が要る。書き換えを許して実際の値を読む案は、同じ `for` の書き方で固定長配列と結果が変わる。所有配列と同じく拒否する。

### 推論で要素型を求める場所

本番の検査（`type_slice_argument`）は期待する型を必要とするので、推論の段階では使えない。基底・端点・要素型を求める部分だけを取り出し、両方から使う。本番の検査をそのまま推論にも使うように `destination` を任意にする案は、1つの関数に2つの役割を持たせるので採らない。

## 設計のまとめ

- **一般化**: 要件2の推論と要件3の走査は、どちらも「場所から貸し出すスライスの要素型を求める」処理を要する。要素型の取り出しを1つの関数にまとめる。
- **既存の採用**: 具体化、生成Cの型、借用の競合、境界検査、走査中の保護、`Copy` の判定は既存のものを使う。
- **簡素化**: 新しいモジュール、診断文、C の補助関数は加えない。

## 参照した資料

- [読み取り専用スライス](../readonly-array-slices/requirements.md)、[可変スライス](../mutable-array-slices/requirements.md)、[所有配列の設計](../owned-array/design.md)
- 手順は `kiro-spec-design` の探索（拡張向け）・統合・レビューの各規則に従った。
