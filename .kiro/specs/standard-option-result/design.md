# 標準OptionとResultの設計

## Overview

`cytlusc`に標準モジュール1件を同梱する。`import std;`が同梱モジュールへ解決された後は、型の構築、match、所有検査、到達可能性とC生成に既存の公開ジェネリックenumの経路を使う。

### Goals

- ディレクトリ内に`std.cyt`が無い環境でも、通常関数で`std.Option<T>`と`std.Result<T, E>`を受け渡せるようにする。
- 既存のファイル探索、名前解決、所有規則を保ち、両profileの標準Cで確認する。

### Non-Goals

事前import、標準モジュールの汎用検索パス、メソッド、汎用関数、型推論、`?`、`errdefer`、`checked_*`、C ABIの追加は後続とする。

## Boundary Commitments

### This Spec Owns

- モジュール読み込みの`std`に限った解決順、同梱ソースの内容と表示名、関連する受入検証。

### Out of Boundary

- importの文法、直接importによる可視性、型の同一性・単相化、タグ付きunionの構築・match、所有検査、Cコード生成の規則は各既存仕様が所有する。

### Allowed Dependencies

- モジュール読み込みは既存の`ModuleSource`、`SourceMap`と既存parserを使う。標準2型はCytlusソースで宣言する。外部依存を追加しない。

### Revalidation Triggers

- 探索、モジュール識別または順序を変える場合は既存moduleと非generic互換を確認する。標準型宣言を変える場合は両profileの固定oracleと標準型の公開契約を確認する。

## Architecture

`cytlusc`は`FsModuleSource`とともに`compile_program`を呼ぶ。Rust APIの`compile`と`compile_with_profile`も、importを含む入力を`InMemoryModuleSource`とともに同じ経路へ送る。既存の`load_program`で解決と統合を終えた後は、通常の`validate_program`と`KeepSet`を通る。

## File Structure Plan

| パス | 責務 |
|---|---|
| `src/modules.rs` | `std`の完全一致探索と同梱ソースの選択。標準2型の宣言、既存のソースマップとimport統合 |
| `tests/standard_option_result.rs` | Rust公開API、module探索、診断、非使用時のC出力の受入テスト |
| `tests/standard_option_result/{matrix.cyt,support.cyt,cases.csv,driver.c,run_matrix.ps1}` | 両profileでの実C実行。既存の共通ランナーとCドライバーを再利用 |
| `.github/workflows/ci.yml` | 専用matrixの一括実行と既存の証拠保存への接続 |
| `README.md`、`README.ja.md`、`docs/LANGUAGE_SPEC.md`、`docs/GENERIC_TYPES.md`、`docs/TAGGED_UNIONS.md` | 利用例、探索の優先順位、提供範囲 |
| `.kiro/steering/{roadmap,tech,product}.md` | 旧要件の読み替えと実装範囲 |

## System Flows

1. 既存loaderがimport名の妥当性と同じファイル内の重複を検査する。
2. `std`の場合だけrootと同じディレクトリを大小文字まで比較して調べる。完全一致があれば従来のファイル、確認したうえで一致が無ければ同梱ソースを使う。探索に失敗した場合はimportの識別子へ診断を付ける。その他の名前は既存経路を通る。
3. loaderは選んだソースの解析、循環検査、重複読込の回避、モジュールIDの割当てを行う。各importは対象IDを受け取る。同梱ソースを複数ファイルがimportしたときは同じIDを使う。
4. 検証済みプログラムは、到達可能な具体型だけを既存のC出力へ渡す。

## Components and Interfaces

### モジュール探索

- `ModuleSource::try_exists_exact(&self, dir: &str, file_name: &str) -> Result<bool, String>`を追加し、同梱モジュールの選択時だけ使う。既定実装は`Ok(self.exists_exact(dir, file_name))`とし、既存の実装を使えるようにする。探索失敗と不在を区別できる実装は前者をエラーで返す。参照の`ModuleSource`実装もこのメソッドを委譲する。
- `FsModuleSource`はディレクトリを開けない、または完全一致の判定前に一覧の取得が失敗した場合にエラーを返す。完全一致の候補を得た後は既存と同じ読込を行う。読めないファイル、ディレクトリ、壊れたリンク、無効なUTF-8を同梱ソースで置き換えない。
- 通常のファイル名と同梱ソースは、loader内部で別の入力として扱う。同梱用のキーにはファイル名に現れないパス区切りを含め、rootの大小文字別名による照合の対象外とする。ソースマップ上の表示名は`<cytlus:std>`。同梱候補の選択はimportの場合に限り、入力rootを同梱ソースで補わない。

### 標準型宣言

- `src/modules.rs`の文字列定数に`pub enum Option<T> { None, Some(T) }`と`pub enum Result<T, E> { Ok(T), Err(E) }`の2宣言を格納する。浮動小数点の認定がコンパイラのソースとして照合する範囲に宣言も含まれる。
- 型名とvariantの解決はそのmoduleの通常の規則で行う。利用側が同名の型・関数などを既存の規則内で宣言できる。予約名や別名テーブルを増やさない。

## Requirements Traceability

| 要件 | 設計と確認先 |
|---|---|
| 1.1、1.2、1.6 | 探索順と失敗処理。標準ソース、完全一致、異なる大小文字、読込不能、探索不能 |
| 1.3、1.4、1.5 | 既存可視性、共通のmodule ID、同名宣言。複数moduleと型受け渡し |
| 2.1、2.2、2.3、2.4 | 2つの公開enumと既存の構築・網羅的match。全4variantの固定oracle |
| 2.5 | 解決・型検査の拒否例。引数個数、payloadの型と個数、異なる宣言元 |
| 3.1、3.2 | 順序を含む型引数、入れ子、copy/move、観察、defer。Rust APIとC実行 |
| 3.3 | 外部C関数とC公開関数の拒否例 |
| 3.4、3.5、3.6 | 標準Cの実行matrix、同梱の未使用時に型定義がないこと、既存入力の回帰 |

## Testing Strategy

- Rustテストで標準ソースの利用、ローカル優先、case差とroot別名、探索失敗と読込失敗、重複import、モジュール間の型共有を確認する。別moduleへのimportが呼び出し元に漏れないことと、元の利用者定義を引き続き使えることを確認する。
- Rustテストで拒否理由と位置、型定義が不要な場合のC出力を確認する。move不可の観察束縛、消費後の再使用、公開ABIへの持ち出しは既存規則で拒否されることを確認する。
- 4つのvariantと、複数moduleをまたぐ入れ子、copyとmove、deferを、小さい固定値・実行順のoracleで検査する。gcc/clang、C99/C11/C17/C23、O0/O2、hosted/freestandingの32構成を既存ランナーで実行する。
- 既存コンパイラとの非generic互換比較、module回帰、前提featureのC実行と標準14段を確認する。文書の完全な使用例は`cytlusc`から生成Cの実行まで確認し、結果を記録する。

## Error Handling

- 確認不能と読込不能はimport位置へ診断する。構文・意味診断は既存の出力順とソース位置を使う。いずれもC出力を止める。
- 失敗した検証の原本を保存し、変更に起因する失敗は独立レビューと再検証で閉じる。技術検証、GitHub上の実行、正式承認、公開を別々に記録する。
