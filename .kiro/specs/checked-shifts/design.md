# checked_shl / checked_shr の設計

## 概要

`checked_shl(a, b)` と `checked_shr(a, b)` は、同じ固定幅整数型 `T` の2値を受け取り、同梱 `std.Option<T>` を返す。シフト量が型の幅の範囲内なら `Some(value)`、範囲外なら `None()` とする。設計時の基準は開始版 `1d2ed3b00c85f772806dc24e3e63954eeec40bfb` と、`998ce52` に記録された仮承認版の要件である。仮承認版の SHA-256 は `7f6c5c7b4e0321310a6ed53202bf0f2b9dd6df0d7adade2262dca81769c818bf`。改訂版のレビュー状況は [工程進行の記録](workflow-delegation.md) を参照。

## Boundary Commitments

### This Spec Owns

- 2つの組み込み名の登録、呼び出し解決から標準 `Option` を返す内部関数までの接続、シフト量の検査と値の計算を担当する。
- 新しい呼び出しの診断、評価順、到達可能性、C の移植性と停止入口への依存を検証する。開始版との CLI 比較と、利用ガイドの抽出・実行を用意する。

### Out of Boundary

- `wrapping_shl`・`wrapping_shr`、`checked_pow` など未実装の演算、定数文脈への `checked_*` の導入は各機能の担当とする。
- 裸の `<<`・`>>` と既存の検査付き演算の契約、標準 `Option`・`Result` の型と表現、評価順、`defer`・`errdefer` および停止入口の規則は、各機能の仕様が定める。

### Allowed Dependencies

- 同梱 `std` のモジュール ID と、[検査付き剰余](../checked-remainder/design.md)・[検査付き除算](../checked-division/design.md) が使う内部モジュール、型決定、直接呼び出しを利用する。生成 C では既存の enum、関数名、到達可能性、プロファイルの各インターフェースを使う。
- 計算は C99 の整数変換とシフトで表す。生成 C に新しいヘッダ、処理系拡張、外部ランタイムを導入する必要はない。テストには既存の Cargo、PowerShell、Python、GCC、Clang を用いる。

### Revalidation Triggers

- 同梱 `std` の選択、型の宣言 ID、呼び出し解決の優先順位、整数リテラルの確定方法が変わった場合は、型の同一性と診断を再検証する。
- 呼び出しの評価計画、後置 `?` の早期返却、`defer`・`errdefer` の実行規則が変わった場合は、引数の破棄と中断のトレースを再検証する。
- C の整数型の写像、enum の生成、名前割当て、到達可能性、停止入口の条件、prelude が変わった場合は、生成 C の証明、単独リンク、互換比較を再検証する。ガイドの見出し・アンカーや CI のコンパイラが変わった場合は、抽出と全32構成の集計を再検証する。

## 構成とインターフェース

### 1. 組み込み名、型決定、標準型

公開する呼び出しは `checked_shl(a: T, b: T) -> std.Option<T>` と `checked_shr(a: T, b: T) -> std.Option<T>`。対応型は `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` とする。呼び出したファイルが `import std;` で同梱版へ直接解決している場合に受理する。既存の loader は完全一致するローカルファイルを先に選び、同梱版を実際に読み込んだときだけその ID を記録する。組み込みの直接 import 検査は、現在のモジュールの import 先をこの ID と比較する。（`src/modules.rs:338-343`、`src/modules.rs:428-450`、`src/modules.rs:508-518`、`src/semantic/typing.rs:4477-4491`）

`CheckedOperation::ALL` の末尾に `Shl` と `Shr` をこの順で追加し、両方を2引数、符号の制約なしとする。`attach` は同梱版を直接 import したモジュールの関数本体から、明示型引数のない修飾なしの適正個数の呼び出しを収集し、演算ごとに必要な場合だけ内部モジュールへ8型分の関数を追加する。この判定は型検査前の候補収集であり、公開呼び出しを受理するかどうかは型検査が決める。既存の `Rem` が追加で `Div` を要求する依存はそのまま利用し、シフトは左右それぞれ単独で生成できる。（`src/checked_operations.rs:11-65`、`src/checked_operations.rs:79-150`、`src/checked_operations.rs:180-197`、`src/checked_operations.rs:228-241`、`src/semantic/bodies.rs:238-246`、`src/lib.rs:72-98`）

型付けには `type_checked_operation` を使う。両引数をいったん値期待なしで型付けし、一方が確定済みの整数型ならその型で未確定側を確定する。両方が未確定なら、期待型が同梱 `std.Option<T>` で `T` が整数型の場合に限り `T` を供給し、それ以外は `i32` に落とす。後置 `?` はオペランドに値の期待型を渡さない。既存の型判定は enum の具体化元の宣言 ID・同梱モジュール ID・型引数を照合する。利用者定義の同名の `Option<T>` は別の型として扱う。内部関数の署名から得た戻り型を、そのまま束縛、引数渡し、関数の戻り値、`match`、`?` に渡す。（`src/semantic/typing.rs:4026-4067`、`src/semantic/typing.rs:4112-4124`、`src/semantic/typing.rs:682-720`、`src/semantic/typing.rs:1864-1892`、`src/semantic.rs:2226-2244`、`src/modules.rs:16-17`）

### 2. 診断の優先順位

次の順で呼び出しを検査する。定数文脈以外では、前段階で拒否した呼び出しに後段階の診断は重ねない。定数文脈は Req 1.4 に従う。同梱 `std` を直接 import していない `const fn` 本体での無修飾呼び出しには、未定義の定数関数と直接 import の診断がこの順に出る。定数文脈以外では呼び出しを解決できなかった場合も既存の引数検査へ進むため、引数内の独立したエラーは診断する。たとえば `checked_shl::<i32>(missing)` では型引数の拒否と `` undefined variable `missing` `` の2件を出す。優先順位は呼び出しの判定に適用し、CLI 上の表示順は既存のソース範囲順に従う。（`src/semantic/typing.rs:3348-3404`、`src/semantic/typing.rs:3469-3479`、`src/semantic/typing.rs:3551-3587`、`src/semantic/typing.rs:2806-2811`、`src/semantic/scopes.rs:286-288`、`src/semantic.rs:1014-1024`）

| 段階 | 拒否条件と診断の位置 |
|---|---|
| 1. 呼び出し解決 | 局所スコープを先に調べる。予約名として拒否済みの宣言では宣言位置の診断を保持する。定数文脈は既存の構文検査と定数呼び出し解決へ送る。通常文脈の `std.checked_shl(...)` と `std.checked_shr(...)` は、未 import なら `` undefined variable `std` `` を `std` に、同梱版を import 済みなら `` undefined function `{name}` `` を関数名に出す。名前だけを値参照した場合は既存の値解決で `undefined variable` を識別子に出す。（`src/semantic.rs:1741-1762`、`src/semantic/typing.rs:4431-4464`、`src/semantic/typing.rs:4541-4549`、`src/semantic/typing.rs:4613-4645`、`src/semantic/const_eval/check.rs:201-233`、`src/semantic/const_eval/check.rs:442-481`、`src/semantic/scopes.rs:286-288`） |
| 2. 明示型引数 | `built-in operations do not accept explicit type arguments` を型引数の範囲（例の `<i32>`）に出す。構文段階で拒否される形は parser の既存診断に従う。（`src/parser/tagged_unions.rs:148-161`、`src/parser/tagged_unions.rs:216-239`、`src/semantic/typing.rs:4465-4475`） |
| 3. 直接 import | `` `{name}` requires a direct import of the bundled `std` module `` を呼び出し識別子に出す。他モジュール経由の import や選択されたローカル `std.cyt` もこの条件に当たる。（`src/modules.rs:338-343`、`src/semantic/typing.rs:4477-4491`） |
| 4. 個数 | 2個以外では `` `{name}` takes 2 argument(s) but {n} were supplied `` を呼び出し識別子に出す。（`src/semantic/typing.rs:4492-4502`） |
| 5. 型と値域 | 非整数型には `` `{name}` does not accept `{type}` `` を当該引数に、異なる整数型の組には `` expected `{first}`, found `{second}` `` を第2引数に出す。表現範囲外のリテラルには確定した型での `does not fit`、符号なし型に対する単項負号には `` unary `-` does not accept `` の既存診断を使う。（`src/semantic/typing.rs:4035-4109`、`src/semantic/typing.rs:709-729`、`src/semantic/typing.rs:838-859`） |

上記を通った引数について、シフト量の値は内部関数が判定する。たとえば `checked_shl(1u8, 256)` は引数の値域で拒否し、`checked_shl(1u8, 8)` は `None()` を返す。新しい呼び出し自身には裸のシフト量の定数診断を適用しない。引数内に書かれた裸のシフトなどは、引数の式として従来の検査を受ける。診断があれば CLI は `stderr` へ出力して終了コード1を返し、C の `stdout` は空になる。（`src/semantic/typing.rs:4035-4067`、`src/semantic/typing.rs:2570-2581`、`src/semantic/typing.rs:2617-2638`、`src/lib.rs:84-98`、`src/main.rs:99-111`）

### 3. 呼び出しの評価と中断

型検査が成功した呼び出しには、既存の検査付き演算と同じく内部関数の `FunctionId` と、ソース順の `ValueCandidate::Call` を記録する。この ID は到達可能性の辺にもなる。C 生成は既存の呼び出しの評価計画に従って順序に影響する値を実引数位置の順に退避し、最後に割当て済みの C 関数名で呼び出す。（`src/semantic/typing.rs:4112-4124`、`src/semantic/typing.rs:1680-1687`、`src/semantic/evaluation.rs:336-368`、`src/semantic/evaluation.rs:1061-1096`、`src/codegen/sequencing.rs:738-789`、`src/codegen.rs:1834-1866`）

```mermaid
flowchart LR
    A["第1引数の評価"] -->|"値が確定"| B["第2引数の評価"]
    B -->|"値が確定"| C["内部関数で量を検査"]
    A -->|"中断"| D["既存の停止または早期返却"]
    B -->|"中断"| D
    C -->|"範囲内"| E["シフトして Some"]
    C -->|"範囲外"| F["None"]
```

第1引数と第2引数は左から各1回評価する。結果を破棄する式文でも呼び出しまで評価し、副作用を保つ。引数中の停止はその場で制御を打ち切り、到達済みの副作用を保つ。停止入口は後始末を経由しない。引数中の `?` は左からの評価を保って早期返却し、登録済み `defer` と、標準 `Result::Err` の返却時は `errdefer` を逆順で実行する。どちらの中断でも、後続の式や残りの引数、内部関数の呼び出しは実行しない。一方、シフト量に起因する `None()` は呼び出しの通常の戻り値である。（`src/codegen.rs:1425-1456`、`src/codegen.rs:1057-1085`、`src/codegen.rs:1093-1133`、`src/codegen/propagation.rs:166-216`、`src/codegen/propagation.rs:655-703`、`src/codegen/runtime.rs:9-21`）

### 4. 内部関数の C 本体

内部関数の宣言は `shl_i32`・`shr_i32` などの名前と `(T, T) -> std.Option<T>` の署名を持つ。既存の添付経路を使い、型付け用の本体は値引数と同じ `T` を `std.Option::<T>::Some(a)` に包む形とする。このテンプレートは署名と標準型の具体化を意味解析に渡すために使う。実行時の範囲検査とシフトを定義するのは C 本体生成の1箇所とする。（`src/checked_operations.rs:60-65`、`src/checked_operations.rs:98-132`、`src/checked_operations.rs:243-256`）

`ValidatedProgram` に添付済み内部モジュールの識別情報を引き継ぎ、`FunctionId` から検査付きシフトの方向、整数型、戻り値の `EnumId` を取得する内部インターフェースを設ける。添付時に割り当てた `ModuleId` と、型別に生成した関数名を照合する。これにより利用者が宣言した同名関数は通常の本体生成へ進む。通常の解析と汎用関数の具体化は同じ入口でこの識別情報を渡せる。識別した内部関数は共通の署名出力でプロトタイプと定義の両方に `static` を付け、専用の C 本体を生成する。識別後の署名が `(T, T) -> std.Option<T>` と整合しない場合はコンパイラ内部の不変条件違反とし、型付け用の本体へはフォールバックしない。戻り値は署名の `EnumId` から具体化済みの標準 enum のスキーマを引き、`None` と `Some` に対応する `VariantId` を使って `render_enum_value` で構築する。タグ値、C の型名とメンバー名は既存の関数・enum の割当てを使う。（`src/validated.rs:29-42`、`src/validated.rs:225-231`、`src/validated.rs:638-694`、`src/codegen.rs:688-715`、`src/codegen.rs:885-949`、`src/codegen/tagged_unions.rs:220-260`）

[整数シフトの設計](../integer-shift-semantics/design.md#shifthelpers) が扱う裸のシフトを出力する `checked_helper` は `ArithmeticPlan` を取り、`shift_helper` が規定幅を検査して範囲外を停止入口へ渡す。既存の符号付き左シフトは下位ビットを取り出して `INTn_MAX`・`INTn_MIN` を使って符号を復元し、右シフトは負数を非負の値に移してからシフトする。本機能はこの計算の考え方を採用し、型付きテンプレートに裸の演算を埋め込まず、検査付きシフト専用の本体として出力する。既存の停止用ヘルパの C は開始版との互換比較の対象とする。（`src/codegen/arithmetic.rs:19-22`、`src/codegen/arithmetic.rs:136-211`、`src/codegen.rs:496-529`、`src/codegen.rs:552-564`）

#### 計算と C99 の値域

`W` を `T` のビット幅、`U` を同じ幅の符号なし型とする。最初に、符号付きなら `b < 0 || b >= W`、符号なしなら `b >= W` で `None()` を返す。以降の全経路で `0 <= b < W <= 64` が成り立つ。リテラル、定数式、実行時値のいずれも引数の値が確定した後に同じ検査を通る。

| 演算 | 計算と値域 |
|---|---|
| 左シフト | 左辺を `0u + (u64)a` としてから `<< b` を行い、結果を `U` へ縮約する。`u64` が符号付きの `int` に整数昇格する処理系では、符号付き左シフトの表現範囲を超えるおそれがあるため `0u` が必要になる。通常の算術変換により左辺は少なくとも64値ビットを持つ符号なし型になり、符号なしの剰余と `U` への変換で下位 `W` ビットが残る。符号なし型ならその値を返す。 |
| 符号付き左シフトの復元 | `bits <= INTn_MAX` の経路では `bits` を `T` に変換する。もう一方では `d = bits - INTn_MAX - 1` が `0..INTn_MAX` に収まるため、`d` を `T` に変換してから `INTn_MIN` を足す。和も `INTn_MIN..-1` に収まる。たとえば `1i8 << 7` に対応するビット値128は `d = 0` を経て `-128` になる。 |
| 右シフト（符号なし、符号付きの非負値） | `(u64)a >> b` で上位に0を埋める。左辺は整数昇格後も非負なので `0u` は不要で、シフト後の値は元の値以下なので `T` で表現できる。 |
| 右シフト（符号付きの負値） | `m = -(a + 1)` は `0..INTn_MAX` に収まり、`(u64)m` は整数昇格後も非負なので `0u` は不要になる。`q = (u64)m >> b` を求めて `T` へ変換し、`-q - 1` とする。これは `floor(a / 2^b)` に等しく、`INTn_MIN..-1` に収まる。たとえば `(-5i8, 1)` は `-3`、`(-128i8, 7)` は `-1` になる。 |

表中の `INTn_*` は各型に対応する `<stdint.h>` の限界マクロとする。`T` と `U` の C 型は prelude の固定幅型を使う。負値の `u64` 変換は符号なしの剰余で定義される。符号付きへの変換はすべて変換先の値域内で行う。左シフトで符号なしを確実に選ぶ `0u` は既存の折り返しヘルパと同じ使い方である。裸の左シフトは `(u64)lhs` を直接ずらすため、整数昇格後も符号なしになるとは限らない。裸の右シフトは整数昇格後も非負の値をずらす。（`src/creserved.rs:1540-1572`、`src/codegen/wrapping.rs:65-96`、`src/codegen/arithmetic.rs:148-151`、`src/codegen/arithmetic.rs:162`、`src/codegen/arithmetic.rs:179`、`src/codegen/arithmetic.rs:190-202`） [WG14 N1256 §6.2.5、§6.3.1.1、§6.3.1.3、§6.3.1.8、§6.5.7、§7.18](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf)

### 5. 名前、到達可能性、停止入口

通常の内部関数名を既存の名前割当てに通し、呼び出し元とプロトタイプは同じ `FunctionId` に対応する名前を使う。利用者定義の `shl_i32`・`shr_i32` と、裸のシフト用の `cytlus_checked_shl_*`・`cytlus_checked_shr_*` を含む同一翻訳単位で共存できるようにする。C 本体の仮引数は共通の署名出力と同じ名前を使う。符号付き左シフトのビット列用に、ブロックスコープ名を1つ割り当てて各本体で再利用する。（`src/cnames.rs:251-265`、`src/cnames.rs:2083-2142`、`src/cnames.rs:2224-2237`、`src/codegen.rs:885-901`、`src/codegen.rs:928-939`、`src/codegen.rs:1851-1866`）

`KeepSet` は root の通常定義と export を起点に `CallTarget::Direct` の辺をたどり、到達した本体と使用された型を保持する。内部モジュールの全候補から、到達した演算・型の関数だけをプロトタイプと本体に出す。シフトだけを使う非 root 関数が未到達のケースでは、当該シフトの内部関数、専用の `Option<T>` と外部シンボルが出力されないことを確かめる。（`src/reachability.rs:31-59`、`src/reachability.rs:61-111`、`src/reachability.rs:152-156`、`src/codegen.rs:655-679`、`src/codegen.rs:688-715`）

本機能の内部関数は停止付き `ArithmeticPlan` を登録せず、専用の C 本体にも停止入口を渡さない。`needs_trap` は従来の到達した検査処理から決まるため、引数の評価や同一プログラムの裸の動的シフトに停止が必要な場合は入口を1つ出力する。hosted の入口は `abort()`、freestanding の入口は `cytlus_trap_handler()` を呼ぶ。停止を要する処理がなければ、入口の定義もハンドラの宣言・参照も出力しない。freestanding の生成 C に必要なヘッダは `<stdint.h>` と `<stdbool.h>`。外部 C 関数を利用者が呼ぶときは、その定義を別途リンクする。（`src/codegen.rs:431-437`、`src/codegen.rs:446-452`、`src/codegen.rs:495-529`、`src/codegen.rs:600-605`、`src/codegen/runtime.rs:9-21`、`src/creserved.rs:1517-1538`、`src/creserved.rs:1583-1592`、`src/reachability.rs:85-96`、`src/codegen.rs:693-709`）

## File Structure Plan

| ファイル | 区分 | 役割 |
|---|---|---|
| `src/checked_operations.rs` | 変更 | 演算を登録し、型別の内部関数を添付する。 |
| `src/validated.rs` | 変更 | 解析済みプログラムから、内部関数の `FunctionId` に対応するシフト情報を引けるようにする。 |
| `src/codegen.rs`、`src/codegen/arithmetic.rs` | 変更 | 前者は保持された内部関数を C 本体生成に渡し、既存 enum の値を構築する。後者は範囲条件と計算式の生成を担当する。 |
| `src/cnames.rs` | 変更 | 専用本体のブロックスコープ名を割り当てる。符号付き左シフトの内部関数があるときだけ、既存の割当ての後に追加する。 |
| `src/semantic/typing.rs`、`tests/wrapping_checks.rs` | 対照置換 | 未実装予約名の対照だけを `checked_shl` から `checked_pow` に移し、未定義診断の件数・文言・範囲の照合を保つ。（`src/semantic/typing.rs:8407-8417`、`tests/wrapping_checks.rs:37-50`） |
| `tests/checked_shifts.rs` | 新規 | `compile_program` からの型同一性、解決順、診断範囲と内部関数の保持を検査する。 |
| `tests/checked_shifts/run_matrix.py`、`tests/checked_shifts/cases.json` | 新規 | 32構成の実行・集計、CLI 診断、生成 C の構造と停止依存の検査、ガイド抽出、5種の負の対照を担当し、期待値とトレースを固定する。 |
| `tests/checked_shifts/matrix.cyt`、`tests/checked_shifts/support.cyt`、`tests/checked_shifts/standalone.cyt`、`tests/checked_shifts/driver.c` | 新規 | 8型の実行、名前とモジュールの共存、引数中断、補助 C なしのリンクを検証する入力と観測用 C。 |
| `tests/checked_shifts/compat.py`、`tests/checked_shifts/compat/inventory.json` | 新規 | 開始版の比較対象、由来、除外理由を固定し、両プロファイルの CLI 出力を生バイトで比較する。 |
| `.github/workflows/ci.yml` | 変更 | 専用行列と負の対照を CI に接続し、既存の証跡保存へ渡す。 |
| `docs/LANGUAGE_SPEC.md` | 変更 | `## 検査付きシフト` と独立した実行例を追加し、`## 宣言名の予約` の実装済み一覧へ2演算を追記する。 |

型付け、評価計画、到達可能性、標準型の C レイアウト、停止入口、prelude は上記の既存インターフェースを利用する。解析済みの型・名前・到達情報が C 本体生成の入力となるため、演算登録と署名の検証を先に行い、C 本体とその検証へ進む。開始版の比較対象一覧は実装差分とは独立に固定できる。

## 検証方法

### 型と診断

公開 API と CLI の双方で両演算を扱う。8型、片側だけ未確定、標準 `Option<整数>` の期待型、期待型なしと既定の `i32`、標準 `Option<bool>`・`Option<str>`・`Result` と利用者型・数値型の期待、後置 `?` を確認する。型の違いで外側が拒否するケースは、外側の診断に現れる実型 `std.Option<i32>` まで照合する。束縛・引数・戻り値・`match`・`?` と、他モジュール自身の直接 import も正例にする。汎用関数の具体化を通る正例では、同じ内部関数の署名、C 本体、戻り値を確認する。

診断入力（`cases.json` の固定期待）は両プロファイルの CLI に渡す。終了コード1、空の `stdout`、診断の文言・件数・順序とファイル・行・列・ハイライトを照合し、Rust テストでは対応するソース範囲も照合する。下記の組合せに加え、値参照・非整数と整数型不一致・単項負号付きリテラルを含める。

| 組合せ | 残る診断 |
|---|---|
| 予約名で拒否した宣言を、型引数付き・import なし・誤った実引数個数で呼ぶ | 予約した宣言位置。 |
| 型引数付き・import なし・個数違反。別ケースの実引数は `missing` | 型引数。後者には `missing` の未定義も出る。 |
| import なし・間接 import・ローカル `std.cyt` の各状態で個数違反と非整数を重ねる | 呼び出し識別子で同梱版の直接 import を要求する。 |
| 直接 import 済みで個数違反と非整数を重ねる | 呼び出し識別子の個数診断。 |
| `std.checked_shl(...)` または `std.checked_shr(...)` を呼ぶ | 未 import 時は `std`、同梱版 import 済みでは関数名。 |
| `const` 初期化式・`const fn` 本体・配列長に書く | 無修飾の呼び出しでは呼び出し識別子に `` undefined const function `{name}` `` を出す。同梱 `std` を直接 import していない `const fn` 本体では、同じ識別子に `` `{name}` requires a direct import of the bundled `std` module `` が続く。明示型引数の拒否は既存の構文診断に従う。 |

### 生成 C の行列とトレース

GCC / Clang × C99 / C11 / C17 / C23 × `-O0` / `-O2` × hosted / freestanding の32構成をそろえる。CLI は両プロファイルで同じ検証対象バイナリを使い、診断の比較結果は対応する全構成の記録に結びつける。C23 の受理とコンパイラ種別を実行前に検査し、欠けた構成や観測を失敗にする。実行時の期待値は入力と数学的な定義から作り、生成 C から逆算しない。

- 両演算で各型の `0`・`1`・`W-1`・`W`・型の最大値、符号付きの `-1`・最小値をシフト量に含める。第1引数にもゼロ、極値、交互ビット、左シフトで符号が変わる値、右シフトで丸めが分かる負の奇数を用意する。固定期待の例は `checked_shl(1i8, 7) == Some(-128i8)`、`checked_shl(-7i8, 7) == Some(-128i8)`、`checked_shr(-5i8, 1) == Some(-3i8)` とする。範囲外のリテラル、型内の定数式、実行時に受け取る量をそれぞれ通す。各型の `None()` 判定を値と独立に確認する。
- `i8` と `u8` では、C ドライバのループから各256×256組を Cytlus 側の公開テスト関数へ渡し、`Some` / `None` と `Some` の値を両演算で比較する。期待値は最初に `b < 0 || b >= W` を判定し、該当すれば `None()` とする。`u8` の `b = 255` もこの分岐を通る。`2^b` の計算は `0 <= b < W` の場合に限り、左は乗算と剰余による幅内への縮約、右は負の無限大方向への切り下げ除算で値を求める。積と除算の中間値には `int32_t` を用いる。構成ごとに 262,144 件の組を通過したことを記録する。16・32・64ビットの固定期待は幅に制限のない Python 整数で求めて固定する。
- 各構成のビルドに渡す行列入力の生成 C から、テスト用関数の呼び出し先をたどって両演算・全8型の内部関数の定義を特定する。runner は関数ごとに分岐と式を「計算と C99 の値域」に照合する。
  - すべてのシフト式に先行して、符号付きでは `b < 0 || b >= W`、符号なしでは `b >= W` を型幅 `W` で検査し、範囲外の経路で `None()` を返す。
  - 左シフトは `0u + (u64)a` を左辺に用いてから `U` に縮約する。符号付きの復元では `bits <= INTn_MAX` の経路で `bits` を `T` に変換し、もう一方では `bits - INTn_MAX - 1` を `T` に変換してから `INTn_MIN` を足す。`1i8, 7` から `-128i8` へ至る経路もこの照合に含める。
  - 右シフトの左辺は非負の `a` または `-(a + 1)` の `u64` 変換とする。符号付きの経路では、値域内のシフト結果だけを `T` に変換し、負値の経路は変換後の `q` から `-q - 1` を求める。
  - 定義や検査結果の欠落、分岐や式の不一致は当該構成と行列全体の失敗にする。生成 C のパスと SHA-256、演算・型ごとの検査結果、失敗時の検出箇所を32構成それぞれの記録に結びつける。コンパイル・実行結果と、C99 上の値域の根拠も残す。
- 直接 import する別モジュール、利用者定義 `shl_i32`・`shr_i32`、裸の `<<`・`>>` と従来の `wrapping_*`・`checked_*`・`saturating_*` を同じ入力で実行する。片側演算だけに到達する入力、未到達の非 root 関数にだけシフト呼び出しがある入力も使い、プロトタイプ・定義・使わない `Option<T>` の非出力を照合する。裸の動的 `<<` を併用した入力には実行時に `W` を渡し、先に行った組み込み呼び出しの `None()` と、裸のシフトの停止を区別して観測する。
- `standalone.cyt` には `fn main() -> i32` を置き、両演算の `Some` と `None` を通して42を返す。外部 C 宣言や停止を要する式を使わず、停止入口の定義・呼び出しとハンドラの宣言・参照が出力されないことを確認する。生成 C を単独でコンパイル・リンクし、補助翻訳単位やハンドラを渡さずに実行する。freestanding では起動ラッパーが付かないため、CI の `int32_t` が `int` のホスト上で root の `main` をリンクする。（`src/entry_point.rs:33-48`、`src/cnames.rs:2120-2141`、`src/codegen/entry_point.rs:19-45`）

両演算について、トレースの成功値は次のとおりとする。引数は評価開始を `1`・`2`、式文の次は `9`、登録順が先・後の `defer` は `8`・`6` で記録する。標準 `Result` のケースではその間に `errdefer` の `7` を登録する。中断ケースには中断位置より後の部分式にも別のマーカーを置く。停止は副作用を都度フラッシュしたうえで hosted の `SIGABRT` と freestanding のハンドラを別々の終了値（43と42）で観測し、トレースの末尾に `trap` を対応させる。早期返却は呼び出し元が受け取った標準値を記録する。

| ケース | 期待する全トレース |
|---|---|
| 両引数が完了し結果を破棄する。`Some`・`None` の各ケース | `1, 2, 9, 6, 8, ok` |
| 第1引数で副作用後に停止 ／ 第2引数で副作用後に停止 | `1, trap` ／ `1, 2, trap` |
| 第1引数の `Option?` が早期返却 ／ 第2引数の `Option?` が早期返却 | `1, 6, 8, none` ／ `1, 2, 6, 8, none` |
| 第1引数の `Result?` が早期返却 ／ 第2引数の `Result?` が早期返却 | `1, 6, 7, 8, err` ／ `1, 2, 6, 7, 8, err` |

第2引数で停止する例は `checked_shl(mark(1), mark(2) + n)` とし、`mark(2)` の戻り値と外部から渡した `n` が加算の値域を超える組を使う。第1引数で停止する場合も同様に加算を止める。`Result` を返す停止ケースでも `7` が観測されないことを確かめる。生成 C の該当関数では中断する分岐からシフトヘルパ呼び出しへ進まず、両引数が値を返した経路にだけ呼び出しが置かれることも確認する。

### 負の対照とガイド

`## 検査付きシフト` に量の条件、左のビット切捨てと右の丸め、同梱版の直接 import、停止入口を要求しない範囲を説明する。`<!-- checked-shifts-guide: example -->` の直後に1つの Cytlus コードブロックを置く。`Some` の左・右と範囲外の `None()` を `match` し、期待値に一致すれば終了値42になる例とする。アンカー・ブロックを一意に抽出し、両プロファイルの生成 C を全構成で単独リンク・実行する。既存の掲載例、抽出アンカー、予約名節の未実装一覧は差分で確認する。

行列 runner の `--negative-control` は次のいずれか1つを選び、正例と同じ比較関数に変更したデータを渡す。`--check-negative-controls` は、正例の成功、対照用子プロセスの非ゼロ終了と構成ごとの失敗理由、元の入力での再成功を集計する。対照は別の出力先で実行し、元の入力を保持する。起動失敗やタイムアウトは集計の失敗とする。

| 対照 | 加える差分と検出箇所 |
|---|---|
| `value` | 値域内の結果の期待値や `b == W` の期待タグを1つずつ変え、値・境界・範囲外の照合が落ちることを確認する。 |
| `trap_leak` | 停止不要の生成 C のコピーへ停止入口を混入し、対象シンボルの非出力検査で検出する。 |
| `freestanding_include` | freestanding の生成 C のコピーへ `#include <stddef.h>` を足し、2ヘッダの検査で検出する。 |
| `guide` | 抽出例の期待終了値を42から43へ変え、実行結果の比較で検出する。 |
| `order` | 引数や後始末のマーカー順を期待トレース上で一箇所変え、全トレースの比較で検出する。 |

`freestanding_include` は freestanding の16構成に適用し、ほかの対照は両プロファイルの全構成で適用する。各構成・各ケースの終了値、標準出力、標準エラー、生成 C、使用したコンパイラとハッシュ、実行引数を `target/test-logs/checked-shifts/` 配下の実行ごとのディレクトリに保存する。CI は既存の検査付き演算に続けて行列と対照確認を実行し、成功・失敗時とも既存の証跡保存を利用する。（`.github/workflows/ci.yml:31-56`、`.github/workflows/ci.yml:104-122`、`.github/workflows/ci.yml:241-271`）

### 開始版との互換性

開始版の CLI は `1d2ed3b00c85f772806dc24e3e63954eeec40bfb` のクリーンなチェックアウトから、候補版とは別の空の target ディレクトリへ `cargo build --locked --bin cytlusc` で構築する。ビルド前に HEAD と作業ツリーを確認し、成功した Cargo 実行の成果物として報告されたパス、ビルド元コミット、実行ファイルの SHA-256 を実行ログに記録する。自己比較、候補版との比較、E2E の補助比較に入る前に、記録のコミットと実行ファイルの SHA-256 を照合し、不一致なら中止する。

開始コミットの入力から、E2E とスナップショットが共有する元入力（`tests/snapshot/run_snapshot.ps1:9-25`）、通常シフトと既存の6つの検査付き演算の正例・拒否例、既存の負の対照を固定する。既存 Rust テスト埋め込み、ガイド掲載例、runner が組み立てる CLI 入力も、対象の検証で使った内容を復元する。複数ファイルはエントリと補助ファイルを同じ相対配置でそろえる。入力一覧に由来、パス、入力ファイル・補助ファイルの SHA-256 と選定・除外理由を記録する。

公開名として `checked_shl` / `checked_shr` を使う入力は比較の対象外とし、旧い未実装対照の差は前述の置換で検査する。既存 C の内部名 `cytlus_checked_shl_*`、同名の一部を含む識別子、コメントだけに現れる名前は除外条件に使わない。旧・新 CLI を同じ作業ディレクトリ、同じ入力パスとプロファイル引数で実行し、終了コード・標準出力・標準エラーを生バイトで照合する。成功した出力では、既存プログラムにシフト用の新しい宣言・本体が加わらないことをバイト一致で確認する。終了コード、成功時の生成 C、拒否時の診断を個別に壊した比較対照も用意する。開始版を両側に指定した自己比較を通し、候補 CLI との比較に進む。各プロファイルで成功と拒否を観測し、対象件数の欠落は失敗にする。

この比較は `tests/match_patterns/compat.py:43-64` のバイト取得と保存を再利用できる。`tests/e2e/compare_baseline.ps1:24-44` は生成 C のコンパイルと実行結果までの補助検査に用いる。

### 実行コマンド

実装後にリポジトリのルートから、以下を Windows 上の PowerShell 7（`pwsh`）で1本のスクリプトとして実行する。スクリプトが直接起動する外側のコマンドが非ゼロを返した時点で、後続の検証コマンドを中止する。`run_compact.ps1` は内部の段で失敗しても残りの段を実行し、最後に失敗を返す。診断・負の対照で期待する非ゼロ終了は各 runner が判定する。

両版のビルドに新規の target ディレクトリを割り当てる。`Invoke-CapturedCommand` で各ビルドの標準出力と標準エラーを保存し、終了コードも実行ディレクトリに記録する。成功した実行の `StdoutText` を `Get-CytlusCargoExecutable` に渡して実行ファイルを取得する。`run_matrix.py` と `compat.py` は上の File Structure Plan で新設する。（`tests/test_support/CapturedCommand.psm1:302-313`、`tests/test_support/CargoArtifact.psm1:1-10`）

```powershell
$ErrorActionPreference = 'Stop'
Import-Module ([WildcardPattern]::Escape("$PWD/tests/test_support/CargoArtifact.psm1"))
Import-Module ([WildcardPattern]::Escape("$PWD/tests/test_support/CapturedCommand.psm1"))

function Invoke-CheckedCommand([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with code $LASTEXITCODE" }
}

function Build-Cytlusc([string]$TargetDir, [string]$Name) {
    $arguments = @(
        'build', '--locked', '--bin', 'cytlusc', '--target-dir', $TargetDir,
        '--message-format=json-render-diagnostics'
    )
    $build = Invoke-CapturedCommand -Name $Name -FilePath (Get-Command cargo -CommandType Application).Source `
        -ArgumentList $arguments -WorkingDirectory $PWD.Path -LogDirectory $run
    Set-Content -LiteralPath (Join-Path $run "$Name.exit-code.txt") -Value $build.ExitCode -Encoding UTF8
    if ($build.ExitCode -ne 0) { throw "$Name exited with code $($build.ExitCode)" }
    Get-CytlusCargoExecutable $build.StdoutText
}

$startCommit = '1d2ed3b00c85f772806dc24e3e63954eeec40bfb'
$logs = Join-Path $PWD.Path 'target/test-logs/checked-shifts'
$run = Join-Path $logs "compat-$([guid]::NewGuid().ToString('N'))"
$startTree = Join-Path $run 'start-src'
New-Item -ItemType Directory -Path $run | Out-Null
Invoke-CheckedCommand git @('worktree', 'add', '--detach', $startTree, $startCommit)
$startHead = (Invoke-CheckedCommand git @('-C', $startTree, 'rev-parse', 'HEAD')).Trim()
$startStatus = Invoke-CheckedCommand git @('-C', $startTree, 'status', '--porcelain=v1', '--untracked-files=all', '--ignored')
if ($startHead -cne $startCommit -or $startStatus) { throw 'Expected a clean checkout at the pinned start commit' }
Push-Location -LiteralPath $startTree
try { $checkedShiftsStart = Build-Cytlusc (Join-Path $run 'start-target') 'start-build' }
finally { Pop-Location }

$currentHead = (Invoke-CheckedCommand git @('rev-parse', 'HEAD')).Trim()
$cytlusc = Build-Cytlusc (Join-Path $run 'current-target') 'current-build'
$buildRecord = Join-Path $run 'compiler-builds.json'
@{
    start = @{ commit = $startHead; executable = $checkedShiftsStart; sha256 = (Get-FileHash -LiteralPath $checkedShiftsStart -Algorithm SHA256).Hash }
    current = @{ commit = $currentHead; executable = $cytlusc; sha256 = (Get-FileHash -LiteralPath $cytlusc -Algorithm SHA256).Hash }
} | ConvertTo-Json | Set-Content -LiteralPath $buildRecord -Encoding UTF8

function Confirm-CompilerBuilds {
    $record = Get-Content -LiteralPath $buildRecord -Raw | ConvertFrom-Json
    if ($record.start.commit -cne $startCommit -or $record.current.commit -cne $currentHead -or
        $record.start.executable -cne $checkedShiftsStart -or $record.current.executable -cne $cytlusc) {
        throw 'Compiler build record does not match the selected revisions and artifacts'
    }
    foreach ($build in @($record.start, $record.current)) {
        if ((Get-FileHash -LiteralPath $build.executable -Algorithm SHA256).Hash -cne $build.sha256) {
            throw "Compiler SHA-256 mismatch for $($build.executable)"
        }
    }
}

Invoke-CheckedCommand cargo @('test', '--locked', '--test', 'checked_shifts', '--test', 'wrapping_checks')
Invoke-CheckedCommand cargo @('test', '--locked', '--lib', 'unlisted_overflow_style_names_stay_undefined')
Invoke-CheckedCommand python @('-B', 'tests/checked_shifts/run_matrix.py', '--compiler', $cytlusc, '--logs', $logs, '--check-negative-controls')
Confirm-CompilerBuilds
Invoke-CheckedCommand python @('-B', 'tests/checked_shifts/compat.py', '--start', $checkedShiftsStart, '--current', $checkedShiftsStart, '--logs', $logs, '--build-record', $buildRecord, '--check-negative-controls')
Confirm-CompilerBuilds
Invoke-CheckedCommand python @('-B', 'tests/checked_shifts/compat.py', '--start', $checkedShiftsStart, '--current', $cytlusc, '--logs', $logs, '--build-record', $buildRecord)
Confirm-CompilerBuilds
Invoke-CheckedCommand pwsh @('-NoProfile', '-File', 'tests/e2e/compare_baseline.ps1', '-BaselineExe', $checkedShiftsStart, '-CurrentExe', $cytlusc, '-LogDirectory', (Join-Path $run 'e2e-compat'))
Invoke-CheckedCommand pwsh @('-NoProfile', '-File', 'tests/run_compact.ps1')
Invoke-CheckedCommand cargo @('fmt', '--check')
Invoke-CheckedCommand cargo @('clippy', '--locked', '--all-targets', '--', '-D', 'warnings')
Invoke-CheckedCommand cccc @(
    '--no-cache', '--table', 'src/checked_operations.rs', 'src/validated.rs', 'src/codegen.rs',
    'src/codegen/arithmetic.rs', 'src/cnames.rs', 'src/semantic/typing.rs', 'tests/checked_shifts.rs',
    'tests/wrapping_checks.rs'
)
```

CI の専用ステップは `python3 -B tests/checked_shifts/run_matrix.py --compiler target/debug/cytlusc --logs target/test-logs/checked-shifts --check-negative-controls` を実行する。

32構成の runner はガイド例のビルドで共通処理を用意し、行列の他の実行入力でも再利用する。例は freestanding の単独リンク。`CYTLUSC` は対象 CLI、`CC` は `gcc` または `clang`、`STD` は `c99`、`c11`、`c17`、`c23`、`OPT` は `-O0` または `-O2`、`OUT` は構成別の出力先とする。hosted では `--freestanding`・`-ffreestanding`・`-fno-builtin` を外す。観測用の `driver.c` は通常のホスト用 C として共通の規格・最適化・警告引数で別のオブジェクトにコンパイルし、生成 C のオブジェクトとリンクする。

```sh
"$CYTLUSC" --freestanding tests/checked_shifts/standalone.cyt > "$OUT/standalone.c"
"$CC" "-std=$STD" "$OPT" -Wall -Wextra -Werror -pedantic-errors -ffreestanding -fno-builtin -c "$OUT/standalone.c" -o "$OUT/standalone.o"
"$CC" "-std=$STD" "$OPT" "$OUT/standalone.o" -o "$OUT/standalone"
"$OUT/standalone"
```

runner は standalone とガイドの終了値42、空の標準出力・標準エラーを成功条件として扱う。個々の行列対照は `--negative-control value` などで起動でき、集計からは対照用子プロセスの非ゼロ終了と検出箇所を検証する。

## まとめ

呼び出しは既存の型付けと評価計画を通し、保持された内部関数でシフト量を検査して標準 `Option<T>` を作る。C の値域確認、両プロファイルの32構成、開始版とのバイト比較で、値・中断時の副作用・停止入口の条件を検証する。

## 要件との対応（Requirements Traceability）

| 要件 | 設計 | 検証 |
|---|---|---|
| 1.1 | §1 の組み込み登録・直接 import と標準型 | 8型の公開 API と32構成の実行。 |
| 1.2 | §1、§2 の同梱モジュール ID による直接 import 検査 | import なし、間接 import、ローカルの `std.cyt`。 |
| 1.3 | §1 の標準 enum の具体化、§4 の variant 構築 | 束縛、引数渡し、返却、`match`、`?`、利用者定義型の拒否。 |
| 1.4 | §2 の値参照・修飾・型引数・定数文脈の解決 | 正確な文言と範囲、空の C。修飾呼び出しは import の有無を両方実行。 |
| 2.1 | §1 の型供給と `i32` へのフォールバック | 片側確定、標準 `Option<整数>`、期待型なし、適用外の期待型と `?`。 |
| 2.2 | §2 の5段階と独立した引数診断 | 条件を重ねる対照、`missing`、非整数と整数型不一致の位置。 |
| 2.3 | §2 の既存リテラル確定、値域と負号の拒否 | 幅を超えるリテラルと符号なし負号。 |
| 3.1 | §4 の折り返す左シフトと論理・算術右シフト | 全8型の境界、`i8/u8` 全組合せ、負値と符号境界。 |
| 3.2 | §4 のシフト前の量判定と `None()` | 範囲外のリテラル、定数式、実行時値。 |
| 3.3 | §3 の呼び出し順と中断の経路 | 破棄、第1・第2引数の停止、`Option?`・`Result?` と後始末の全トレース。 |
| 3.4 | §4 の C99 値域、§5 の停止入口とヘッダ | 生成 C の確認、符号境界、停止依存の検査、補助 C なしのリンク。 |
| 3.5 | §5 の `FunctionId` による命名と保持 | 名前の衝突、モジュール間、既存演算との共存、未到達ヘルパ。 |
| 4.1 | §5 の出力条件と開始版との互換性 | `1d2ed3b` の開始版と両プロファイルの生バイト比較。 |
| 4.2 | File Structure Plan の未実装予約名の対照置換 | `checked_pow` の未定義診断を既存の2テストで照合。 |
| 4.3 | 負の対照とガイドの利用例、予約名節の更新 | 独立アンカーの抽出・実行、既存例と未実装一覧の差分照合。 |
| 4.4 | 型と診断、生成 C の行列とトレース、負の対照とガイド | 32構成それぞれの生成 C の構造検査、5種の負の対照、単独リンク、裸の動的 `<<` の停止、CI の証跡。 |
