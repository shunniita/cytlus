# Task 1: 比較用compilerと受入検証の開始点

## Scope

- task開始版: branch `feat/generic-named-types`、HEAD `88940496ed2ef802afc2fdd98e685ea425569489`。開始時tracked差分なし。今回作成したhelper・対応表以外の既存変更を含めない。
- Task 1のValidation境界、要件7.4・8.3・8.4を対象とする。compiler、Cargo、既存fixtureと期待値は変更していない。
- 実装物は`tests/generic_types/compatibility.py`と[受入基準対応表](../acceptance-tests.md)。generic機能の実装・検証成功とはしない。
- RED_PHASE_OUTPUT: N/A。開始版の保存と既存動作の比較入口の準備であり、製品の振る舞いを変更しない。比較入口自身の誤成功は下記の負対照で検査した。

## 保存した開始版

原本は`target/generic-named-types/task-1/baseline.json`。

- manifest SHA-256: `06bec7ed60c3dc0a78e0209970300d8084f6832e6c4e20a39d98c277c46852bf`
- capture: `target/generic-named-types/task-1/capture-20261116T161516444373Z/`
- `committed-source.zip`: Git HEADの原本。SHA-256 `b5449b3a44607f831237b3367ced1a7a07a62a5bceb2ede3725e234ee081c3fb`
- `source.zip`: 現作業コピーのRust/Cargo 42ファイルの実バイト。SHA-256 `2a277b3eb5fb11a578e1bc5de1cfa3042c1e61a68e0db03b8cae341e460ae096`
- compiler: capture内`build/debug/cytlusc.exe`。SHA-256 `8f366b446179f828730d56546521bfa5ce8d8e3cdaa99042b5176b8c1e46f476`

最初のcaptureはGit原本とWindows作業コピーのCRLF差を検出して停止した。失敗先`capture-20261116T161445987857Z/`を残し、元ファイルは変更していない。修正後はGit原本との照合だけCRLFをLFへ正規化し、隔離buildには改行も保持した`source.zip`を展開した。展開後の全42ファイルを作業コピーのraw hashへ照合した。生成C・診断・実行streamの比較には改行正規化を行わない。

隔離buildは`cargo build --locked --offline --bin cytlusc --target-dir <capture>/build`、cwdはcapture内`source`、exit 0。既存の`target/debug/cytlusc.exe`を開始版とはみなしていない。

## 入力・観測と比較入口

- 現在のsnapshot/E2E corpus全122入力: gcc/clang、C11、O0/O2。既存の固定exit/trap oracleとsnapshotに照合した。
- 代表12入力: moduleのdiamond、参照、move、defer、従来のmatch識別子、基本演算とstruct、移動後使用・参照先更新・defer/return・予約名・構文の5拒否例。受理例はgcc/clangのC11/O0で固定exit/stdout/stderrへ照合した。
- 代表入力とoracleは`target/tagged-unions/task-1/manifest.json`から再利用した。以前のcompilerや成功結果を今回の成功根拠にはせず、今回の隔離compilerで実行した。
- helper・過去manifest・source/driver/snapshot・moduleの全sibling `.cyt`/`.c`/`.h`を含め287入力のraw hashを保存した。両compilerには同じ絶対入力pathを渡す。入力hashの変化、原本・隔離実行物の変化、C compilerの変化は比較前に拒否する。
- capture結果: 134入力、129受理・5拒否、636観測（134変換と502 C実行）。変換のexit/stdout/stderr、実行のexit/stdout/stderrを順序付きで比較する。欠落・重複・変更も失敗にする。
- C buildのcommandとstreamも保存するが、一時出力pathを含み得るC compilerのbuild streamを新旧の比較対象にはしない。全buildのexit 0は別途要求する。

実行commandは`C:/msys64/ucrt64/bin/python.exe tests/generic_types/compatibility.py capture`、exit 0。capture配下の1,150 `*.command.json`にはargv・cwd・開始終了UTC・timeout・exit・起動例外と、raw stdout/stderrのpath/hashがある。全commandの起動/timeoutエラー不在と全2,300 stream hashを再読込で照合してexit 0。

変更版の比較commandは`C:/msys64/ucrt64/bin/python.exe tests/generic_types/compatibility.py compare <candidate.exe>`。candidate省略時は隔離開始版を起動する。原本を上書きする再captureは禁止した。

## 負対照・自己比較

`self-test`は観測の欠落・重複・key・exit・stdout・stderrの改変、実processのexit 7保持、実行物不在、timeout、入力hash変化の10対照を確認した。通常起動と`python -O`の両方でexit 0。`assert`無効化によって検査が消える構造にはしていない。

- 最終helperの対照: `negative-controls-20261116T161733142391Z/`、`result.json`で10 PASS。
- 最適化起動: `negative-controls-20261116T161445759770Z/`。その後の変更はcaptureの原本保存とtool解決部分で、対照判定部分は不変。
- 自己比較: `C:/msys64/ucrt64/bin/python.exe tests/generic_types/compatibility.py compare`、exit 0、全636観測一致。原ログは`compare-20261116T161759411356Z/`。1,138 commandと全stream hashを再読込してexit 0。`comparison.json`のSHA-256は`436013c2d3ec75a0f14270a26c8ef3746bba476b1fab7f665a3be348e1648845`。

## Toolchainとcccc

Windows x64、cargo/rustc 1.99.1、gcc 16.2.0、clang 23.1.3、cccc 1.8.0。実体path・hash・version出力はmanifestとcaptureの`version-*.command.json`/streamへ保存した。cargo/rustcはrustup shimに加えて`rustup which`の解決先実体もhash化した。PATH等の関連環境値もmanifestに保存した。共有設定を変更していない。

- 設定: `--no-cache --lang rust src tests`。検索対象のroot/祖先に`cccc.toml`/`.cccc.toml`なし。
- 開始Rust: 67ファイル、3,588関数、parse error 0。認知的複雑度sum 4,319/max 71、循環的複雑度sum 7,294/max 53。raw JSONはcapture内`cccc-baseline.stdout.log`。後で変更ファイルだけを同条件で比較するため、関数別の値も原本に残した。
- 新helper: `helper-checks-20261116T161733295982Z/`にJSON/tableと各commandを保存。1ファイル・12関数・parse error 0。`observe`は認知30/循環13、`capture`は認知36/循環28。分岐はcase/process/oracle/原本検査に対応し、数値だけを下げる分割は行わなかった。

## 完了判定

42基準を順序付き・重複なしで対応表へ照合し、要件/設計/taskの承認hash一致と仮の進行許可を確認した。`git diff --check` exit 0。本taskでは製品ソースが不変なので、tagged-unionsの既存標準14段の完全ログを参照可能な状態のまま保持し、標準suiteを重複実行していない。変更Rustの回帰と最終feature検証は後続taskで行う。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 1
- MECHANICAL_RESULTS:
  - Tests: PASS。capture・compare・self-test・最適化起動の既存完全ログを再利用。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。cccc、hash照合、`git diff --check` exit 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: N/A
- FINDINGS: 必須指摘なし。332ファイルのhash、captureの1,150 commandとstream、636観測との対応を別担当が再照合し不一致0。
- REMEDIATION: なし。
- SUMMARY: Task 1の保存・比較入口・受入対応計画は完了条件を満たす。

reviewerは`/root/generic_design_integration`。設計調査の保持contextを使った別担当の読み取り専用確認で、fresh contextではない。hostが実装し、reviewerは編集も重いsuiteの再実行も行っていない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: generic-named-types Task 1の比較用開始版と受入検証の根拠を保存した。
- EVIDENCE: 開始版`8894049`とraw source 42ファイルを固定し、134入力/636観測、隔離実行物の自己比較、10負対照、全command/stream hashと42基準の対応を確認。別担当APPROVED、上記完全ログと対象hashを再読込。
- GAPS: generic機能の実装・32構成・変更版の標準回帰・FEATURE_GOは未実施で、本taskの完了範囲に含めない。
- NOTES: 次はTask 2.1。正式human承認・merge・releaseは保留。
