# checked_addの設計

## Overview

`checked_add(a, b)`の型と可用条件を意味解析で検査し、8型のうち一致する整数型の内部関数へ結び付ける。内部関数は標準`Option<T>`を返す通常のCytlus関数として検証する。Cの型表現、呼び出し、評価順を生成する既存の経路へ渡す。

### Goals

- 同梱`std`の`Option<T>`を返し、利用者のconstructorとmatchに接続する。
- 符号と幅を保って加算し、範囲外を`None()`で表す。加算そのもののための停止ハンドラーを要求しない。
- `checked_add`を参照しない入力のCと診断を維持する。

### Non-Goals

減算以降のchecked演算、saturating演算、汎用関数、Cytlusの関数overload構文は後続とする。

## Boundary Commitments

### This Spec Owns

- 内蔵名の可用条件、2実引数からの型決定、整数型と内部関数の対応、加算の範囲検査と標準型の返却。

### Out of Boundary

- 標準モジュールのローカル優先と可視性、名前付きジェネリックenum、bare演算、`wrapping_*`、一般の式・関数呼び出しの評価順は既存仕様が所有する。

### Allowed Dependencies

- `ModuleId`で同梱`std`と内部moduleを識別する。`SourceMap`、既存parser、標準`Option`、`wrapping_add`・`wrapping_sub`、通常関数の型・評価・到達可能性を使う。外部依存を追加しない。

### Revalidation Triggers

- loaderの入口と選択を変更したら既存のmodule、ローカル`std.cyt`と標準型matrixを確認する。整数の型決定を共有する場合は`wrapping_*`の診断と出力比較を行う。関数への接続を変更したら評価順、defer、到達可能性とC名の回帰を確認する。

## Architecture

loaderは完全一致ファイルと同梱`std`を区別する。ソースを組み立てる段で、同梱`std`を直接importしているファイルの`checked_add`呼び出しを探す。その呼び出しがあるときに限り、内部関数を別のmoduleとして加える。名前解決済みの通常関数は、一般の検証と生成の経路で処理する。

```mermaid
flowchart LR
    Loader[モジュール読み込み] --> Attach[同梱stdの識別と内部関数の追加]
    Attach --> Types[型検査と内部関数の選択]
    Types --> Normal[既存の関数呼び出しと評価計画]
    Normal --> C[到達可能な標準C]
```

## File Structure Plan

| パス | 責務 |
|---|---|
| `src/modules.rs` | 通常の読み込み結果と同梱`std`のmodule IDをコンパイル経路へ渡す。外部用の既存読み込みAPIを維持する |
| `src/checked_addition.rs` | 内蔵名、対応する8型と内部関数名、内部moduleの生成と接続 |
| `src/lib.rs`、`src/validated.rs` | CLIとRustのコンパイル入口から信頼済み情報を意味解析へ渡す |
| `src/semantic.rs` | 検証中に用いる標準module IDと内部関数の参照を保持する |
| `src/semantic/typing.rs` | 内蔵名の解決、保留整数式の型決定、選択した通常関数の呼び出し記録 |
| `tests/checked_addition.rs` | Rust公開コンパイルAPIの型・名前・診断・生成Cの確認 |
| `tests/checked_addition/` | 固定oracle、専用matrixとそのCドライバー |
| `.github/workflows/ci.yml`、英日README、`docs/LANGUAGE_SPEC.md`、`.kiro/steering/{roadmap,tech,product}.md` | 継続検証、利用例、対応範囲 |

## System Flows

1. loaderは`ModuleInput::BundledStd`から割り当てた`ModuleId`だけを同梱版の識別に使う。ローカル`std.cyt`やユーザー入力のファイル名を同梱版として扱わない。
2. `compile_program`へ返す内部結果に、同梱moduleのIDと次に割り当てられるIDを保持する。実際に同梱版を直接importするmoduleのすべての関数bodyを既存の`body_expressions`で走査する。2引数の無修飾`checked_add`呼び出しがある場合にだけ、内部moduleを末尾へ追加する。
3. 内部moduleは同梱`std`への解決済みimportを1件持ち、8型に対応する非公開関数を定義する。実行時にそのどれか1つを選ぶ処理は生成しない。実引数の型が分かった時点でコンパイラが選ぶ。
4. 意味解析で呼び出し元の直接import、個数、型を検査する。選んだ既存の通常関数ID、値引数のspanと型を通常呼び出しの計画に格納し、その関数の戻り型を式の型にする。
5. 既存の到達可能性解析が呼び出された内部関数と必要な標準型を保持する。C生成は通常の関数を描画し、選ばれた関数で2引数の値を受け取る。

## Data Model and Interfaces

### モジュールの識別

- 同梱moduleと内部moduleはloaderまたはコンパイル入口が与えたIDで識別する。利用者は内部moduleをimportできない。内部moduleに対する名前解決はコンパイラだけが行う。標準型を定義する既存moduleのソース本文は変更しない。
- 公開の`CompileInput`、`Program`、`LoadedProgram`、既存の`load_program`、`validate_program`のシグネチャを維持する。同梱情報が必要な経路は`compile_program`の内部に追加する。importのある`compile`・`compile_with_profile`は既存の委譲で同じ経路を通る。生のASTを受け取る既存の検証入口は同梱情報を持たない。
- 内部sourceのspanは既存の`SourceMap`へ追加し、利用者sourceと分離する。利用者の名前・個数・型のエラーは呼び出しや引数に結び付ける。

### 型の決定

- `checked_add`の無修飾呼び出しだけを内蔵名として認識する。束縛規則と既存の拒否済み宣言の扱いを維持する。必要な直接importが無い場合、ローカル版しか無い場合、引数が2個でない場合は名前位置に診断する。独立した引数の型違反の走査は既存の呼び出しエラーと同様に続ける。
- 引数を2つとも通常の値式として調べてから、保留整数を既存の確定処理へ渡す。一方だけ確定していればその整数型を使う。両方が保留なら、期待型が同梱の`Option<T>`の整数具体化に一致するときだけ`T`を使い、それ以外は`i32`に確定する。期待型の一致は内部関数の実際の戻り型、または同じ宣言IDと引数を使う。名前の綴りだけで比較しない。
- 型が異なる整数、非整数、リテラルの範囲超過では計画を残さない。同じ整数型へ確定した場合、対応する内部関数IDと通常の値引数の計画を一度だけ記録する。この接続に型検査や将来のC演算の副作用を重複して登録しない。

### 内部関数の意味

- 符号付きでは`b > 0`かつ`a > MAX - b`、または`b < 0`かつ`a < MIN - b`で`None()`を返す。それ以外は`Some(wrapping_add(a, b))`。比較用の差は符号で条件を分けたうえで`wrapping_sub`を使う。
- 符号なしでは`a > MAX - b`で`None()`を返す。それ以外は同じ`Some`を返す。境界の差も`wrapping_sub`を使う。すべての差はガードが数値範囲を保証し、成功時の和は既に範囲内である。
- 通常関数の引数に一度ずつ評価結果が入った後に範囲を調べる。既存のbare加算や折り返しのC実装は変更しない。

## Requirements Traceability

| 要件 | 対応と検証 |
|---|---|
| 1.1、1.2 | 同梱moduleのID、直接import、内部関数の選択。独立したファイル・ローカル版・非importの拒否 |
| 1.3、1.4 | 標準型を返す通常関数、constructorとの型同一性。名前だけを値として使う入力を拒否 |
| 2.1、2.2、2.3 | 保留整数の確定、整数型・個数・値域の検査。注釈・引数・無注釈の別例 |
| 3.1、3.2 | 全8型で固定の成功・上下限・範囲超過。i8とu8は全組合せを広い整数型によるoracleで照合 |
| 3.3 | 通常呼び出しの評価計画。左右の観測順、結果未使用、引数側で停止する場合 |
| 3.4 | hosted/freestandingの両方で標準C。gcc/clang、C99/C11/C17/C23、O0/O2 |
| 4.1、4.2 | 既存の整数演算、module、標準型と非generic入力の回帰。新しい名前なしのC全文比較 |

## Testing Strategy and Error Handling

- 現在の公開コンパイラが`checked_add`を未定義として拒否する入力を保存する。実装後はCLIとRust APIで標準の値として使い、型を誤った入力に該当位置の診断とC出力なしを確認する。
- 出力の固定oracleはCytlusの数値範囲と標準型の意味から決める。幅すべての境界と、i8/u8全組合せを実行物で確認する。引数の停止、左右の副作用とdeferは既存の評価順基盤のテスト方法を使う。
- 新しい呼び出しを含まない標準型と既存入力を開始版と同条件で比較する。全32構成、標準14段、CIの証拠収集、利用文書の実行と独立統合レビューを終えて技術判定を記録する。
