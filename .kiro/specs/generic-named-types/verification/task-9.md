# Task 9 統合回帰とCI接続

2026-11-19、`feat/generic-named-types`の開始版`c7ebccbc9ef71c2f8a6c0ffdd1e6fbe624ebb656`からTask 9のCI接続と検証記録を作成した。開始版は`target/generic-named-types/task-9/baseline.txt`に保存した。コンパイラ、固定oracle、要件・設計・tasksの条項とcheckbox、spec.jsonは変更していない。独立した契約・データ構造レビューと完了判定は親controllerへ引き渡す。本記録はレビューの承認やFEATURE_GOを先に与えない。

## Task Briefと範囲

要件6.3〜6.5、7.4、8.2〜8.4に対し、包含循環と型展開停止、診断位置と独立した後続検査、非generic互換、標準・関連回帰、32構成の固定oracle、CIの実行と証拠保存を対象入力へ結び付ける。設計のValidation、Requirements Traceability、Testing Strategy、Error Handling and Verification Gatesに従う。42基準の全入口は[受入表](../acceptance-tests.md)へ対応付ける。

変更の接続先は`.github/workflows/ci.yml`、文書runnerと負対照、利用ガイド・英日README・言語仕様・product/techの状態参照、受入表、本記録だけである。新規依存やコンパイラの仕様変更はない。

## CIと文書hashの修復

CIのBuild・fmt・clippy・Rust testsの後に、genericのrunner契約、全matrix、文書検証器の通常/最適化負対照、実文書検証を直列追加した。`-Probe`や部分laneは指定しない。既存の証拠pack・upload・pack失敗時の生ログ保存・ジョブ失敗処理は変更していない。専用matrixと文書runnerが保存する`target/test-logs/generic-types/`も既存packの対象になる。

Windowsの`core.autocrlf=true`では、承認済み要件本文がCRLFでcheckoutされる。承認記録はUTF-8 LFのSHA-256だが、文書runnerは実ファイルのバイト列を直接比較していたため、本文が同じでも拒否した。修復では承認済み要件の比較だけをCRLFからLFへ正規化した。`input-hashes.json`へ保存する各入力のhashは引き続き実ファイルのバイト列から計算する。

`DocumentationContract.test_requirements_accept_lf_and_crlf_but_reject_content_changes`は、承認済み本文のLF/CRLFを受理し、両方の本文変更を拒否する。修復前に実行した`python -B tests/generic_types/test_docs.py`はexit 1、CRLFの場合だけ`requirements revision changed`となった。RED原本は`target/generic-named-types/task-9/red/test_docs.log`と`test_docs.exit`。CIと状態参照の変更は振る舞いの追加ではなく、差分と設定を直接検査した。

READMEなどに固定されていた「最終統合審査は保留」は、本記録への参照へ置き換えた。検証器がhashを保存する利用文書を、後続のレビュー結果だけで再変更する必要を減らす。過去のTask別結果は保持した。

## 再利用した標準検証と関連回帰

原本とcommand・exit・hashは`target/generic-named-types/ci-43971759680/validation-receipts.json`と`local-regression-paths.json`にある。これらは親controllerが今回収集した証拠であり、Task 9実装担当が重いテストを再実行した結果ではない。Task 7.1/7.2のgeneric契約25件と全32構成832観測、Task 8の実文書検証・負対照は、それぞれの対象版の記録へ結び付ける。

| 検証 | 実測結果と保存先 |
|---|---|
| 標準セット | `pwsh -NoProfile -File tests/run_compact.ps1`はexit 1。`target/test-logs/20261119T132301076Z-e71fe2a726374ff8a91a4eae6d1d2fa7/`の14段階中12段階が成功。Rust、snapshot、arith、gcc/clangのE2E各profile、output契約、評価順契約とC11の4構成を含む |
| floatの不足分 | 初回はcold release-buildの10秒timeoutでfloatが17/18となり、そのcandidateを使ったreleaseも失敗。releaseをprebuildして18/18となった再試行は、repo内portable pwshがrecord-artifactと判定されreleaseで拒否された。最終的にrepo外のsystem PowerShell 7.7で`tests/float/run_float.ps1`が18/18、`tests/float/test_release.ps1`が47/47、各exit 0。最終原本は`target/test-logs/float/candidate-20261119T134926665Z-63752/`と`release-tests-20261119T135525440Z-13260/`。単一の全成功実行とは扱わない |
| module | 198観測、exit 0。`target/test-logs/modules/20261119T125952024Z-46272/` |
| reachability | 32観測、exit 0。`target/test-logs/reach-freestanding/20261119T131006348Z-57116/` |
| references | hosted 1056 + freestanding 1056、exit 0。`target/test-logs/references/20261119T131040394Z-14596/` |
| moves | hosted 448 + freestanding 448、exit 0。`target/test-logs/moves/20261119T131219052Z-16372/` |
| defer | hosted 704 + freestanding 704、exit 0。`target/test-logs/defer/20261119T131339748Z-48464/` |
| array bounds | hosted 2144 + freestanding 2144 + returning 48、exit 0。`target/test-logs/array-bounds/20261119T131737170Z-16012/` |
| tagged-unions | 32構成1408観測、exit 0。`target/test-logs/tagged-unions/matrix-20261119T132153998Z-37a17d5c3b434f348f10c831acc0457d/` |
| 関連文書 | tagged-unions、references、movesの文書入口もexit 0。各原本はvalidation-receiptsの対応entry |
| 評価順序の追加範囲 | `tests/evaluation_order/run_matrix.ps1 -Standards c99,c17,c23`の12構成がexit 0、skip 0。`target/test-logs/evaluation-order/matrix-20261119T135939586Z-11592/`。標準セットのC11の4構成と合わせ16構成 |
| fmt / clippy | `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`ともexit 0。`fmt-local.log`と`clippy-local.log` |
| 非generic互換 | 同一絶対source pathで旧636観測が一致、exit 0。`target/generic-named-types/task-1/compare-20261119T130715772496Z/`。比較対象の保存compilerは`ci-43971759680/cytlusc-tested.exe`、SHA-256 `e18b5b8a161a727720c19c63c114368a283d16f01423a182d7da366b60a0dc5f`で現在のdebug compilerと一致 |
| Rust複雑度 | cccc 1.8.0、`--no-cache`、同じ設定。開始版`88940496ed2ef802afc2fdd98e685ea425569489`の既存13ファイル1871関数から、変更後22ファイル2145関数、両方parse error 0。追加9ファイルは開始版に存在しない。全関数の前後table、JSON、入力hashとcommand/exitは`ci-43971759680/complexity/manifest.json`と`before.*`/`after.*`に保存 |

Task 9の追加変更にRustは含まれない。複雑度の数値を下げるための分割は行っていない。元の失敗ログ・中間candidateは成功した再実行で置き換えていない。

## 追加の直接検証と証拠監査

入口は`python -B target/generic-named-types/task-9/check.py`。PyYAMLは既存の`target/pstack-pyyaml/lib`を利用する。YAMLを読んで追加4stepの実commandと順序を検査し、追加部分を取り除くと元のworkflow全体と一致することを確認する。matrix削除、probe化、証拠pack条件の変更、契約/matrix順の入替えを負対照として拒否する。

同じ入口が通常と`-O`の文書契約各9テスト、最終文書入力の5受理・13拒否・19ブロック・41command、変更Pythonのcccc前後比較と`git diff --check`を実行する。commandの引数・cwd・exitと完全stdout/stderrは同taskディレクトリの`*.command.json`、`*.stdout`、`*.stderr`に保存する。実文書の保存先は`docs-path.txt`で特定できる。入力・受入42入口・保存command/stream・既存回帰の現在入力との対応は`audit.py`と`audit-result.json`で照合する。

`check.py`はexit 0、設定負対照4件、通常と`-O`の各9テストが成功した。cccc 1.8.0の対象は前後ともPython 2ファイル、関数数16→18、parse error 0。最大認知29・循環21は変わらない。追加した`check_requirements`は認知0・循環1、改行と本文変更の回帰テストは認知1・循環2。新しい閾値や依存は設定していない。

`audit.py`もexit 0。最終文書ログは`target/test-logs/generic-types/docs-20261119T141213312346Z-98fa1ad39d124cb89f9020a4c7ca32d0/`で、5受理・13拒否・19ブロック・41commandが成功した。42基準の実在入口と33個のRustテスト、変更Rust22入力、関連回帰の入力156件、非generic636観測、追加評価順12構成を照合した。保存compilerと現在実体のhashも一致した。同じ文書ログを既存の`tools/test_evidence.py pack`と`restore`でtask内だけに保存・復元し、全ファイルがバイト単位で一致した。`pack.command.json`と`restore.command.json`は各exit 0。`final-input-hashes.json`が今回の入力を固定する。

CI設定の直接検証とローカル入口の成功は、GitHub Actionsの成功とは区別する。以前の`248465f`に対するrun `43971759680`はmodule途中にrunner shutdownでexit 137となり、後続stepはskipされた。原本は`ci-43971759680/jobs.json`と`actions.log`。Task 9を含む新しいremote runは実行していない。

既存の`tests/tagged_unions/docs.py:47`にも、承認済み要件をraw SHA-256で比較する同種の制限がある。同specの承認hash基準はUTF-8 LFで、Windowsの新規CRLF checkoutでは拒否しうる。今回の既存実ファイルはLFであり、同入口はexit 0だった。generic型の変更が導入した問題ではなく、旧suiteと凍結specは今回修正していない。

## 独立審査への引継ぎ

包含循環とgrowthの別判定、DeclId/具体IDとSpan、instance別のmove有効性、private/ABI拒否、C名と保持の境界は、受入表の6.3〜6.5、4.3〜4.5、5.1〜5.5、7.2〜7.4の実在テストへ対応する。Task 2〜6の修復記録と、Task 7.2の832観測・Task 8の文書container負対照を再利用する。今回の文書改行hash修復は、承認内容の固定とraw証拠hashの保存を分離した。

契約と設計境界の独立レビュー、修正が必要なら対象再検証と再レビュー、task/feature完了の判定が残る。正式human承認、push・merge・releaseは行っていない。Windowsローカルのgenerated-C検証をLinux CIやbare-metal実行の成功と扱わない。

## 独立審査と完了判定（2026-11-19）

- VERDICT: APPROVED
- DECISION: GO
- STATUS: VERIFIED
- CLAIM_TYPE: TASK / FEATURE_GO

Task 9の差分と、開始版 `88940496` 以降の機能全体を別担当が審査した。型展開の停止判定と値包含循環、具体型の凍結と本体検査の順序、宣言ID・具体ID・位置、所有権・公開境界・C名と型保持を実ソースで確認した。全8群42基準が実在する検証入口に対応し、必須指摘はなかった。独立審査時の本文は `target/generic-named-types/task-9/record-before-signoff.md` に保存した。

標準セットの初回終了コードは1。成功した12段に加え、system PowerShell 7.7で取り直したfloat 18/18・float-release 47/47を確認した。専用832観測、非genericの636観測、関連回帰、最終文書の41コマンド、fmt・warnings-denied clippy・ccccも対象入力と照合した。

全16実行単位を完了とし、ローカルでの技術的GOを記録する。人による正式承認は保留。新しいCI設定のリモート実行、merge、release、実機bare-metalでの実行も未確認。

進捗を反映した最終ロードマップを入力に含めて文書検証を再実行し、受理5・拒否13・41コマンド、終了0を確認した。原ログは `target/test-logs/generic-types/docs-20261119T142106966064Z-6c72cd43c30f4b6481bba273c3f9ebc8/`。

## 既存の文書検証器の追補

技術的GOを `63238f3` に保存したあと、上記の tagged-unions 文書検証器も、同仕様に記録された LF 基準に合わせた。Git のチェックアウト処理が生成する CRLF 版と元の LF 版を同じ承認済み本文として受理し、本文を1バイト変更すると拒否する。通常・`-O`・`-OO` で文書テストを実行し、それぞれ受理4例・拒否9例・29コマンドが成功した。修正前後の再現と各実行ログは `target/generic-named-types/tagged-docs-eol/` に保存した。
