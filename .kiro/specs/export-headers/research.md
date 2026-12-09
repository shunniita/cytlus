# export-headersの調査記録

## Summary

`main` の `6c216b7d92ca3bf05e3a20d0099a50bd8c847e95` を作業基点とした。既存の `#[export]` の型と固定名は、型検査と起動計画、C名の割り当ての段階で確定する。生成Cとヘッダーにその情報を使うため、公開型を再解析する処理や新しい依存は必要ない。

## Research Log

### 固定のC受入

- `tests/c_interop/run_acceptance.ps1` は既に `cytlusc <source> --emit-header <path>` を使い、生成ファイルの存在を検査する。`cia_export.c` を別にコンパイルし、受入が必須になった後は生成ヘッダーを外した対照も行う。[固定のC受入設計](../c-interop-acceptance/design.md)
- 基点からWindowsで実CLIをビルドした。暫定形は終了0で通常と同じCを出すが、出力ファイルは作らない。従来のfreestanding形式に同じ引数を足すと終了1だった。GCC C11はヘッダー欠落の対照を拒否し、手書きのヘッダーを使う固定のCライブラリと生成Cは別々にコンパイルでき、リンクしたプログラムは終了0だった。[コマンドと結果](../../../target/test-logs/export-headers/discovery/baseline-probes.json)

### 公開型と名前の出力

- 全モジュールの公開関数は到達性の起点に含まれる。生成Cのプロトタイプと定義は `format_signature` を使い、構造体の依存順は `ValidatedProgram::type_definitions` にある。固定幅整数・浮動小数点の別名は `creserved::TYPEDEFS` に対応する標準型がある。[到達性](../../../src/reachability.rs)、[既存のC描画](../../../src/codegen.rs)、[型の綴り](../../../src/creserved.rs)
- グラフの対象は同じHEADのroot `main`。対象pathのメタデータが索引と異なっていたため、確認した仕様とコードの契約は実ソースで照合した。ヘッダーを作る作業ツリーの索引はない。

### ファイル出力の境界

- Rust標準の `std::fs::rename` をWindowsとWSL Ubuntuで実測した。同一ディレクトリ内では、既存ファイルを完全な新しいファイルで置き換えられた。既存ディレクトリへの置き換えは失敗し、ディレクトリは維持された。[対照のコード](../../../target/test-logs/export-headers/discovery/replace-probe.rs)
- 標準出力とファイルは別の出力先。ヘッダーを完全に書き終えた後に既存のC出力を行う。入力の保護とファイルI/OはCLIに集め、仮想モジュールソースを扱うライブラリのコンパイルAPIから分ける。

## Design Decisions

- 暫定のCLI形を採用する。既存のC連携ランナーを流用でき、同じ起動で生成Cとヘッダーを受け取れる。
- 型の綴りを2種類にする。生成Cは現在の出力を保ち、ヘッダーは標準C側の綴りを使う。公開関数の選択、型定義の順序、固定名、メンバー名の情報を現行経路から取得するため、Cの完成テキストから宣言を抽出する処理は要らない。
- 出力先と同じディレクトリで完成させてから置き換える。CLIでのヘッダー選択にファイル入出力を閉じ、生成側には共通のC宣言と追加のヘッダー描画だけを置く。
