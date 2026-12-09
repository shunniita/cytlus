# 標準バイト検索ライブラリ

## 目的

受信データやファイル形式を扱う利用者が、標準のWindows版CLIだけでバイト列から区切りを探せるようにする。2026-11-29に、標準ライブラリをCLIに同梱する方針を確認した。

### 1. モジュールの読み込み

1. When ソースに `import bytes;` があり、rootと同じディレクトリに完全一致する `bytes.cyt` がないとき、the compiler shall ネットワーク接続や追加ファイルの配置を要求せず同梱版を読み込む。rootから読み込まれた別モジュールでも同じ規則を適用する。
2. If 完全一致するローカルの `bytes.cyt` があるとき、the compiler shall 従来どおりそのファイルを選ぶ。ローカル版に目的の関数がない場合も同梱版で補わない。
3. When 同梱版が標準型を参照するとき、the compiler shall 通常の `import std;` と同じ解決規則を適用する。選択されたローカルの `std.cyt` に必要な型やvariantがない場合は該当箇所を診断する。

### 2. 検索結果

1. When `bytes.find(data, needle)` に読み取り専用バイトスライスと `u8` を渡し、一致する要素があるとき、the library shall 最初の位置を0始まりの `std.Option<i64>` の `Some` として返す。対象は0から255までの全バイト値とする。
2. If 渡された範囲に一致する要素がないとき、the library shall 同じ型の `None` を返す。
3. When 呼び出しが終了したとき、the library shall 入力配列の内容を保持する。検索対象は渡されたスライス全体とする。

### 3. 出力と利用環境

1. When hostedまたはfreestandingで検索を使うとき、the library shall 上記と同じ結果を返し、追加の外部ライブラリやヒープ確保を要求しない。
2. When `bytes` を読み込んでも検索関数に到達しないとき、the compiler shall 既存のモジュール到達可能性規則に従い、検索関数を生成Cから除く。

外部パッケージの取得と版管理は別途ロードマップで扱う。[利用例と現行版での検証](brief.md)