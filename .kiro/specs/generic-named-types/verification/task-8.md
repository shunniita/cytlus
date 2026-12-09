# Task 8 利用文書と実行可能な例

2026-11-19、`feat/generic-named-types`の開始版`032333af4d7597990b8745f762cba3ba45cb44d2`からTask 8だけを実装した。開始版は`target/generic-named-types/task-8/baseline.txt`に保存されている。コンパイラ、既存fixture、承認済みの要件・設計・tasks条項、spec.jsonとcheckboxは変更していない。文書と新規の文書検証入口は未commitで、独立レビューとtask完了判定は親controllerへ引き渡す。

## Task Brief

要件1.1、2.1、3.1、3.4、4.1、5.1、5.3、5.4、6.4、7.3、7.5、8.1、8.4に対し、Pair/Maybe/Outcome、明示型引数、module、有限の入れ子、copy/move、観察・deferと主要な拒否例を完全programで示す。文書そのものの全ブロックを実コンパイラへ渡し、受理は生成Cの固定値、拒否は正確なファイル・行・列と理由で検査する。標準Option/Resultと汎用関数の未提供を区別し、42基準の全行を実在する入口と確認状態へ対応付ける。

設計のValidation、Testing Strategyの文書例、Requirements Traceability、ConcreteTypeIntegrationのTyping and DiagnosticsとOwnership and Type Restrictionsを確認した。既存`tests/tagged_unions/docs.py`の本文抽出・command記録・固定oracle照合の方式を使い、診断位置の厳密化と全ブロックの一回被覆を新規入口に実装した。既存のtagged-unionsテストは変更していない。

## 成果物と固定oracle

- [利用ガイド](../../../../docs/GENERIC_TYPES.md)に19個のCytlusブロックと、record関数のCブロックを掲載した。[manifest](../../../../tests/generic_types/examples.json)には受理5例、拒否13例を記録した。各Cytlusブロックは一つの例だけへ割り当て、moduleの`support.cyt`も補助入力としてその対応を検査する。Cのrecordブロックも本文から抽出し、一つの受理例だけにlinkする。
- [文書runner](../../../../tests/generic_types/docs.py)は、重複・未注釈・改名・未実行のブロック、孤立marker、不正なoracle、欠落した42基準の入口を拒否する。処理開始失敗と60秒timeoutを非成功として保存し、成功時も入力とCツールチェーンのhashを再照合する。成功条件にPythonの`assert`を使わない。
- [検証器の負対照](../../../../tests/generic_types/test_docs.py)は7テスト。別fenceと字下げした未注釈ブロック、module補助ファイルの欠落/重複、空の診断oracle、誤った診断のファイル・行・列・理由・個数、Cの混入、終了値・stdout・stderrの不一致、42基準の欠落/重複・不存在path/symbol、開始失敗・timeoutを検出する。
- [受入基準表](../acceptance-tests.md)の42行すべてに実在するpathと関数、またはPowerShell全体の`::script`入口を記載した。Task 7.1/7.2の既存証拠を再利用し、Task 9の最終統合審査を未完了として残した。7.5は公開文書の7種類の未対応構文の拒否と、通常識別子`trait`の受理で継続検査できる。

受理例の期待値は実行前にソースの意味から固定した。

| 例 | 導出した期待値 |
|---|---|
| `values` | Pairのfirstから7、Outcome::Okから35、None/Err側は0。終了値42 |
| `modules` | 公開Pairのfirstが19、secondがtrue。終了値19 |
| `ownership` | copyしたBoxの5を2回加算して10。recordは通常実行の1、逆順deferの観察2、所有消費8 |
| `finite` | 入れ子Holderから6、phantomのcopyを含むmarkが4と4。終了値14 |
| `identifiers` | 通常関数`trait`が引数4を返す。終了値4 |

拒否例は型引数の省略、異種具体化、pattern型引数、move後の再使用、無限展開、generic repr(C)、汎用関数、`_`推論、既定引数、trait宣言、bounds、const generics、特殊化。既存の公開診断の文面と、該当tokenまたは使用式の位置を固定した。最初の文書草案でCキーワード`const`を通常変数名に使ったprobeは既存規則により拒否されたため、通常識別子の受理例を既存probeと同じ`trait`/`constant`へ直した。コンパイラの予約規則は変更していない。

## REDと実行結果

新規検証器には先に負対照テストを書いた。`python tests/generic_types/test_docs.py`はexit 1、`ModuleNotFoundError: No module named 'docs'`で失敗した。原本は`target/generic-named-types/task-8/red.stdout`と`red.exit`。公開言語の振る舞いと文書内容そのものは変更前REDの対象外で、実入力と差分を直接確認した。

初回の`python -B tests/generic_types/docs.py`はexit 0。`accepted=5 rejected=13 blocks=19 commands=41`で成功した。5受理例それぞれをgccとclangのC11/O2/hosted、`-Wall -Wextra -Werror -pedantic-errors`でコンパイル・実行した。13拒否例はexit 1、C出力なし、診断のファイル・行・列・理由が完全一致した。

初回実装の完全ログは`target/test-logs/generic-types/docs-20261119T134847473223Z-d2bbcc9ed76a48009937b3bc3fa3db94/`にある。`commands.json`、各commandのstdout/stderr、抽出した各入力、生成C、実行物、`input-hashes.json`、`toolchain-hashes.json`、`results.json`を保存した。revisionは開始版と一致し、コンパイラ実体のSHA-256は`e18b5b8a161a727720c19c63c114368a283d16f01423a182d7da366b60a0dc5f`でTask 7.2と同じだった。

Windowsでは親担当の既知の実行条件に従い、プロセスのPATH先頭に`C:/msys64/ucrt64/bin`を置いた。gcc 16.2.0とclang 23.1.3を使用した。最初に通常のPATHで実行した試行はgccがexit 1、stdout/stderr空で停止し、成功には含めていない。原本は`target/test-logs/generic-types/docs-20261119T134004587160Z-0817d31d70974710879b5006cc87fbe2/`。同じ生成CがPATH優先順の修正後にコンパイルできた。ユーザー共通設定は変更していない。

`python -B target/generic-named-types/task-8/run-direct-checks.py`はexit 0。各commandの完全ログとexitは同taskディレクトリの`direct-checks/commands.json`とstdout/stderrに保存した。

| command | 結果 |
|---|---|
| `python -B tests/generic_types/test_docs.py` | exit 0、7テスト成功 |
| `python -B -O tests/generic_types/test_docs.py` | exit 0、同じ7テスト成功 |
| `cccc --no-cache --table tests/generic_types/docs.py tests/generic_types/test_docs.py` | exit 0 |
| 同じ2ファイルのcccc JSON出力 | exit 0、2ファイル・15関数・parse error 0 |
| `git diff --check` | exit 0 |

cccc 1.8.0の最大値は`check_examples`の認知29・循環21、`check_inventory`は17・16、`check_coverage`は11・11。新規Pythonファイルなので変更前値はない。Rustは無変更で、Rustの前後比較は今回の対象外。複雑度にプロジェクト合意の上限は設定していない。

`python -B target/generic-named-types/task-8/audit.py`はexit 0。41組のcommand/streamとmanifestの固定oracle、抽出入力・生成C・実行物、保存入力hashとツールチェーンhashを再照合した。42基準の実在入口、そこに記載した33個のRust関数が実際の`#[test]`であること、247個のローカルリンク、過去の受入基準記録の不変も検査した。`audit-result.json`と`evidence-sha256.json`を同taskディレクトリに保存した。今回生成した`tests/generic_types/__pycache__/`は削除し、以後の検査は`-B`で実行した。

## 文書の食い違いと保留

README英日版、LANGUAGE_SPEC冒頭とPhase 6、TAGGED_UNIONSの制限一覧、steeringのtechにあった「generics未提供/計画済み」を型引数付きstruct/enumと汎用関数に分けた。productのPhase 6とroadmapのgeneric-named-types行も、実装済みの範囲、Task 7.2の832観測、Task 9の保留を反映した。過去のTask別結果や承認記録、roadmap内の初期semantic-analysisのスコープ記録は保持した。

今回実行したのは文書例とその検証器の検査で、標準compiler suite、既存matrix、非generic互換比較を再実行していない。標準suiteの実行担当は親controllerで、Task 9の判断と分ける。文書例のC実行はWindowsのhosted C11/O2に限り、全32構成の結果はTask 7.2の既存証拠である。正式human承認、FEATURE_GO、commit・push・merge・releaseは行っていない。

## 独立レビューの指摘と修復

初回の独立レビューはREJECTED。`check_inventory`のフェンス検出が行頭の空白しか許さず、Markdownのリストや引用に埋めた未注釈のCytlusブロックを数えなかった。実際のguideへ`- ```cytlus`または`> ```cytlus`で始まる壊れたprogramを追加しても、抽出済み19ブロックだけの検査が成功した。初回の成功ログはこの未検出範囲を含むため、その成功だけで検証器を承認できない。

修復は`tests/generic_types/docs.py`と`test_docs.py`、本記録だけに限定した。フェンス検出の共通箇所で、箇条書きの`-`/`+`/`*`、番号付きの`.`/`)`、引用の`>`とその組合せを認識して数える。本文の抽出規則に対応しないブロックは`unmarked Cytlus block`として拒否し、検査対象から黙って除外しない。Markdown全般のparserや依存ライブラリは追加していない。

`DocumentationContract.test_inventory_rejects_fences_inside_markdown_containers`を修正前に追加した。11種類のcontainerとbacktick/tildeの2種類のフェンス、計22ケースは通常実行と`-O`の両方でexit 1、`FAILED (failures=22)`となった。RED原本は`target/generic-named-types/task-8/container-fence-fix/red/`の`commands.json`と各stdout/stderrに保存した。元の2例を実guideへ追記する直接再現も、修正前ソースの保存コピーではexit 1となり、両方で`BYPASS`、inventory 19を記録した。同じ入力は修復後に両方拒否され、exit 0となった。原本は同ディレクトリの`original-reproductions/`、再現入口は`reproduce.py`である。

修復後の通常実行と`-O`は全8テスト成功、exit 0。完全ログは同ディレクトリの`green/`。cccc 1.8.0は前後とも2ファイル、parse error 0、最大認知29・循環21。関数数は15から16へ増え、追加した回帰テストは認知3・循環3、修正した`check_inventory`は17・16のままだった。変更前ソースとcccc原本は`before/`に保存し、ソースのhashが初回成功ログの入力hashと一致することを確認した。

実行枠を親担当と調整した後、修復版の`python -B tests/generic_types/docs.py`を実行し、exit 0、`accepted=5 rejected=13 blocks=19 commands=41`を確認した。最新の完全ログは`target/test-logs/generic-types/docs-20261119T135823411140Z-ba8a87c918a44d678dfbdca32aae009f/`。公開guide・manifestと既存の固定期待値は変更していない。5受理例の生成Cをgcc/clangのC11/O2/hostedで再実行し、13拒否例の正確なファイル・行・列・理由も再照合した。

修復版の証拠監査は`python -B target/generic-named-types/task-8/container-fence-fix/audit.py`でexit 0。41組のcommand/stream、全入力hash、42基準の実在入口とRustテスト33関数、247リンク、承認対象4ファイル・過去記録の不変を確認した。検証器とテスト以外の21入力は初回成功版とも一致した。RED・修復前ソース・直接再現・GREEN・最新suiteを含むhash一覧と`audit-result.json`を同ディレクトリに保存した。独立再レビューとtask完了判定は親controllerへ引き渡し、正式承認・FEATURE_GO・commit・公開操作は保留する。

## Review Verdict

- VERDICT: APPROVED
- 独立レビューで見つけたリスト・引用内の検証漏れを修復し、再レビューで元の2入力の拒否と既存21入力の一致を確認した。必須指摘なし。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 8 の利用文書、文書例の実行、42基準の検証入口。
- EVIDENCE: 最終入力で受理5例・拒否13例、41コマンドの結果を照合した。負対照は通常と最適化実行の各8テストで成功し、独立再レビューを通過した。
- GAPS: feature全体の統合とCIへの接続はTask 9で判定する。
