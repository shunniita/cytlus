# export-headersの要件

## 概要

CからCytlusの公開関数を使う開発者は、`#[export]` の定義とCの宣言を手で一致させている。`cytlusc` で同じプログラムからCとヘッダーを生成し、Cの呼び出し元を別の翻訳単位としてビルドできるようにする。v0.1.0の[C連携の合格条件](../../../docs/C_INTEROP_ACCEPTANCE.md)では、固定ライブラリを生成ヘッダーでビルドする `export_generated` が残っている。

### 対象範囲

既存の `#[export]` で公開できる関数と、そのC宣言に必要な型を扱う。対象処理系はWindows x64のGCC・Clang・MSVCとLinux x64のGCC・Clang。Cの呼び出し元は生成Cと同じABIでビルドし、Cの未定義動作を避け、既存の実行前提を守る。

## 要件

### 要件1 変換するときにヘッダーを指定する

1. When 利用者が入力ファイルとヘッダーの出力先を指定し、変換に成功する, the Cytlus compiler shall 指定先にCヘッダーを作成し、終了コード0を返す
2. When 利用者がhostedまたはfreestandingでヘッダーの出力先を指定する, the Cytlus compiler shall 選択したプロファイルで変換し、そのプログラムの公開宣言をヘッダーに出力する
3. When ヘッダーの出力先を指定した変換に成功する, the Cytlus compiler shall 同じ入力とプロファイルでヘッダーを指定しない場合と同じ生成Cを標準出力に出す
4. When 従来どおりヘッダーを指定せずに起動する, the Cytlus compiler shall ヘッダーを作らず、既存の終了値・標準出力・標準エラーを維持する
5. When 有効なプログラムに `#[export]` 関数がない, the Cytlus compiler shall ヘッダーの指定に対してCからincludeできる空の公開インターフェースを出力する

### 要件2 Cの呼び出し元が生成ヘッダーを使う

1. The Cytlus compiler shall 入力から読み込まれたモジュールの `#[export]` 関数を含め、生成Cで公開する各関数を同じシンボル名で1回ずつ宣言する
2. The Cytlus compiler shall 固定幅整数、Cの整数型、`bool`、`f32`、`f64`、`#[repr(C)]` 構造体を、対応するCの標準型または構造体名で宣言し、既存の公開ABIと引数順に合わせる
3. When 公開関数に引数がない、または戻り値が `Unit` である, the Cytlus compiler shall それぞれCの `(void)` または `void` 戻り値を使う
4. When 公開関数が `#[repr(C)]` 構造体を値で受け取るか返す, the Cytlus compiler shall 入れ子の依存先を含む必要な完全型定義を、元のタグ・メンバー名、型、順序を保ち、使う前に一度ずつ出力する
5. The Cytlus compiler shall Cの呼び出し元が必要な標準型を手で宣言せずにヘッダーを取り込め、同じ翻訳単位で繰り返し取り込めるヘッダーを生成する
6. The Cytlus compiler shall ヘッダーを `#[export]` 関数の宣言とその公開型に限り、普通の関数・外部関数・コールバックの入口・非公開の補助型を公開宣言に含めない
7. When 利用者が同じプログラムとプロファイルから再生成する, the Cytlus compiler shall ヘッダーの出力先や実行時刻に依存しない同じヘッダー内容を生成する

### 要件3 変換や書き込みの失敗を報告する

1. If ヘッダーの出力先が欠けている、またはヘッダー指定が複数ある, then the Cytlus compiler shall 使い方を標準エラーに表示し、生成Cやヘッダーを出力せずに終了コード1を返す
2. If 入力プログラムが無効である, then the Cytlus compiler shall 従来の変換と同じ診断・終了値を返し、生成Cを出力せず、ヘッダーの出力先を作成・変更しない
3. If ヘッダーの出力先が今回読み込む入力ファイルを指す, then the Cytlus compiler shall 衝突を診断し、入力ファイルを変更せずに終了コード1を返す
4. If 指定先にヘッダーを書き終えられない, then the Cytlus compiler shall 出力先を含む診断を標準エラーに出し、指定先に書きかけのヘッダーを残さず、既存ファイルの内容を保ち、標準出力を空にして終了コード1を返す
5. When 生成に成功し、指定先に既存の出力ファイルがある, the Cytlus compiler shall そのファイルを今回の完全なヘッダーに置き換える

### 要件4 固定のCライブラリと対応処理系で確認する

1. When `export_generated` を検証する, the Cytlus project shall 固定の `cia_export.c` に生成した `cytlus_exports.h` を取り込ませ、手書きヘッダーを探索先に加えずに `cia_export.c` と生成Cを別々にコンパイルし、リンクした実行ファイルで既存の結果を確認する
2. When `export_generated` の生成ヘッダーを外して対照を実行する, the Cytlus project shall 手書きヘッダーを探索先に置かず、`cytlus_exports.h` の欠如を理由にCコンパイルが失敗することを確認する
3. When 本仕様を完了する, the Cytlus project shall `export_generated` を必須にし、`export_handwritten` を退役にし、固定ライブラリのソース・ヘッダーとシナリオの入力・期待値を維持する
4. The Cytlus project shall 対応処理系のC99以降の既存検証構成でCの受入を通し、追加の型と入れ子の構造体を使うCの呼び出し元をhostedとfreestandingでビルド・実行して結果を比較する
5. The Cytlus documentation shall ヘッダーの出力と別翻訳単位からのビルドの例、および既存のABIとプロファイルの関係を記載する
