# Design Document: std-core-functions

## Overview

同梱 `std` に比較、交換、`Option`・`Result` の判定と変換を行う11個の `pub fn` を追加する。処理は Cytlus で記述し、`std.min::<i32>(a, b)` のような既存のモジュール修飾呼び出しで使う。汎用関数の具体化と到達可能性を使って、必要な具体化を hosted と freestanding の生成Cに出力する。設計の確認対象は `spec/std-core-functions` の `7f1b651b2af8b2950990c2b11bf6588732e5094d`。

## Architecture

```mermaid
flowchart LR
    Input[利用者のソース] --> Loader[既存のモジュールローダー]
    Std[同梱の std.cyt] -->|ローカル版が無い場合| Loader
    Loader --> Program[モジュールを結合した AST]
    Program --> Const[既存の定数式検査]
    Program --> Typing[関数解決・境界・借用の検査]
    Typing --> Instances[汎用関数の具体化]
    Instances --> Bodies[本体ごとの呼び出し辺と評価計画]
    Bodies --> Keep[既存の出力起点からの到達可能性]
    Bodies --> C[生成C]
    Keep --> C
```

## Boundary Commitments

- 本仕様が追加するのは、同梱 `std` の11個の関数、利用文書、互換性と実行結果を確認する検証である。関数は同じモジュールの既存の `Option<T>` と `Result<T, E>` を使う。
- モジュール探索、関数解決、`Copy`・`Ord`、借用・move、評価計画、具体化、C出力の契約を流用する。`BundledStd.module` は引き続き同梱型の識別に使う。
- 互換比較はファイル内の診断範囲と生成Cのバイト列まで検査する。同梱 `std` の追加名を対象とする修飾参照は、その文脈の既存規則で解決する。

## Out of Boundary

- `impl<T>` によるメソッド、型引数推論、定数呼び出し、追加の数学関数、コレクション、文字列専用の API（`str` を各関数に使えるかどうかは型境界に従う。`Copy` を満たすので `swap` には使えるが、`Ord` を満たさないので `min`・`max`・`clamp` には使えない）、I/O、アロケーション。
- 浮動小数点の全順序、借用の重複判定の変更、Cツールチェーンがオブジェクトに導入する補助関数の契約変更。

## Allowed Dependencies

- コンパイラは `src/modules.rs` の同梱モジュール経路、明示型引数付き通常呼び出し、組み込み境界、参照、`match`、既存の具体化・C生成に依存する。同梱ソースの取り込みは `bytes` と同じ `include_str!` を使う。
- 検証は公開API、Python標準ライブラリ、PowerShell の `CargoArtifact.psm1` と `CapturedCommand.psm1`、既存の GCC・Clang と freestanding テスト用ハンドラを使う。

## Revalidation Triggers

- ローダーの探索順、直接 import、`BundledStd` や同梱 enum の宣言元を変更した場合は、1.2〜1.4、4.1〜4.2、5.1、7.1〜7.3 を再検証する。
- 境界、浮動小数点比較、借用・move、引数の評価や停止経路を変更した場合は、1.5 と要件2〜5の関連ケースを再実行する。
- 具体化キー、出力起点、C名、診断の出力順・範囲、profile ごとの前置部、掲載例の抽出・行列を変更した場合は、要件6と要件7の関連ケースを再実行する。

## Components

### 同梱ソースとモジュール探索

- `src/stdlib/std.cyt` の先頭は、開始版の `STANDARD_MODULE` の文字列値と、2宣言の順序、空白、各行末の LF を含めてバイト一致させる。その直後から11個の `pub fn` を置く。`.gitattributes` で LF を固定する。`src/modules.rs` は `include_str!("stdlib/std.cyt")` でビルド時に内容を取り込み、表示名 `<cytlus:std>` と同梱モジュール識別を保つ。同梱版の内容はビルドしたコンパイラに固定される。検証の版識別にはソースのコミットと `cytlusc` の SHA-256 を使い、未コミットの実装版ではビルドしたソースの差分も記録する。
- `load_import` は root ディレクトリで大文字小文字まで一致する `std.cyt` を探す。存在判定が `Ok(true)` ならローカル版、`Ok(false)` なら同梱版をロードし、探索エラーは既存の診断に従う。`load_file` が記録する import の辺はファイルごとであり、`bytes` による `import std;` は利用者のファイルからの直接 import を代替しない。
- `<cytlus:std>` の既存の enum は同じ宣言元で解決する。`bytes.find` は通常の import と `std.Option<i64>` を使う。`checked_operations::attach`、`ResolvedGlobals::standard_enum` / `standard_propagation` / `standard_result`、iterator の `next` の戻り値検査は既存の `BundledStd.module` を使う。ローカル版からは同梱モジュールの識別子を作らない。

### 修飾名の解決と型検査

- 通常式の `type_call` は `resolve_qualified_callee` で直接 import 先の宣言を検索し、公開性を検査する。`call_signature` は型引数を要求し、具体型や転送された型引数の境界を既存の汎用関数検査に渡す。`check_call_arguments` と `type_argument` が値引数と参照引数を検査する。
- 型引数のない通常の `std.min(1, 2)` では `call_signature` が `std.min` の範囲に既存診断を出す。定数初期化子の `std.min(1, 2)` は `const_eval/index.rs` / `check.rs` の定数関数の検索を通り、`undefined const function` になる。`std.min;` は通常の修飾値の検索を通り、公開関数を値として使った診断になる。
- `std` のメンバー追加で利用者の非修飾名を登録しない。ユーザー側の同名関数、ローカル変数、ローカル `std.cyt` の同名メンバーは既存の検索経路で解決する。

### 比較・参照先の交換

| 公開署名 | 関数本体 |
|---|---|
| `min<T: Copy + Ord>(a: T, b: T) -> T` | `b < a` が真なら `b`、残りは `a` を返す。 |
| `max<T: Copy + Ord>(a: T, b: T) -> T` | `a < b` が真なら `b`、残りは `a` を返す。 |
| `clamp<T: Copy + Ord>(x: T, lo: T, hi: T) -> T` | `hi < lo` または `x < lo` が真なら `lo`、それ以外で `hi < x` が真なら `hi`、残りは `x` を返す。 |
| `swap<T: Copy>(a: &mut T, b: &mut T)` | `a` の参照先からコピーした値を一時値に保持し、`a = b`、`b = 一時値` の順に参照先を更新する。 |

比較は `typing.rs` の組み込み `Ord` と `<` を使う。比較する値は呼び出し時に評価済みで、返却する値は選んだ引数から取る。`f32`・`f64` では NaN を含む `<` は偽、符号付きゼロ同士も `<` は偽になる。`clamp(NaN, 7.0, 2.0)` は `lo` の `7.0`、`min(-0.0, +0.0)` は `a` の負のゼロを返す。

`swap` の参照仮引数に対する読み取り・代入は参照先に対して行われる。`Copy` により参照先の読み取りと置換を許す。交換する値は関数に入った時点の参照先の値である。借用できる場所、可変性、重なりは `check_call_arguments` / `ReferencePlacePath::overlaps` と既存の式全体の参照検査に従う。固定添字が異なる場所と、同じ配列の実行時添字で重なり得る場所を既存規則で区別する。

### enum の観察と値渡し

| 公開署名 | 関数本体 |
|---|---|
| `is_some<T>(value: &Option<T>) -> bool` | 共有参照の `match` で `Some(_)` なら `true`。 |
| `is_none<T>(value: &Option<T>) -> bool` | 共有参照の `match` で `None()` なら `true`。 |
| `is_ok<T, E>(value: &Result<T, E>) -> bool` | 共有参照の `match` で `Ok(_)` なら `true`。 |
| `is_err<T, E>(value: &Result<T, E>) -> bool` | 共有参照の `match` で `Err(_)` なら `true`。 |
| `unwrap_or<T>(value: Option<T>, fallback: T) -> T` | 所有 `match` で `Some` のペイロードまたは `None()` の場合の `fallback` を返す。 |
| `ok_or<T, E>(value: Option<T>, error: E) -> Result<T, E>` | 所有 `match` で `Some` のペイロードから `Result::<T, E>::Ok`、`None()` なら `error` から `Result::<T, E>::Err` を構築する。 |
| `ok<T, E>(value: Result<T, E>) -> Option<T>` | 所有 `match` で `Ok` のペイロードから `Option::<T>::Some`、`Err(_)` なら `Option::<T>::None()` を構築する。 |

述語はペイロードを `_` で照合するため、move 型を含む enum も共有借用の後に利用できる。変換は既存の値渡しと所有 `match` を使う。`Some` を渡す場合も `fallback` または `error` は通常の実引数として評価され、値渡しした move 型は戻り値に選ばれるかどうかにかかわらず消費される。

### 引数の評価計画

通常の呼び出しで記録するオペランド列を `semantic/evaluation.rs` の `OrderedValues`・`ReferencePlace` などの既存計画に渡す。`codegen.rs` と `codegen/sequencing.rs` の既存の退避・参照アドレスの出力を使う。先行する式が正常に終了した場合に次の実引数を1度評価し、すべて完了してから関数本体を実行する。添字の範囲違反による停止と `?` による早期返却は既存の経路を通る。

### 汎用関数の具体化・到達可能性・C名

- `requires_function_instances` は、結合後のプログラムに汎用関数の宣言、または関数本体内の明示型引数付きの呼び出しがあると真になる。同梱 `std` を読み込むだけでも新しい宣言があり、利用者側に汎用関数や明示型引数付き呼び出しがなく、新APIを参照しない入力まで汎用関数の解析経路へ切り替わる。切替先の `check_declaration_bodies` は宣言時診断を `(start, end)` で整列して重複を除く。`Worklist::into_codegen` はソース位置順の型に関数別の使用型・評価用一時変数の型・リテラル本体の使用型を加え、集約型の定義順を組み直す。
- 経路によって診断の発生条件も違う。汎用型の経路は他の診断がない場合に限って集約サイズを検査し、汎用関数の経路は本体検査の後にサイズ診断を加える。このため `import std;` の後に `let a: [i64; 2305843009213693952] = missing;` のような入力があると、サイズ超過と独立したエラーが併発し、診断の件数が変わり得る。経路を切り替えても、既存の診断が出る条件（併発時に出るか出ないかを含む）は開始版と同じに保つ。
- 接続前に切替専用の凍結ケースを通常経路とテスト専用の同梱ソース差し替え経路に通す。7.1 対象で差が出た場合の修正担当は次のとおり。開始版の診断列と生成Cを受入基準にして、差が出た入力の回帰検査を残す。
  - Task 3.1: `validated.rs` の経路選択と `worklist.rs` の型収集・定義順。受理例の生成Cを一致させ、拒否例の差分を採取する。
  - Task 3.2: `functions.rs` の宣言時診断の整列・重複除去と、サイズ診断の発生条件。拒否例の診断列を一致させる。
  - Task 3.3: 同梱版の接続と、新関数の宣言・呼び出し・具体化の検証。
- `InstanceKey` は宣言の `FunctionId` と順序付きの具体型引数を持ち、`Worklist` は同じキーの具体化を再利用する。具体化の検査は import 先の未到達な非汎用関数からも要求され得る。C出力の可否は `KeepSet::compute` が別に決める。
- 出力起点は既存の root モジュールの非具体化・非 impl の関数定義と `export` された関数定義である。`KeepSet` はこれらの本体（内包するリテラル本体を含む）から `CallTarget::Direct` をたどる。同梱関数の公開性だけでは起点にならない。`src/codegen.rs` は到達可能な関数の同じリストからプロトタイプと本体を出力する。`src/cnames.rs` の `cytlus_generic_fn_...` の割り当てを使う。
- freestanding は既存の `<stdint.h>` と `<stdbool.h>` の前置部を使う。11個の本体自体には libc 呼び出しや Cytlus 固有のランタイム依存が生じる操作を置かない。利用者側の添字などは既存の trap 契約に従う。集約の通常の代入から C ツールチェーンが補助関数を出す場合は、既存の freestanding の構築・リンク契約に従う。 [freestanding向けの出力](../../../docs/LANGUAGE_SPEC.md#freestanding向けの出力)

### 比較と掲載例の検証入口

- CLI の診断にはソース名・行・列とキャレットが表示される。`SourceMap::push` は直前のファイル長に応じて次のファイルの `base` を決めるので、同梱ソース後に読み込むファイルの通算 offset は移動する。互換ハーネスは同じ相対パスの入力で得たCLI出力を比較し、公開 `compile_program` の失敗結果から `SourceMap::locate` を使って診断の `(message, display_path, local.start, local.end)` を列順のまま比較する。CLIのキャレットは最初の行の末尾で切り詰められるため、公開APIでも範囲全体を観測する。 [SourceMap](../../../src/source_map.rs)・[診断の表示](../../../src/diagnostic.rs)
- 公開文書は `docs/STD.md` とし、言語仕様の既存の「標準OptionとResult」節と `docs/GENERIC_FUNCTIONS.md` の自作 `unwrap_or` の例からリンクする。`tests/traits/docs.py` のマーカー、掲載ソースの抽出、CLI診断の照合を使う。掲載拒否例のファイル内バイト範囲は互換比較と同じ `diagnostics.rs` で照合する。掲載受理例の実行は `tests/std_core_functions/matrix.ps1` で行い、文書から抽出したソースを直接使う。

| `docs/STD.md` の節 | 掲載内容 |
|---|---|
| 読み込みと呼び出し | 呼び出す各ファイルでの直接 `import std;`、root と同じディレクトリでの大文字小文字まで一致する `std.cyt` の探索と同梱版へのフォールバック、明示型引数。 |
| 比較 | `min`・`max`・`clamp` の値選択、比較境界と逆順の `lo`・`hi`、浮動小数点での `<` の意味。 |
| 交換 | `swap` の `Copy` 境界、借用する場所の可変性・重複、交換後の値。 |
| 列挙子の判定 | 4つの述語と共有借用による元の値の保持。 |
| 取り出しと変換 | 3つの変換と値渡しによる所有権の移動、引数の左から右への評価、`Some` でも評価される `fallback`・`error`。 |

## Requirements Traceability

| 要件 | 実現する箇所と確認 |
|---|---|
| 1.1 | 同梱 `std.cyt` の公開汎用関数11件と同梱版を使う統合ケース |
| 1.2 | `resolve_qualified_callee`、`call_signature`、`check_call_arguments`、汎用呼び出しの転送ケース |
| 1.3 | 通常式の `call_signature` と定数式の `const_eval` の対照ケース |
| 1.4 | `load_import`、直接 import の辺、同梱・完全一致ファイル・大文字混在名・間接 import・`std.cyt` という名前のディレクトリなど探索/読み込みエラーのケース |
| 1.5 | 既存の `OrderedValues` / `ReferencePlace` と通常完了・`?`・範囲外の実行記録 |
| 2.1 | 3署名と既存の `Copy + Ord`。具体型・汎用転送・境界不適合を検査 |
| 2.2 | `min` の値選択。整数と浮動小数点で固定期待値を検査 |
| 2.3 | `max` の値選択。整数と浮動小数点で固定期待値を検査 |
| 2.4 | `clamp` の値選択。下限・上限・範囲内・逆順境界を検査 |
| 2.5 | 既存の `<` による比較と引数の返却。C側で `isnan` / `signbit` を観測 |
| 3.1 | `swap<T: Copy>` の署名と既存の可変参照引数検査 |
| 3.2 | 参照先全体のコピーと更新。交換後の両方の値を検査 |
| 3.3 | `Copy` と `ReferencePlacePath::overlaps`。move 型、読み取り専用、重複借用を拒否 |
| 4.1, 4.2 | 同梱 enum を借用する4署名と直接 import からの呼び出し |
| 4.3 | 観察 `match`。各述語の真偽を対応する enum の両バリアントで検査 |
| 4.4 | ワイルドカードによる観察と共有借用。move 型のペイロードを判定後に回収 |
| 5.1 | 同梱 enum を値で渡す3署名。move 型の場合も境界なしで具体化 |
| 5.2, 5.3, 5.4 | 所有 `match` と既存の enum 構築。各分岐のタグとペイロードを検査 |
| 5.5 | 引数の評価計画と `moves/flow.rs` の値渡し。副作用と使用後エラーで固定 |
| 6.1, 6.2 | `InstanceKey`、`KeepSet`、C生成の関数リスト。同居する到達・未到達の具体化を検査 |
| 6.3 | 既存の freestanding C 出力契約とヘッダー・生成Cの呼び出しの検査 |
| 7.1, 7.2, 7.3 | 開始版と実装版の互換ハーネス。解析経路が変わる未使用入力を含め、変更を許す修飾参照だけを版別期待値で照合 |
| 7.4 | 掲載ソースの全32構成、既存の警告フラグ、trap 終了コード43 |
| 7.5 | `docs/STD.md` の担当節と掲載内容、言語仕様と汎用関数ガイドからのリンク |
| 7.6 | `tests/traits/docs.py` の文書別抽出、必須拒否4種のCLI表示と `diagnostics.rs` のファイル内範囲、実行行列 |

## File Structure Plan

| ファイル | 変更 | 責務 |
|---|---|---|
| `src/stdlib/std.cyt` | 新設 | 2つの既存 enum と11個の公開汎用関数の同梱ソース |
| `.gitattributes` | 変更 | `src/stdlib/std.cyt` をチェックアウトでも LF に固定する |
| `src/modules.rs` | 変更 | `BundledStd` のソースを `include_str!` で取り込む |
| `src/lib.rs`、`src/iterator_syntax.rs`、`src/stdlib/bytes.cyt`、`src/checked_operations.rs`、`src/semantic.rs`、`src/semantic/iterator_for.rs` | 流用・検証 | モジュール読み込みと iterator 構文の再読込、同梱モジュールと宣言元の識別、既存の同梱モジュール利用 |
| `src/semantic/typing.rs`、`src/semantic/const_eval/index.rs`、`src/semantic/const_eval/check.rs` | 流用・検証 | 通常式と定数式の名前解決、公開性、署名、型引数と境界の診断 |
| `src/semantic/references.rs`、`src/semantic/moves/flow.rs`、`src/semantic/tagged_unions.rs` | 流用・検証 | 借用と所有権、共有参照での観察 `match` |
| `src/semantic/evaluation.rs`、`src/codegen/sequencing.rs`、`src/codegen/propagation.rs` | 流用・検証 | 引数の評価計画とCへの出力、`?` による早期返却 |
| `src/validated.rs`、`src/semantic/generic_types/functions.rs`、`src/semantic/generic_types/functions/worklist.rs` | 流用・差分が出た場合に修正 | 解析経路の選択、宣言時診断、具体化と集約型定義順 |
| `src/reachability.rs`、`src/cnames.rs`、`src/codegen.rs`、`src/creserved.rs`、`src/codegen/runtime.rs` | 流用・検証 | 到達可能性、C名・宣言・定義、freestanding のヘッダーと trap |
| `src/source_map.rs`、`src/diagnostic.rs`、`src/main.rs` | 流用・検証 | 診断の局所範囲とCLI表示の取得 |
| `tests/std_core_functions.rs` | 新設 | 同梱モジュールの選択、診断、具体化ごとの生成Cの検査 |
| `tests/std_core_functions/artifacts.ps1` | 新設 | 同じ Cargo ビルドで得たCLI・ライブラリの選択、観測器のリンク、版情報の記録 |
| `tests/std_core_functions/compat.py`、`tests/std_core_functions/compat/inventory.json`、`tests/std_core_functions/compat/README.md`、`tests/std_core_functions/compat/` の `.cyt` | 新設 | 開始版の取得手順、入力の凍結、両 profile の比較、修飾参照の期待値と受理対照の入口 |
| `tests/std_core_functions/compat/diagnostics.rs` | 新設 | 版ごとの公開APIからファイル内バイト範囲を取得する、互換比較と掲載例で共用の観測器 |
| `tests/method_syntax/compat.py`、`tests/match_patterns/compat.py`、`tests/associated_functions/compat.py`、`tests/iterator_for/compat/inventory.json` | 流用 | 比較の構成・保存・入力検証、版別期待値の手本と凍結コーパス |
| `tests/std_core_functions/matrix.ps1`、`tests/std_core_functions/matrix/` の `.cyt` | 新設 | 行列の入口と追加の実行入力 |
| `tests/std_core_functions/matrix/float_driver.c`、`tests/std_core_functions/matrix/evaluation_driver.c`、`tests/std_core_functions/matrix/expected.json` | 新設 | NaN・符号付きゼロの観測、副作用の記録、ケース・プロファイルごとの固定終了値と観測列 |
| `tests/method_syntax/matrix.ps1`、`tests/iterator_for/matrix.ps1`、`tests/arithmetic_bounds/matrix.ps1`、`tests/test_support/CargoArtifact.psm1`、`tests/test_support/CapturedCommand.psm1`、`tests/traits/matrix/handler.c`、`tests/run_compact.ps1` | 流用 | 実行構成と浮動小数点ドライバーの手本、バイナリ取得、コマンド記録、trap 終了、標準検証 |
| `docs/STD.md` | 新設 | 11関数の使い方と受理・拒否の掲載例 |
| `docs/LANGUAGE_SPEC.md`、`docs/GENERIC_FUNCTIONS.md` | 変更 | 既存説明から新しいAPI文書への案内 |
| `tests/traits/docs.py` | 変更 | `docs/STD.md` の必須例・拒否診断の検査と受理例マニフェストの出力 |
| `tests/std_core_functions/docs/expected-diagnostics.json` | 新設 | 掲載拒否例のID・プロファイルごとの順序付き診断と UTF-8 のファイル内バイト範囲 |
| `.kiro/specs/std-core-functions/validation.md` | 新設 | 最終実装版の要件別証跡、コマンド、件数、環境、未確認範囲 |

実装時は開始版の固定と互換ハーネスの対照実行を先に行う。接続前は単体テストのコンパイル1回に限り、ローダーが選んだ同梱版のソースを差し替える。iterator 構文の再読込を含め、同じソースと同梱モジュール識別を保つ。互換性を守る経路の修正、同梱ソースの接続、版別の互換期待値への切替は同梱版の統合タスクが担当する。文書を追加したら、同じ実装版のコンパイラで掲載例と追加ケースを行列に通す。

## Error Handling

| ケース | 既存の診断と範囲 |
|---|---|
| 通常式で型引数を省略 | `generic function requires explicit type arguments`。修飾された callee 全体。 |
| `const N: i32 = std.min(1, 2);` | `` undefined const function `min` ``。`min` の名前。 |
| 通常式で `std.min;` を使用 | 開始版は `` undefined name `min` in module `std` ``、追加後は `` `min` is a function, not a value ``。どちらも `std.min` 全体。 |
| `std.min::<bool>(true, false)` | `` `bool` does not satisfy built-in bound `Ord` ``。呼び出し式全体。 |
| move 型を `swap` に渡す | その型が組み込み `Copy` 境界を満たさない診断。呼び出し式全体。 |
| 借用の重複 | `overlapping reference arguments are not allowed when either is mutable`。後から重なった参照実引数。 |

公開例の診断は実装版CLIで確認した終了コード1、空の標準出力、件数・順序・文面・強調表示を固定する。同じ実装版の観測器ではファイル内の範囲の両端を固定する。借用不能や移動後使用にも既存の診断を使う。実行時の範囲外停止は生成Cの既存の trap 経路へ進む。

## Testing Strategy

**開始版と互換性。** `7f1b651b2af8b2950990c2b11bf6588732e5094d` の detached worktree を `target/std-core-functions/start-src` に置く。`artifacts.ps1` は指定されたソースの `Cargo.toml` を `cargo build --locked --lib --bin cytlusc --message-format=json-render-diagnostics --manifest-path <絶対パスのCargo.toml> --target-dir <絶対パスの出力先>` でビルドする。開始版の出力先は `target/std-core-functions/start-build`、実装版は `target/std-core-functions/current-build` とする。CLI は `CargoArtifact.psm1` の `Get-CytlusCargoExecutable` で選ぶ。同じ実行の JSON から、`reason` が `compiler-artifact`、`package_id` が選んだCLIのレコードと一致し、`target.name` が `cytlus` で `target.kind` に `lib` を含むレコードの `filenames` にある `.rlib` を1件だけ選ぶ。ビルド失敗、CLIまたは `.rlib` の候補が0件・複数件、選んだファイルが存在しない場合は失敗とする。

同一の `diagnostics.rs` を、各版をビルドした Rust ツールチェーンの `rustc --edition=2024 --crate-name std_core_diagnostics --extern cytlus=<rlibの絶対パス> -L dependency=<cytluscの出力ディレクトリ>/deps -o <観測器の絶対パス> <diagnostics.rsの絶対パス>` でリンクする。`artifacts.ps1` は CLI・`.rlib`・観測器の絶対パスと SHA-256、ソースのコミット、ビルド・リンクのコマンドとツールチェーンを出力先の `artifacts.json` に記録する。観測器は CLI と同じ作業ディレクトリ、入口パス、profile で `FsModuleSource` と `compile_program` を呼ぶ。受理では受理状態、拒否では拒否状態と順序付きの `(message, display_path, start, end)` を出力する。開発用ハーネスで受理・拒否を比較する際は、CLIの成功は終了コード0・C出力あり・標準エラーなし、拒否は終了コード1・標準出力なしとする。CLIと観測器の受理・拒否が食い違う場合や、観測器の実行・出力が不正な場合は、版別の期待差があるケースでも失敗にする。

`tests/method_syntax/compat.py` を手本に、固定入力を1つの作業用ディレクトリへ展開し、同じ相対パスと実行位置で両版を起動する。開始コミットの `tests/iterator_for/compat/inventory.json` とそこで指定する上流 inventory の入力・補助ファイルに、本仕様のケースを加える。上流からは入力とハッシュを受け継ぎ、本比較の期待値は `7f1b651` を起点に確定する。各入力×両 profile で、終了コード、生成Cのバイト列、CLIの標準エラー、公開APIが返す診断列を比較する。入力・コンパイラ・観測器のハッシュ、コマンド、版ごとの観測と比較結果を `target/test-logs/std-core-functions/` に保存する。開始版ビルド同士を比較する対照で一致を確認し、保存済み観測のコピーに対するCの1バイト、診断の件数・順序・文面・範囲の変更で比較が失敗することを確かめる。

変更期待値は凍結した入力と profile の組ごとに列挙し、`associated_functions` の先例に従って開始版・実装版をそれぞれ照合する。追加名を参照する専用入力を使って許容する差分を限定する。拒否から受理へ変わる場合は、開始版の終了コード・CLI診断・局所範囲と、実装版の終了コード・生成Cのハッシュを固定し、実装版の呼び出し先と実行結果を独立した固定期待値で確かめる。変更を許す両側の期待値をそれぞれ崩した対照で失敗し、正しい期待値に戻した対照で成功することを確かめる。

| 凍結する入力 | 照合条件 |
|---|---|
| 同梱 `std` をロードし、新APIへの修飾参照・利用者側の汎用関数宣言・明示型引数付き関数呼び出しが一切ない、解析切替専用の受理例と意味解析での拒否例 | 両 profile で、関数本体でのみ使う具体型を含む複数の集約型の定義順と生成Cの全バイト、同じ位置から始まる複数の診断を含む拒否例の件数・順序・文面・ファイル内範囲を開始版と照合する。 |
| 同梱 `std` だけを import、`bytes.find`、`Option`・`Result` の `?`、`errdefer`、`checked_*`、`std.Option` を返す iterator `next` | 新関数への参照が無い受理例の生成Cはバイト一致。既存の拒否例も同じ結果を維持する。 |
| `import std; import other;` の後に読み込む `other.cyt` の診断 | 同梱版を延長した後も、ファイル内の開始・終了と診断順が一致する。複数行の範囲を含め、APIでも両端を比較する。 |
| 利用者の裸名 `min` / `max` とローカル `std.cyt` の `std.min`（定義あり・なし） | 同梱版以外の名前解決は従来どおり。直接 import がないファイルや大小文字の異なるファイルの扱いも確認する。 |
| 同梱 `std` に対する `std.min::<i32>(1, 2)`、通常式の `std.min(1, 2)`、`std.min;` | 入力と profile ごとに開始版と実装版の期待値を固定する。受理へ変わる例は実装版の生成Cを追加の構造・実行検査に通す。両版が拒否する例は版ごとの診断を照合する。 |
| 同じ本体に追加名の参照と無関係なエラーが混在する `std.min(1, 2); missing();` | 追加名の参照そのものに付く診断だけを、版ごとに文面と範囲で特定して両版の列から除く。開始版では ``undefined function `min` `` で範囲は名前 `min` だけ、実装版では `generic function requires explicit type arguments` で範囲は修飾名 `std.min` 全体である。文面か範囲が一致しない診断は除かない。残りの診断の件数・順序・文面・ファイル内範囲を開始版と実装版で相互に照合する。実装版の観測から `missing()` の診断を削ったコピーで比較が失敗する負の対照を置く。 |
| `import std; const N: i32 = std.min(1, 2);` | 同梱関数追加後も定数式の規則で拒否し、診断は開始版と一致する。 |

**振る舞いと生成C。** 同梱版を選ぶ入力を通常のCLIで変換する。比較は符号付き・符号なし、上下限内外・逆順境界、型仮引数の転送で検査する。浮動小数点のケースでは `main` のない Cytlus 入力から生成Cを取得する。`tests/arithmetic_bounds/matrix.ps1` の手法に従い、実行用のコピーにテストドライバーを併合して同じC翻訳単位の通常関数を呼び、`f32`・`f64` の NaN、無限大、正負のゼロを渡す。`isnan` と `signbit` で選択結果を確認し、`min(-0.0, +0.0)` の符号と逆順境界の `clamp(NaN, 7.0, 2.0) == 7.0` を固定する。freestanding のヘッダーと依存の確認には併合前の生成Cを使う。`swap` は整数と `Copy` の集約、別フィールドまたは固定添字の借用で交換後の両方を検査する。述語は4種類の真偽と、共有借用の後に move ペイロードを取り出せることを確認する。変換は全分岐のタグとペイロード、`Some` を渡した場合の第2引数の副作用を検査する。値渡しした move 型の enum と、選ばれなかった `fallback` / `error` の再使用が拒否されることも確認する。

副作用の記録で引数の正常時の左から右の1回評価を確かめる。`std.clamp::<i32>(xs[i], lo(), hi())` の範囲外では `lo()` と `hi()` の記録が無く、freestanding 側の停止を確認する。第1引数の `?` で早期返却する入力も用意し、次の引数が実行されないことを検査する。結果と記録列は Cytlus の評価規則から決める。

到達可能性のケースは、root から `min::<i32>` を2回呼び、同じプログラムの到達不能な import 先の `pub fn` だけが `min::<i64>` を呼ぶ。両 profile で2箇所が同じ `i32` 用のC関数を呼び、そのプロトタイプと定義が各1件であること、`i64` 用のプロトタイプと定義が0件であることをC署名と呼び出し先で照合する。対照では import 先の関数を root から呼び、`i64` 用の宣言と定義が各1件現れることを確認する。freestanding の生成Cではインクルードを2ヘッダーに限定し、新関数だけを呼ぶケースで libc とランタイムへの呼び出しが追加されないことを確認する。利用者コードに既存の trap があるケースでは、その呼び出しを別に確認する。

**行列と掲載例。** `tests/method_syntax/matrix.ps1` を手本に、GCC・Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding の32構成を各掲載受理例と追加の正常実行例に適用する。`tests/traits.rs` の `run_c` と同じ `-pedantic-errors -Werror=implicit-function-declaration -Werror=unused-function -Werror=parentheses -Werror=unused-label -Wall -Wextra -Werror` を使う。freestanding では生成Cを `-ffreestanding -fno-builtin` で個別にオブジェクト化し、`tests/traits/matrix/handler.c` とリンクする。浮動小数点用のドライバーは実行用コピーへ足し、副作用記録用のドライバーは検証用のC関数を提供する。追加の正常・停止ケースのプロファイル、終了値、期待する出力を `matrix/expected.json` に持つ。ハンドラは43で終了する。正常終了の期待値から43を外し、停止を意図した検証専用入力で43と停止前の記録を確認する。掲載する導入例の正常終了は42。コンパイル警告、失敗、タイムアウト、構成の欠落、終了値や観測列の差を失敗とする。

`matrix.ps1` は `tests/traits/docs.py --document docs/STD.md --compiler <cytlusc> --diagnostics <観測器> --stage-examples <作業用ディレクトリ>` を呼ぶ。例の設定は文書ごとに選ぶ。`docs/TRAITS.md` では既存の `iterator-for` 必須例、既存3種類の詳細診断の接頭辞、`associated-` だけを選ぶステージング、通常の C11 実行を維持する。`docs/STD.md` では全例のマーカーに `std-core-` を求め、拒否例には詳細診断を使う。受理例 `std-core-introduction` と拒否例 `std-core-omitted-type-args`、`std-core-ord-bound`、`std-core-move-swap`、`std-core-overlapping-borrows` を必須にする。検査を通過したら、掲載したすべての受理例とその補助ファイルを抽出し、既存の `{id, entry, expected_exit}` 形式のマニフェストを出力する。行列は各IDで異なる32構成を照合する。

掲載拒否例は実装版の同じ成果物組を使い、抽出した同一の LF・UTF-8 入力を同じ作業ディレクトリ・引数で両 profile の CLI と観測器に渡す。CLI の終了コード1・空の標準出力・診断件数・順序・文面・ソース行・キャレットを掲載内容と照合する。観測器の診断列は、実装版で採取して `tests/std_core_functions/docs/expected-diagnostics.json` に固定した例ID・profile 別の期待値と照合する。位置は抽出ディレクトリからのファイル名と、UTF-8 バイトのファイル内半開区間 `[start,end)` で持つ。`Ord` の拒否例は呼び出しを複数行に分け、span より前に非ASCII文字を含める。CLI表示が同じまま終端の期待値だけを1バイト変えた対照で失敗し、復元して通ることを確かめる。拒否例の照合が完了してから受理例のマニフェストを出す。

**実行入口。** リポジトリルートから `pwsh -NoProfile -File tests/std_core_functions/artifacts.ps1 -SourceRoot <開始版または実装版のルート> -TargetDir <版ごとの絶対パス>` を版ごとに実行する。その成果物を使い、`python tests/std_core_functions/compat.py --start-artifacts <開始版のartifacts.json> --current-artifacts <実装版のartifacts.json> --run-dir <未作成のログディレクトリ> --negative-controls` と `pwsh -NoProfile -File tests/std_core_functions/matrix.ps1 -Artifacts <実装版のartifacts.json>` を個別に実行する。`python tests/traits/docs.py` と既存の `associated-` ステージングで従来の経路を確かめる。`pwsh -NoProfile -File tests/run_compact.ps1` は標準検証として別に直列実行する。各入口が実行した件数と版を `validation.md` に記録する。
