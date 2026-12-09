# Requirements Document

## Introduction

Cytlus は同梱の標準モジュール `std` を通じて `std.Option<T>`、`std.Result<T, E>`、および比較・交換・判定・変換の標準汎用関数（`std.min`・`std.max`・`std.clamp`・`std.swap`・`std.is_some`・`std.is_none`・`std.unwrap_or`・`std.is_ok`・`std.is_err`・`std.ok_or`・`std.ok`）を提供する。現状では、`import bytes;` で利用する `bytes.find` の戻り値が `std.Option<i64>` であるにもかかわらず、呼び出し元の `.cyt` ファイルに `import std;` を書かなければ `unknown module \`std\`` となり、`match` や標準関数を利用できない。また、root と同じディレクトリに大文字小文字まで一致するローカルの `std.cyt` を置くと同梱 `std` の代わりに選ばれるため、同一ディレクトリ内の全ファイルの `Option`・`Result`・`?`・`checked_*`・イテレータ `for` の前提が気づかないうちに切り替わり得る。

本仕様では、すべての `.cyt` ファイルで `import std;` を書かずに同梱 `std` を `std.` 経由で利用できるようにし、`std` を予約されたモジュール名としてローカル `std.cyt` の上書き規則を廃止する。明示的な `import std;` は互換性のために受理して無操作とし、未使用の同梱 `std` 関数を生成 C に出力しない既存契約は維持する。

## Boundary Context

- **In scope**:
  - すべての `.cyt` ファイル（root ファイル、ユーザー定義の import 先モジュール、単一ファイル向け公開コンパイル API 入力を含む）における `import std;` なしでの同梱 `std` の型・列挙子・関数（`std.` 修飾参照）および `checked_*` の利用。
  - 明示的な `import std;` の後方互換（無操作としての受理、重複・位置誤りの既存診断の維持）。
  - モジュール名 `std` の予約（ディレクトリ参照型の入口での完全一致 `std.cyt` エントリの拒否、および導入済みモジュール名と衝突する各種宣言名・束縛名 `std` の拒否）。
  - `std` や `checked_*` を参照しない入力における既存生成 C・診断の互換維持、ならびに未使用同梱 `std` 関数の生成 C 出力除外の維持。
  - 言語仕様・関連ガイド・README・steering・ロードマップの更新、ならびに文書掲載例とディレクトリ・CLI 試験の検証。
- **Out of scope**:
  - `Some(1)`・`Option<i32>`・`min::<i32>(1, 2)` のように `std.` 接頭辞を省略した非修飾名の導入（型推論と合わせて別仕様で検討する）。
  - `bytes` モジュールや一般のユーザーモジュールの自動読み込み（`import bytes;` の必須要件および完全一致ローカル `bytes.cyt` による上書き規則は変更しない）。
  - 同梱 `std` への新たな関数・型の追加、型引数の推論、トレイト・`Option`・`Result`・`?`・`errdefer`・`checked_*`・イテレータ自体の意味論の変更。
  - `struct` フィールド名、`enum` 列挙子名、`trait`/`impl` のメソッド名、`struct`/`enum` の型仮引数名、`trait` シグネチャ内の仮引数名に対する新規の `std` 禁止（通常の import 済みモジュール名に対する既存規則のままとする）。
  - 文字列だけを受け取る単一ファイル向け公開コンパイル API（`compile`・`compile_with_profile`）での `source_name` に対するローカルファイル衝突検査（ディレクトリ探索を行わないため、`source_name` に `"std.cyt"` が渡されてもディレクトリ上の `std.cyt` 衝突としては拒否しない）。
  - 承認済みまたは既存の過去仕様文書（`standard-option-result`、`checked-addition`、`checked-subtraction-negation`、`checked-multiplication`、`checked-division`、`checked-remainder`、`checked-shifts`、`postfix-propagation`、`postfix-option-propagation`、`result-errdefer`、`module-imports`、`bundled-byte-search`、`iterator-for`、`std-core-functions`）の原文書き換え（置き換え関係は `.kiro/steering/roadmap.md` の Superseded Ownership で記録する）。
- **Adjacent expectations**:
  - 同梱 `std` が提供する型（`std.Option<T>`・`std.Result<T, E>`）と汎用関数11個の型検査・境界・評価順序・所有権・到達可能性・生成 C 契約は、`standard-option-result` および `std-core-functions` に従う。
  - `?` 伝播・`errdefer`・`checked_*`・`bytes.find`・イテレータ `next` の戻り値型整合は、それぞれの既存仕様の振る舞いに従う。
  - ディレクトリ探索における大文字小文字の厳密一致判定（`Std.cyt` 等を `std.cyt` と同一視しないこと）、root ファイル自身の読込エラー処理、および探索 I/O 失敗時の診断報告は、既存のモジュール探索規則に従う。

## Requirements

### Requirement 1: 同梱 `std` の自動読み込み

**Objective:** 利用者として、すべての `.cyt` ファイルで `import std;` を書かずに同梱 `std` の型・列挙子・関数や関連構文を使いたい。

#### Acceptance Criteria

1. When ソースファイル（root ファイル、import されたユーザーモジュール、または単一ファイル向け公開コンパイル API の入力）が `import std;` を記述せずに `std.Option<T>`、`std.Result<T, E>`、その列挙子構築・パターン（`std.Option::Some`、`std.Option::None`、`std.Result::Ok`、`std.Result::Err`）、または同梱 `std` の公開汎用関数11個（`std.min`、`std.max`、`std.clamp`、`std.swap`、`std.is_some`、`std.is_none`、`std.unwrap_or`、`std.is_ok`、`std.is_err`、`std.ok_or`、`std.ok`）や定数式・未定義メンバーを含む `std.` 修飾参照を書く場合、the compiler shall 同梱 `std` の該当モジュールへ解決したうえで既存規則どおり型検査・診断・C コード生成を行い、hosted と `--freestanding` の両プロファイルで一貫して動作する。
2. When ソースファイルが `import bytes;` だけを書いて `import std;` を書かずに `bytes.find` の戻り値（`std.Option<i64>`）を `match`・`let-else`・`?`・`std.is_some`・`std.unwrap_or` 等で扱う場合、the compiler shall 同梱 `std` の `Option` として型を整合させ、診断なしでコンパイルする。
3. When ソースファイルが `import std;` を書かずに `checked_add`・`checked_sub`・`checked_neg`・`checked_mul`・`checked_div`・`checked_rem`・`checked_shl`・`checked_shr` を呼び出す場合、または `std.Option<T>` / `std.Result<T, E>` を用いる後置 `?`・`std.Result<T, E>` を返す関数の `errdefer`・`std.Option<T>` を返す `next` メソッドによるイテレータ `for`（呼び出し元とは別モジュールで `next` を定義する構成を含む）を使う場合、the compiler shall 同梱 `std` の型に結び付けて各機能の既存契約どおりに検証・コンパイルする。
4. When root ファイルと別モジュールの双方が `import std;` を書かずに `std.Option<T>` または `std.Result<T, E>` を関数シグネチャ・構造体フィールド・型実装経由で受け渡しする場合、the compiler shall 両モジュールで同一の同梱 `std` 型として扱う。
5. If ソースファイルが `Some(1)`・`Option<i32>`・`min::<i32>(1, 2)` のようにユーザー定義の同名宣言を持たないまま `std.` 接頭辞を省いて同梱 `std` の型・列挙子・関数を参照する場合、the compiler shall 暗黙の非修飾解決を行わず、既存の未定義診断で拒否する。

### Requirement 2: 明示的 `import std;` の後方互換

**Objective:** 保守者として、既存の `import std;` を含むソースや文書が変更なしで同じ結果になるようにしたい。

#### Acceptance Criteria

1. When ソースファイルの先頭 `import` 節に `import std;` が1回だけ書かれている場合、the compiler shall その `import std;` を受理して無操作として扱い、受理ケースでは `import std;` を省略した場合と同一の生成 C バイト列を出力し、拒否ケースでは `import std;` 行の有無による位置ずれを除き、受理・拒否・診断件数・順序・文面・各対象行内の相対範囲が一致する診断を報告する。
2. If 同一ソースファイルに `import std;` が2回以上書かれている場合、the compiler shall 2回目以降の重複に対して既存の重複 `import` 診断（``duplicate import `std` ``）を報告する。
3. If `import std;` が関数や型などの通常宣言の後に書かれている場合、the compiler shall 既存の構文エラーとして拒否する。

### Requirement 3: モジュール名 `std` の予約とローカル `std.cyt` の禁止

**Objective:** 利用者として、ローカルファイルや宣言名の衝突によって気づかないうちに標準型の定義が差し替わる事故を防ぎたい。

#### Acceptance Criteria

1. When ディレクトリからモジュールを読み込むコンパイル入口（`cytlusc` CLI および複数ファイル公開コンパイル API）で root ファイルが正常に読み込めた状態で、root ファイルと同じディレクトリに大文字小文字まで完全一致する `std.cyt` エントリが存在する場合（root ファイル自身が実在する完全一致 `std.cyt` である場合、および同ディレクトリの別エントリが通常ファイル・ディレクトリ・読込不能ファイルである場合を含む）、the compiler shall ソース内に `import std;` や `std.` 参照が無くても生成 C を出力せずにコンパイルを失敗させ（`cytlusc` CLI では終了コード1・空の標準出力とする）、モジュール名 `std` が予約済みでありローカルの `std.cyt` を使用できないことを示す診断を報告する。
2. If `std.cyt` 自身が root ファイルとして指定され、かつディレクトリや読込不能により root ファイル自体を読み込めない場合、the compiler shall 既存の root ファイル読込失敗診断を報告する。
3. If 3.1 の完全一致 `std.cyt` エントリが存在し、かつ同ソースに `import std;` が書かれている場合、the compiler shall ローカル `std.cyt` を読み込まず、かつ同梱 `std` へ暗黙フォールバックせず、予約済みエラーの診断を重複させずに報告する。
4. If root ディレクトリにおける `std.cyt` の存在検査が I/O エラーで失敗した場合、the compiler shall 同梱 `std` へフォールバックせず、ソース内の `import std;` の有無にかかわらずディレクトリ検査エラーの診断を重複させずに報告する。
5. When root ディレクトリに大文字小文字が異なる `Std.cyt` 等が存在し、完全一致の `std.cyt` エントリが存在しない場合、the compiler shall 大文字小文字の異なるファイルを `std.cyt` と見なさず、同梱 `std` を用いて通常どおりコンパイルする。
6. If ユーザーファイルが `std.` の参照や `import std;` の有無にかかわらず、トップレベル関数・`extern "C"` 関数・`struct`・`enum`・`trait`・名前付き定数・通常関数および `impl` メソッドとクロージャリテラルの仮引数・ローカル束縛（パターン束縛および反復変数を含む）・汎用関数の型仮引数として `std` という名前を宣言する場合、the compiler shall モジュール名 `std` との衝突を示す診断で拒否する。
7. The compiler shall `bytes` モジュールに対する既存規則（使用ファイルでの直接 `import bytes;` の必須要件、および完全一致するローカル `bytes.cyt` の優先規則）を変更せず維持する。

### Requirement 4: 未使用コードの除外・互換性・文書

**Objective:** 利用者・保守者として、`std` を使わないコードの出力が変わらず、公式文書と検証例が新しい規則に一致していることを確認したい。

#### Acceptance Criteria

1. Where ソースプログラムが `std.` 修飾参照・`import std;`・`checked_*` 呼び出しを含まず、`std` 名の宣言も含まず、かつ root ディレクトリの `std.cyt` 存在検査が I/O エラーなく完了して完全一致の `std.cyt` が存在しない場合、the compiler shall 本仕様導入前と同一の受理・拒否、診断件数・順序・文面・ファイル相対範囲、および生成 C バイト列を hosted と `--freestanding` の両プロファイルで維持する。
2. Where ソースプログラムが `std.Option<T>`・`std.Result<T, E>`・`checked_*`・`bytes.find` だけを使用し、同梱 `std` の公開汎用関数11個を修飾参照しない場合、the compiler shall 未使用の同梱汎用関数11個を一切生成 C に出力せず、両プロファイルで受理・拒否、診断件数・順序・文面・ファイル相対範囲、および生成 C バイト列を本仕様導入前（`import std;` あり・なし相当の既存挙動）と同等に維持する。
3. While 本仕様が `standard-option-result`、`checked-addition`、`checked-subtraction-negation`、`checked-multiplication`、`checked-division`、`checked-remainder`、`checked-shifts`、`postfix-propagation`、`postfix-option-propagation`、`result-errdefer`、`module-imports`、`bundled-byte-search`、`iterator-for`、`std-core-functions` のローカル `std.cyt` 優先・`import std;` 必須の記述を置き換える状態でも、the project shall それら過去の仕様書本文を書き換えず、`.kiro/steering/roadmap.md` の Superseded Ownership 表へ置き換え関係を記録する。
4. The project shall `docs/LANGUAGE_SPEC.md`、`docs/STD.md`、`docs/TRAITS.md`、`docs/GENERIC_TYPES.md`、`README.md`、`README.ja.md`、`.kiro/steering/product.md`、`.kiro/steering/tech.md` を更新し、`import std;` なしで `std.` を参照できること、明示的な `import std;` が互換用の無操作であること、ローカル `std.cyt` および対象宣言位置での識別子 `std` が予約により禁止されることを明記し、文書に `import std;` 省略の受理例および識別子 `std` 衝突等の単一ファイル拒否例を掲載する。
5. When 公開文書およびコンパイラ結合試験を検証する場合、the verification suite shall 文書に掲載された単一ファイルの代表受理例（`import std;` を省いた `std.` 参照・`bytes.find`・`checked_*` 等）を GCC と Clang の C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding の 32 構成で警告なく期待どおり実行し、文書掲載の単一ファイル拒否例およびディレクトリ配置を伴う複数ファイル拒否例（ローカル `std.cyt`、存在検査 I/O エラー、識別子 `std` 衝突、非修飾 `Some(1)` 等）の終了コード・空の標準出力・診断件数・順序・文面・範囲を両プロファイルで確認する。
