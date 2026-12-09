# checked_shl / checked_shr の要件 (`checked-shifts`)

## 目的・対象範囲と境界

同じ固定幅整数型の 2 値から左シフト（`checked_shl(a, b)`）および右シフト（`checked_shr(a, b)`）を計算し、標準 `std.Option<T>` で返す組み込み演算を追加する。範囲外シフト量でも実行時に停止せず `None()` を返せるようにする。[明示的折り返し演算の要件 1.12](../explicit-wrapping-operations/requirements.md#requirement-1-演算の導入と受理する型) が定めた `checked_*` の未定義関数扱いを、`checked_shl` と `checked_shr` に限り置き換える。[既存の検査付き剰余の要件](../checked-remainder/requirements.md)・[整数シフトの意味論](../integer-shift-semantics/requirements.md) と整合させる。

本機能の仕様・実装・検証結果は継続実施の委任に基づく仮決定（`human_reviewed: false`）であり、正式な人間承認、push、マージ、公開は保留とする。

次の項目は対象外とし、既存規則を変更しない:
- `wrapping_shl` / `wrapping_shr`、および未実装の他 `checked_*`（例: `checked_pow`）・未実装の `saturating_*` の導入
- 裸の `<<` / `>>` の型規則・診断・停止意味論、および既存の `checked_add`・`checked_sub`・`checked_neg`・`checked_mul`・`checked_div`・`checked_rem` の振る舞い
- 定数文脈（`const` 初期化式、`const fn` 本体、`[T; 式]` 配列長）での `checked_*` 呼び出し許可

## 要件一覧

### Requirement 1: 呼び出しと標準型

1. When 呼び出すファイルが同梱 `std` を直接 `import std;` し、同じ固定幅整数型の 2 値を `checked_shl(a, b)` または `checked_shr(a, b)` に渡す場合、the Cytlus compiler shall 同じ整数型 `T` の `std.Option<T>` を返す。対象は `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` の全 8 型。
2. If 修飾なしの組み込み呼び出し `checked_shl(...)` / `checked_shr(...)` が Req 2.2 の直接 `import` の検査に進み、呼び出すファイルが同梱 `std` を直接 `import` していない場合、the Cytlus compiler shall 呼び出し識別子位置で同梱版の直接 `import` を求める既存診断を出し、C を出力しない。完全一致するローカル `std.cyt` が選ばれた場合および別ファイル経由の間接 `import` の場合も同じとする。
3. When 結果を標準 `std.Option<T>` として束縛・引数渡し・戻り値返却・`match`・後置 `?` の対象にする場合、the Cytlus compiler shall 同じ型引数で具体化した同梱 `std.Option<T>` と同一型として扱い、同名の利用者定義 `Option<T>` 型との暗黙変換を行わない。
4. If `checked_shl` / `checked_shr` を呼び出さず値参照する場合、`std.checked_shl(1, 2)` 等のように修飾付きで呼び出す場合、明示型引数付きで呼び出す場合（例: `checked_shl::<i32>(1, 2)`。定数文脈では、明示型引数の拒否で検査を終え、直接 `import` の診断は出さない）、または定数文脈（`const` 初期化式、`const fn` 本体、固定長配列の長さ式）で呼び出す場合、the Cytlus compiler shall 既存の名前解決・組み込み演算・定数文脈の呼び出し解決および構文の拒否規則どおりに診断し、C を出力しない。定数文脈以外の修飾付き呼び出しは既存の修飾名解決に従い、`std` が未 import なら受け手の `std` に `` undefined variable `std` `` を、同梱 `std` を import 済みなら関数名に未定義関数の診断を出す。同梱 `std` を直接 import していない `const fn` 本体での無修飾の呼び出しでは、未定義の定数関数の診断に続き、同じ呼び出し識別子に同梱版の直接 import を求める診断も出す。

### Requirement 2: 実引数の型と静的診断

1. When 一方の引数が型未確定の整数式でもう一方が確定した整数型 `T` の場合、the Cytlus compiler shall もう一方の型 `T` で未確定側を確定する。両引数が未確定の場合は、呼び出し位置が期待する型が整数型の同梱 `std.Option<T>` であれば `T` を用い、期待型がない場合やそれ以外の型（同梱 `std.Option<bool>`・`std.Option<str>`・`std.Result<...>`・利用者定義型・数値型・後置 `?` の対象として値期待を受けない文脈等）である場合は既定の `i32` を用いる。
2. When 定数文脈以外で `checked_shl` / `checked_shr` の呼び出しを検査する場合、the Cytlus compiler shall 呼び出し解決、明示型引数の拒否、同梱 `std` の直接 `import`、実引数の個数、実引数の型の順に判定する。呼び出し解決では予約名として拒否済みの宣言も扱い、修飾なしの組み込み呼び出しとして解決した場合に後続の検査へ進む。先の段階で拒否した場合は、同じ呼び出しに対する後続の検査による診断を重ねず、C を出力しない。実引数の式そのものに対する独立した診断（例: `checked_shl::<i32>(missing)` の `missing` の未定義診断）は既存どおり出す。実引数が 2 個でなければ呼び出し識別子に診断を出す。実引数が非整数型（`bool`、`f32`、`f64` 等）か、両実引数の整数型が一致しなければ、既存の `checked_*` 規則に従い違反した実引数に診断を出し、暗黙の整数変換を行わない。定数文脈は Req 1.4 に従う。同梱 `std` を直接 import していない `const fn` 本体での無修飾呼び出しでは、同項に定める2件の診断を出す。
3. If リテラル（単項 `-` 付きリテラル含む）が決定した整数型 `T` の表現範囲を超える場合（例: `checked_shl(1u8, 256)`）、または符号なし型として確定した引数へ単項 `-` を適用した場合（例: `checked_shl(1u8, -1)`）、the Cytlus compiler shall 既存の値域・符号なし単項負号の診断を出して C を出力しない。

### Requirement 3: シフト計算結果・範囲外 `None()`・評価順・停止入口非依存 C 生成

1. When 第 2 引数（シフト量 `b`）が `0 <= b < W`（`W` は型 `T` のビット幅 8, 16, 32, 64）の範囲にある場合、the Cytlus compiler shall 次を下位 `W` ビット 2 の補数表現で計算し、`std.Option::<T>::Some(val)` を返すプログラムを生成する:
   - `checked_shl(a, b)`: `a` の下位 `W` ビットを `b` ビット左へ論理シフトし、押し出された上位ビットを捨てた下位 `W` ビットを型 `T` の値として返す。第 1 引数が負でも受理し、符号ビットの変化や上位ビットの消失で停止せず折り返す。例: `checked_shl(-7i8, 7)` は `Some(-128i8)` を返す。
   - `checked_shr(a, b)`: 符号なし型では上位へ 0 を埋める論理右シフト、符号付き型では符号ビットを複製し負の無限大方向へ丸める算術右シフトを行う。例: `match(checked_shr(-5i8, 1)) { std.Option::Some(value) => value == -3i8, std.Option::None() => false }` は `true` になる。`checked_shr(-128i8, 7)` と `checked_shr(127i8, 7)` の `Some` の値はそれぞれ `-1i8` と `0i8` になる。
2. If Req 2.3 の型範囲検査を通過した上でシフト量 `b` が範囲外（符号付き型では `b < 0` または `b >= W`、符号なし型では `b >= W`）となる場合、the Cytlus compiler shall リテラル・定数式・実行時値のいずれで与えられた場合もコンパイルエラーや実行時停止を起こさず、`std.Option::<T>::None()` を返すプログラムを生成する。
3. When `checked_shl` / `checked_shr` の呼び出しを評価する場合、the Cytlus compiler shall 第 1 引数を評価してから第 2 引数を評価する順で各引数を 1 回ずつ評価する。いずれかの引数の評価中に停止または `?` による早期返却が起きた場合は、中断までに実行済みの副作用を保ち、未評価の式とシフト計算を実行しない。第 1 引数で中断した場合は第 2 引数を評価しない。停止（trap）時は未実行の登録済み `defer` を実行せず、`?` 早期返却時は既存規則どおり登録済み `defer` と該当時の `errdefer` を実行する。両引数の評価を終えた場合は、シフト結果を破棄しても両引数の副作用を保つ。
4. When `hosted` または `--freestanding` の標準 C コードを生成する場合、the Cytlus compiler shall 両プロファイルで同一の結果を返し、既存の整数シフトと同様に C99 以降の規格で動作が定義されたシフト・整数演算・整数変換を用いる。負または型の幅以上のシフト量、符号付き左シフトのオーバーフロー、負値の右シフトに依存せず、結果ビットを符号付き型の値に戻す際は変換先の表現範囲内の値だけをその型に変換する。`checked_shl` / `checked_shr` の検査と計算自体は停止入口（`cytlus_trap`、`abort()`、`cytlus_trap_handler`）を必要としない。生成プログラム全体に停止入口を必要とする処理がなければ停止入口を生成せず、`--freestanding` でも `cytlus_trap_handler` への依存を生じさせない。外部 C 関数を呼ぶ場合は、停止入口とは別にその実装のリンクが必要である。`--freestanding` の `#include` は `<stdint.h>` と `<stdbool.h>` に限る。
5. When 他モジュールの関数から直接 `import std;` と併用される場合、あるいは利用者定義の `shl_i32` / `shr_i32` 等の関数、裸の `<<` / `>>`、既存の `wrapping_*`・`checked_*`・`saturating_*` と同一プログラム内で併用される場合、the Cytlus compiler shall C 名衝突や不要なシンボル生成を起こさず共存させる。

### Requirement 4: 既存互換性・対照置換・仕様書・32 構成検証

1. When `checked_shl` / `checked_shr` を含まない既存プログラム（既存の `checked_add`・`checked_sub`・`checked_neg`・`checked_mul`・`checked_div`・`checked_rem`・裸 `<<` / `>>`・E2E・スナップショット・負の対照を含む）を本機能導入前のベースラインと変更後 CLI でコンパイルして比較する場合、the Cytlus compiler shall `hosted` および `--freestanding` の双方で終了コード・標準出力・標準エラー出力を完全に一致させ、未参照入力へシフト用ヘルパ宣言を追加しない。
2. When 従来「未実装の予約名」の対照として `checked_shl` を用いていた既存テスト（`src/semantic/typing.rs` および `tests/wrapping_checks.rs`）を更新する場合、the project tests shall 本機能導入後も未実装のままの予約名（`checked_pow`）へ置き換えることで未実装予約名診断の検証保証を維持する。
3. The project documentation shall `docs/LANGUAGE_SPEC.md` において `## 検査付きシフト` 節および独立抽出アンカー `<!-- checked-shifts-guide: example -->` を持つ実行可能な例を新設して `checked_shl` / `checked_shr` の意味論・`None()` 条件・直接 `import std;`・停止入口不要性を説明し、`## 宣言名の予約` に両演算を追記しつつ既存のコード例・抽出アンカーおよび未実装一覧（`wrapping_shl`, `wrapping_shr` 等）を破壊しない。
4. The project tests shall 全 8 整数型の値（`i8`・`u8` 各 256×256 全組合せを含む）・境界・範囲外 `None()`・ガイド例抽出および以下の各項目を、`hosted` / `--freestanding` × GCC / Clang × C99 / C11 / C17 / C23 × `-O0` / `-O2` の全 32 構成で自動検証する。次の 5 種類の負の対照（①値/境界/範囲外 `None()` 判定不一致 `value`、②生成 C への停止入口混入 `trap_leak`、③`--freestanding` インクルード規約逸脱 `freestanding_include`、④ガイド抽出コードの期待結果不一致 `guide`、⑤評価順/副作用トレース不一致 `order`）すべてについて非ゼロ終了で失敗検出できることを確認し、CI ワークフローへ接続する。
   - 両演算で Req 1.2・1.4・2.2 の診断文言・位置と C が出力されないことを確認する。修飾なしの呼び出しでは診断条件を重ねて Req 2.2 の順序を確認し、実引数の式に独立した診断がある場合はそれが残ることも確認する。修飾付き呼び出しでは `std` が未 import の場合と同梱 `std` を import 済みの場合を確認する。
   - 両演算で結果を破棄する場合の評価順と副作用を確認する。第 1・第 2 引数それぞれで、副作用の発生後に停止する場合と `?` で早期返却する場合を設け、中断までの副作用、残りの式が評価されないこと、`defer` と該当時の `errdefer` の実行有無をトレースで確認する。例: `checked_shl(mark(1), mark(2) + n)` の第 2 引数の加算で停止する場合は `1, 2, trap` の順で観測する。
   - プログラム全体に停止入口を必要とする処理がなく、外部 C 関数の実装も必要としないケースで、停止入口の非生成と `--freestanding` でのハンドラなしの単独リンク・実行を確認する。裸の動的な `<<` と併用するケースでは、裸の `<<` に実行時の範囲外シフト量を与え、既存の停止入口で従来どおり停止することを確認する。
   - 生成 C を調べ、シフト・整数演算・整数変換が到達する値域で C99 以降の規格により定義されていることを確認する。`checked_shl(1i8, 7)` が `Some(-128i8)` を返す経路を含め、結果ビットを符号付き型の値に戻す変換が表現範囲内の値だけを受け取ることを検証する。
