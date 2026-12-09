# generic-named-types の引き継ぎ

2026-11-19 更新。型引数付きstruct/enumの全16実行単位が完了し、独立審査で42基準を確認して技術的GOとした。専用32構成の832観測、非genericの636観測、利用文書の受理5例・拒否13例が通過した。標準検証は初回成功の12段と再実行した浮動小数点関連2段のログを合わせて確認した。[ランナー](verification/task-7.1.md)・[32構成](verification/task-7.2.md)・[文書例](verification/task-8.md)・[最終審査とCIの状態](verification/task-9.md)

正式承認と公開は保留。新しいCI設定の実行結果は、変更をGitHubへ送信してから確認できる。汎用関数と標準Option/Resultは後続の別仕様で扱う。

## 2026-11-17 の引き継ぎ

2026-11-17 JST。依頼は「完成に向けて朝まで作業」。午前6時を目安に、検証済みのローカルcheckpointを残して区切る。言語1.0、generic feature全体のGO、正式承認・公開の完了とは区別する。

## 現在の状態

- branchは`feat/generic-named-types`。Task 6.1のC名・型保持は`f21a09247e9b154fb868e7a7b3cabd273c2784c3`へ保存済み。このhandoffとTask 6.2の公開接続を含む最終commitは、このbranchのHEADで確認する。
- 名前付きstruct/enumのgenericsは公開compileからC生成へ接続済み。Pair/Maybe/Outcome、copy/move、module、配列、参照/観察、defer、再帰の一構成smokeが実Cで成功した。
- 16実行単位のうちTask 1、2.1、2.2、3.1、3.2、4.1、4.2、4.3、5.1、5.2、6.1、6.2の12単位を完了。task数は工数や言語全体の完成率を表さない。
- 要件8群42基準、設計、checkboxを正規化したtasksのhashはspec.jsonと一致する。進行許可は[委任](workflow-delegation.md)に基づく仮決定で、human_reviewed=false、feature_go=falseを維持した。
- 汎用関数、型推論、trait、標準Option/Result、genericのC ABI公開は提供範囲に含めない。

## 最終の検証証拠

[Task 6.2の対象版・原ログ・レビュー](verification/task-6.2.md)が最新。全Rustは31群1,534成功/0 ignored、公開契約32成功、clippy/build/fmt成功。ccccは11ファイル/1,246関数/parse error 0。既存636観測は生成C・診断・実行exit/出力が開始版と一致した。

公開CLI→gcc C11/O0/hosted→実行はexit 0で、固定traceは8/2/20/10。配列コピーの独立性と再帰から戻った後のlocalを検査する。拒否CLI 3件はexit 1・空C・期待診断で、未知patternもpanicしない。最終532入力のraw archive、2,324 commandの完全stream、compiler・実行物・oracleのhashを照合した。別担当の保持contextでAPPROVED/VERIFIEDを得た。fresh reviewとはしない。

過去の各単位の詳細はverification/task-1.mdからtask-6.1.mdに保存した。標準14段の過去成功はTask 2.1の版であり、現在のfeature最終検証として流用しない。

## 次はTask 7.1

1. [tasks.md](tasks.md)の7.1で固定CSV oracleと専用runnerを用意する。正常fixtureと、開始失敗・timeout・欠落/重複case/lane・不一致・入力変更の負対照を固定する。既存のcommand捕捉・record・停止handlerを再利用する。
2. 7.2でgcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestandingの32構成を直列実行する。smoke一構成をmatrix完了へ数えない。
3. 8でREADME・言語仕様と実行できる文書例/拒否例を同期し、42基準の対応を仕上げる。
4. 9で標準14段と影響範囲の統合回帰・独立レビュー・最終検証を行う。human承認やmerge/releaseは別途保留する。

再開時はHEAD・dirty状態・spec.jsonを確認し、新しいtask固有の原本を保存してから進む。現在の検証対象532入力に変更がなければ同じ完全ログを再利用し、必要な範囲だけ再実行する。

## 維持する設計と修復記録

- source宣言IDと具体schema IDを分け、originと順序付き引数を保持する。非generic singletonとC名割当て順を保つ。phantomは同一性/公開型には含め、storage保持には含めない。
- 全静的使用を先に収集し、move分類・配列制約・実値包含循環を検査して凍結する。収集後の使用漏れはchecked境界で止める。patternはseedにせず、宣言/対象originで解決する。
- growth/SCCと具体key再訪、実値包含循環を区別する。任意の深さ上限やactive-template一律拒否へ置き換えない。
- source位置は既存Lexer::with_baseの絶対位置を使う。[位置保持の設計修正](verification/source-position-clarification.md)と[cast文法維持](verification/cast-grammar-clarification.md)を参照。ASTのcast/struct literalの不正確な説明も修復済み。
- Task 6.1ではtype_definitionsの説明が移動先queryへ付着していた点を修復。Task 6.2では設計が求める収集漏れ検出を追加し、それによる未知patternの自然入力panicも実REDから修復した。

## 実行環境と制約

- shellはPowerShell。Pythonは`C:/msys64/ucrt64/bin/python.exe`。gcc/clang実行時だけ同じbinをプロセスPATH先頭へ置き、共有環境を変えない。
- 新規native threadは上限で失敗したため、hostが編集し、`/root/generic_design_integration`が保持contextで読み取り確認した。別担当は編集・重い再実行をしていない。
- Gemini追加レビュー`review-mwjfgfbj-8fd8a2c8`は残高不足で失敗し、再試行/置換していない。日本語lintもsudachipy不在で未実施。得ていない検証を成功扱いしない。
- MCP toolはTransport closed。登録済みCLIの読み取り問い合わせは動く。最終16pathはmetadata_changedなので実sourceを優先した。新taskではcheckout/generation/coverageを確認する。
- 正式human承認・push・merge・releaseは実施していない。
