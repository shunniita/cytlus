# export-headersの検証記録

## タスク1 開始版と比較方法

比較するコンパイラは `main` の `6c216b7d92ca3bf05e3a20d0099a50bd8c847e95` をWindowsで `cargo build --locked --offline --bin cytlusc` でビルドしたもの。終了コードは0。実装計画の仮承認版 `37179ddf2bbbce5350891632c511536e90c35d8d` まで、コンパイラとテストに差分はない。[ビルド記録](../../../target/test-logs/export-headers/discovery/build.json)

開始版に固定入力を渡した。hostedの `--emit-header` 指定は終了0で通常の生成Cを出力し、ヘッダーは作成されなかった。freestandingの通常変換は終了0、ヘッダー指定では終了1だった。WindowsのGCC C11で、手書きヘッダーを使った `cia_export.c` と生成Cを別々にコンパイルした実行ファイルは終了0で、標準出力と標準エラーは空だった。ヘッダーを含まない探索先に替えると、同じ `cia_export.c` が `cytlus_exports.h` の欠如を診断して終了1になった。[引数・終了コード・出力](../../../target/test-logs/export-headers/discovery/baseline-probes.json)

スナップショット130件、既存E2E入力130件の両プロファイル260観測の生成Cと診断、固定C連携の16ファイルをSHA-256とともに保存した。同じ開始版との比較は変更0件で終了0。コピーしたスナップショット、hostedの標準出力、freestandingの標準エラーを改変した対照では、スナップショット1件と観測2件の差を検出して終了1になった。コピーを復元すると両方の差が0件に戻り、終了0だった。[入出力の一覧](../../../target/test-logs/export-headers/task-1/manifest.json)・[固定入力](../../../target/test-logs/export-headers/task-1/fixed-inputs.json)・[比較コマンドと終了コード](../../../target/test-logs/export-headers/task-1/command-proof/commands.json)

`cccc` 1.8.0をリポジトリの追加設定なしで実行した。対象は `src/lib.rs`、`src/main.rs`、`src/codegen.rs`、`tests/cli.rs` の4ファイルと301関数。認知的複雑度の合計は413、循環的複雑度は706、解析エラーは0件だった。表とJSONの取得はいずれも終了0。独立レビューは `APPROVED`。[複雑度の測定](../../../target/test-logs/export-headers/task-1/command-proof/cccc-json.stdout)

## タスク2 公開ヘッダーの描画

`compile_program_with_header` は、通常の変換と同じモジュール読込、意味解析、到達性、起動計画、C名から生成Cとヘッダーを返す。型、引数の順序、識別子は検証済みの定義を使う。固定幅整数と浮動小数点の綴りは標準Cの型に置き換え、必要な標準ヘッダーと依存構造体を含める。

実装前のテストはAPIの不在を報告して終了101。変更後は、両プロファイルで型ごとのC宣言、別モジュールの公開関数、入れ子の構造体、空のヘッダー、決定的なガード、既存診断を検査する新規6件が成功した。構造体の例で使う `size_t` は、既存の型検査に従って公開関数の引数で検証した。関連する `codegen::` 全218件、CLIのビルド、整形チェックが終了0。開始版との差はスナップショット130件と生成C・診断・終了値の260観測で0件だった。独立レビューは `APPROVED`。[検証と終了コード](../../../target/test-logs/export-headers/task-2/summary.json)・[互換性比較](../../../target/test-logs/export-headers/task-2/legacy-output/comparison.json)

初回の関連テストではGCCを起動する13件が失敗した。最小のCプログラムによる対照で、既定の探索順と一時先だけを変更する構成は終了1、使用するGCC・ClangをPATHの先頭に置いた構成は終了0だった。テストの実行プロセスにこの設定を適用して218件の成功を確認した。[環境の対照](../../../target/test-logs/export-headers/task-2/environment-control/commands.json)

既存4ファイルを `cccc` 1.8.0の同じ設定で計測した。認知的複雑度の合計は413から414、循環的複雑度は706から719、新規の描画モジュールは認知35・循環46。解析エラーは0件だった。[既存ファイル](../../../target/test-logs/export-headers/task-2/cccc-json.stdout)・[追加ファイル](../../../target/test-logs/export-headers/task-2/cccc-new-json.stdout)

## タスク3 CLIからのヘッダー出力

hostedとfreestandingの `--emit-header <path>` を実CLIにつないだ。検査に成功したプログラムから、指定先と同じディレクトリでヘッダーを最後まで書き、ファイルを置き換えてからCを標準出力へ書く。指定先を解決して今回の根・モジュールと照合する。

実装前はヘッダー関連CLIテスト7件が失敗して終了101。最終候補はWindowsでCLI 40件とbin 2件、WSLでCLI 42件が通った。通常引数の9ケース、スナップショット130件、生成C・診断・終了値の260観測は開始版から変更0件。固定入力 `export_generated.cyt` は両プロファイルでヘッダーの有無によらず同じCを出力し、両プロファイルのヘッダーも一致した。整形と警告をエラーにするClippyは終了0。独立レビューは `APPROVED`。[WindowsのCLIテスト](../../../target/test-logs/export-headers/task-3/windows-final-cli.stdout)・[WSLのCLIテスト](../../../target/test-logs/export-headers/task-3/wsl-verified/wsl-wgomX9/verification.stdout)・[固定入力の出力](../../../target/test-logs/export-headers/task-3/fixed-cli-final.stdout)

継承する標準出力を閉じるだけの対照では、Rustの起動時に記述子が `/dev/null` に補われた。失敗を観測するテストでは、読み取り専用ファイルの記述子を標準出力として渡し、終了1と有効なヘッダーの残存を両環境で確認した。[WSLの独立対照](../../../target/test-logs/export-headers/task-3/wsl-package/wsl-990mqv/closed-stdout-control.json)

`cccc` 1.8.0で、既存4ファイルの認知的複雑度の合計はタスク2後の414から451、循環的複雑度は719から764。新規出力モジュールは認知13・循環18。解析エラーは0件だった。[既存ファイル](../../../target/test-logs/export-headers/task-3/cccc-final-json.stdout)・[追加ファイル](../../../target/test-logs/export-headers/task-3/cccc-new-json.stdout)

## タスク4 Cからの型付き呼び出し

専用のC呼び出し元は同じ生成ヘッダーを2回取り込み、Cの型を指定した関数ポインターで全23スカラ型の引数と戻り値を確認する。ゼロ引数、`Unit` の呼び出し、別モジュールの公開関数、引数の順序、入れ子の `repr(C)` 構造体の値渡しと戻り値も、C側で決めた期待値と比較した。

C11のhostedとfreestandingで、生成Cと呼び出し元を別々のオブジェクトにしてリンクした。WindowsのGCC 16.2.0、Clang 23.1.6、MSVC 19.44.35230で6構成、WSLのGCC 14.3.0、Clang 18.1.8で4構成が通った。全実行が終了0、標準出力は `export header ABI: PASS` の1行、標準エラーは空だった。同じ引数でヘッダーを外した対照は、GCC・Clangで終了1、MSVCで終了2となり、すべて `cytlus_exports.h` の欠如を報告した。独立レビューは `APPROVED`。[全10構成の照合](../../../target/test-logs/export-headers/task-4/matrix-audit.json)・[Windowsの全コマンド](../../../target/test-logs/export-headers/task-4/runtime-20261209-131945-986/manifest.json)・[WSLの全コマンド](../../../target/test-logs/export-headers/task-4/wsl-package/wsl-2w7sBY/runtime-manifest.json)

Cの呼び出し元を `cccc` 1.8.0で検査した。1ファイルと3関数を認識し、複数語のC型を渡すマクロ呼び出しで解析エラー7件が出たため、このファイルの複雑度は部分計測だった。PowerShellの構文解析はエラー0件。[複雑度のコマンドと終了値](../../../target/test-logs/export-headers/task-4/cccc-review-commands.json)・[PowerShellと入力ハッシュの記録](../../../target/test-logs/export-headers/task-4/runtime-20261209-131945-986/candidate-evidence.json)

## タスク5 固定C連携の受入

`export-headers` を完了一覧に加え、`export_generated` を必須、`export_handwritten` を退役にした。固定のCソース、ヘッダー、シナリオの16ファイルは開始版のSHA-256と一致した。

WindowsとWSLでGCC・ClangのC99、C11、C17、C23とO0・O2の組み合わせを各16構成、WindowsでMSVC C11 O0を1構成実行した。全33構成で必須10件ずつの計330件が成功し、手書きヘッダーのシナリオは33構成で退役と記録された。Windowsのランナーの契約試験も終了0だった。[Windowsのコマンドと結果](../../../target/test-logs/export-headers/task-5/evidence.md)・[WSLの実行出力](../../../target/test-logs/export-headers/task-5/wsl-package/wsl-c7j5Q0/verification.stdout)

全構成で生成した `cytlus_exports.h` を固定の `cia_export.c` に取り込ませ、別々のオブジェクトをリンクした実行ファイルが終了0を返した。ヘッダーを探索先から除いた対照は、同じCソースがGCC・Clangでは終了1、MSVCでは終了2で、いずれも対象ヘッダーの欠如を報告した。独立レビューは `APPROVED`。[Windows GCC・Clangの照合](../../../target/test-logs/export-headers/task-5/windows-gnu-clang-audit.json)・[Windows MSVCの照合](../../../target/test-logs/export-headers/task-5/windows-msvc-audit.json)・[WSLの照合](../../../target/test-logs/export-headers/task-5/wsl-package/wsl-c7j5Q0/wsl-audit.json)

## タスク6 生成ヘッダーの利用手順

言語仕様と技術文書に、hosted・freestandingのCLI形式、標準出力の生成C、ヘッダーのC型と依存順を記載した。`#[export]` と `#[repr(C)]` の説明からヘッダー未対応としていた記述を更新し、コールバックの入口とfreestandingの停止ハンドラーの扱いを明確にした。

言語仕様に掲載したPowerShell 7のコマンドを実行した。生成した `cytlus_exports.h` を使い、固定の `cia_export.c` と生成CをそれぞれGCC C11でコンパイルしてリンクした。実行ファイルは終了0で、標準出力と標準エラーは空だった。`python -B tests/run_docs.py` は19件すべて成功し、終了0だった。Cargoは利用者ディレクトリのパスを解決できない旨を警告したが、例の生成と文書チェッカーは成功した。独立レビューは `APPROVED`。[記載手順の実行記録](../../../target/test-logs/export-headers/task-6/documentation-verification.md)・[実行ファイルの再確認](../../../target/test-logs/export-headers/task-6/verified-program.json)・[文書チェッカーの出力](../../../target/test-logs/export-headers/task-6/run_docs-final2.stdout)

## タスク7 WindowsとWSLの統合検証

対象コミットは `c9cbe04a976bdb22eed17e3f8c6f625fdb6f23c9`。`pwsh -NoProfile -File tests/run_compact.ps1` はWindows x64で29段すべて、WSL Ubuntu 26.04.1 x86_64で対象21段すべて成功し、両方とも終了0だった。WSLのMSVC 8段は環境の対象外として記録した。RustテストはWindows 3,158件、WSL 3,159件が成功した。標準検証内の固定C連携では、生成ヘッダーのシナリオが必須として成功し、手書きヘッダーのシナリオが退役として処理された。[Windowsの段別結果](../../../target/test-logs/export-headers/task-7/windows/stage-audit.json)・[WSLの段別結果](../../../target/test-logs/export-headers/task-7/wsl-bundle/wsl-K50Q9l/stage-audit.json)

WindowsではMSVCの出力パス長を抑えるため、検証中だけ同じ作業ツリーへの短いジャンクションを使った。WSLでは同じGitコミットをext4上の別の作業ツリーに展開した。両環境で `cargo fmt --check` と `cargo clippy --locked --offline --all-targets -- -D warnings` は終了0だった。[Windowsのコマンドと終了値](../../../target/test-logs/export-headers/task-7/windows-post/commands.json)・[WSLの整形](../../../target/test-logs/export-headers/task-7/wsl-bundle/wsl-K50Q9l/fmt.exit)・[WSLのClippy](../../../target/test-logs/export-headers/task-7/wsl-bundle/wsl-K50Q9l/clippy.exit)

開始版に対し、スナップショット130件と、hosted・freestandingの生成C・診断・終了値260観測の差分は0件だった。固定Cとシナリオの16入力も同じSHA-256だった。`cccc` 1.8.0の同じ設定で、既存Rust 4ファイルの認知的複雑度の合計は413から451、循環的複雑度は706から764。新規Rust 2ファイルは認知48・循環64で、Rustの解析エラーは0件だった。[互換性比較](../../../target/test-logs/export-headers/task-7/legacy-output/comparison.json)・[複雑度の比較](../../../target/test-logs/export-headers/task-7/windows-post/complexity-comparison.json)・[基準版と対象版の照合](../../../target/test-logs/export-headers/task-7/feature-static.json)

### 要件と実行証拠

| 基準 | 実装と確認方法 |
|---|---|
| 1.1、1.2、1.3 | CLIの2形式でファイルを出力し、固定入力と追加ABI例を両プロファイルで実行した。ヘッダー指定の有無で生成Cをバイト比較した。[CLI](../../../src/main.rs) |
| 1.4、1.5 | 旧引数の9ケースと開始版の260観測を比較した。公開関数のないプログラムはガード付きの空のヘッダーになることを実CLIで確認した。[CLI試験](../../../tests/cli.rs) |
| 2.1、2.2、2.3 | 型検査済みの公開関数と同じC名を使う。Cの固定幅整数、C整数、浮動小数点、真偽値、構造体、引数なし、`Unit` の宣言と実行を検査した。別モジュールの非 `pub` の公開関数も呼び出した。[公開宣言の描画](../../../src/codegen/export_header.rs)・[Cの呼び出し元](../../../tests/export_headers/caller.c) |
| 2.4、2.5、2.6、2.7 | 同じ構造体の依存順と識別子を使い、公開宣言だけを描画する。入れ子の構造体をCで受け渡し、2回のinclude、複数の出力先、不要な型と関数の除外を検査した。[ABI実行ランナー](../../../tests/export_headers/run_runtime.ps1) |
| 3.1、3.2、3.3 | 不正な引数をusageで拒否し、無効な入力の既存診断を維持する。根・実際に読み込んだモジュール・シンボリックリンクを出力先と照合した。[CLI試験](../../../tests/cli.rs) |
| 3.4、3.5 | 同じディレクトリの一時ファイルに書き終えてから置き換える。既存先の保全と完全な更新、失敗時の空stdout、標準出力エラー時の有効なヘッダーの残存を確認した。[ファイル出力](../../../src/header_output.rs) |
| 4.1、4.2、4.3 | 固定のCソースを生成ヘッダーで別コンパイルし、リンク後の実行とヘッダー欠落診断を全33構成で確認した。新旧シナリオの状態と、固定16入力のSHA-256を照合した。[固定C連携の受入](../../../docs/C_INTEROP_ACCEPTANCE.md) |
| 4.4、4.5 | Cの型付き呼び出し10構成、固定受入33構成、両OSの標準検証を実行した。文書のコマンドで生成と別コンパイル・リンク・実行を再現した。[利用例](../../../docs/LANGUAGE_SPEC.md#cヘッダーを生成して別翻訳単位から呼ぶ) |

独立レビューは `APPROVED`。ヘッダーを作るライブラリの境界、CLIの出力順、固定のC呼び出し元までの接続と、使用した版と承認記録の対応を確認した。[実行証拠の照合](../../../target/test-logs/export-headers/task-7/mechanical-evidence.json)

## 機能全体の判定

技術判定は `FEATURE_GO`。全7タスクを完了し、要件22基準の実装と検証証拠を照合した。公開宣言の描画は検証済みの型とC名を使い、入力との衝突検査とファイルの置き換えはCLIで行う。固定のC呼び出し元まで、実際の生成ヘッダーでコンパイル・リンク・実行する経路を確認した。全標準検証、追加のC実行、互換性比較、文書の確認は対象コミットと同じ実装に対する結果である。

要件・設計・タスク計画の承認は仮承認として記録した。利用者の正式承認は保留。
