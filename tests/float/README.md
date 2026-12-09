# 浮動小数targetの候補検証

`pwsh -NoProfile -File tests/float/run_float.ps1` はgcc/clang × C99/C11/C17/C23 × O0/O2の16構成と、各compilerの独立FMA校正を実行する。必要なcompiler・校正が欠ける場合もskip成功にはせず、終了値1と候補recordを残す。

GCC と Clang の判定には、ABI 試験をコンパイルしたときの `__clang__` と `__GNUC__` の定義を使う。指定と実測が異なる構成は `unverified` として記録する。保存済み記録を読み戻す際にも同じ観測値を照合する。

候補は `target/test-logs/float/candidate-<UTC時刻>-<PID>/` だけに保存する。掲載済みrecordを編集せず、公開・release判定も行わない。`-Compiler gcc -Standard c11 -Opt O2` は調査用の部分実行で、cellと対応校正が成功しても16構成が揃わないためrun全体はunverifiedになる。`-NoCalibration` は各cellもunverifiedにする。

各cellの `record.json` はidentity、compiler、build、runtime、evidence、resultを持つ。captureの実引数、Started/TimedOut/StartError/ExitCode、期待stdout/stderrと実測値、log、正確な成果物byte hashを保存する。正常終了はzero、実停止はnonzeroという期待predicateを個別に使う。起動不能・timeout・情報欠損はunverified、実行した検査の不一致・予期しない終了はnonconforming。融合しないFMA陰性対照は設計どおりunverifiedとする。

通常構成は既存numeric 345ケース、stop 38ケースのtest/hosted/未加工productionの3実行、literalの固定bits/sign検査、括弧の既存311ケースとwarning/値/LRLR検査、Unitの既存snapshotと実行を含む。stopのdebug生成物を実行し、release生成Cとの完全一致を別に観測する。release生成物を別途実行したとは記録しない。

FMA校正だけに `-O2 -mfma -ffp-contract=fast` を使う。通常helperはconstant/runtime両経路で丸め結果へ一致し、volatile結果保存だけを除いた対照のruntimeはf32 `a8800000`、f64 `b970000000000000`へ融合することを要求する。raw constantの結果は補助観測であり、校正の成否条件にしない。compiler binary/version/triple、host、source、fixture/oracle hashが一致した独立校正を各通常cellへコピーして関連付ける。

再現commandは実行ファイルと順序付きargumentListのデータで、shell文ではない。portable欄の `{record}` はそのrecord.jsonを含むdirectoryを表す。source・fixture・Cytlus binary・C生成物・harness・oracle・log・校正を各cellへ含める。外部compiler等のhost toolは記録された実パス・版が必要になる。

source identityは相対pathのordinal順と、CRLFだけをLFへ揃えたRust/Cargoファイルhashから作る。成果物hashはbyte単位。configuration hashはmap keyを再帰的にordinal順へ揃え、引数arrayの順序を維持し、一時directoryを成果物roleへ置き換える。commit名は観測情報で、現在のHEADとの一致を適合条件にしない。

`pwsh -NoProfile -File tests/float/test_records.ps1` は実際の終了失敗・起動不能・timeout・oracle不一致とhash/既存候補保存を検証する。完全候補の追加確認は `-InspectComplete -CandidateDirectory <候補directory>` を指定する。

掲載済み証拠の検査は `pwsh -NoProfile -File tests/float/run_float.ps1 -Release` で行う。既定の `tests/float/qualification/<record-id>/` にある通常recordを列挙し、16種類のcompiler・規格・最適化slotを各1件以上要求する。本当に異なる設定は同じslotへ複数掲載できるが、同じconfiguration hashの重複は拒否する。掲載が無い場合の終了値1はNOT_READYであり、掲載作業やrelease判断を代行しない。

readerは全6section、現行Rust/Cargo sourceと21件の検証入力、生成C・harness・oracle・実行file・全logのbyte hash、順序付きbuild引数、形式・ABI・Cランタイムの観測、345固定numeric・114停止・311括弧・literal・Unit・profile一致と別校正の関連付けを確認する。保存された成功labelだけでは通らない。record内のpathだけを読み、外部参照やlinkを拒否する。保存された再現commandは実行しない。

生成Cの必須一覧は通常8件、校正2件で固定し、harness4件・oracle4件も集合で照合する。source・検証入力・形式観測のC、record内の実行fileとcompile入力/outputはinventoryへの登録を要求する。ファイルと記録一覧の両方を削除しても、必要な証拠を省略できない。

標準 `tests/run_compact.ps1` はRust・snapshot・算術・E2E・出力契約・評価順序の12群に続いて、浮動小数点の通常16構成と独立校正2件を検証する。次の `test_release.ps1` は、同じ実行の `float.stdout.log` に記録された適格候補を使う。候補が不合格の場合やログから特定できない場合は、この段階も失敗する。

`test_release.ps1` は対象の候補を `target` 内にコピーし、実際のRelease入口が完全な16構成を受理することを確かめる。15構成・欠損・失敗・timeout・空・部分JSON・重複・古いソース・oracleや成果物、ログ、校正の改変を拒否することも検査し、現行CLIから生成したCをGCC・Clangで実行する。単独で呼ぶ場合は `-CandidateDirectory` で候補を指定でき、省略すると保存済みの適格候補から最新のものを選ぶ。検査用の `-QualificationRoot` は隔離したコピーを指す。

## Linux x86_64 での候補作成とRelease受入

glibc に動的リンクする Linux x86_64 環境（WSL2 を含む）と、FMA 命令を実行できる CPU を用意する。PowerShell 7.5 以上、安定版 Rust/Cargo、Git、`env`、binutils の `objdump` が必要。C23 を含む16構成を実行するため、`gcc` と `clang` は GCC 14・Clang 18 以上を使う。Ubuntu CI が使う binutils は 2.42。ソースで使う let チェーンは Rust 1.88 で安定化された。[Rust 1.88 リリースノート](https://blog.rust-lang.org/2025/06/26/Rust-1.88.0/)

リポジトリのルートで次を順に実行する。2本目は、1本目の標準出力から今回の候補を選ぶ。

```bash
mkdir -p target/test-logs/float-local
pwsh -NoProfile -File tests/float/run_float.ps1 > target/test-logs/float-local/float.stdout.log
pwsh -NoProfile -File tests/float/test_release.ps1 -CandidateLog target/test-logs/float-local/float.stdout.log
```

候補が揃うと、1本目のログに `qualified float candidate cells=16 calibrations=2 logs=...` が出る。2本目は通常16件を、それぞれが参照する校正とともにコピーし、そのコピーを `run_float.ps1 -Release -QualificationRoot` へ渡す。Linux と Windows の記録は別々の候補ディレクトリに置く。

Linux の記録には、CPU、distribution、kernel の原本、LP64、数値検証の実行ファイルの ELF 動的依存、ローダーが実際に読み込んだ libc のパスと版表示を保存する。WSL2 で作った記録は kernel の版から区別できる。Ubuntu CI の `float-linux` ジョブは候補作成とRelease受入の両方を実行し、失敗時に候補とログを保存する。

## 現sourceの検証状況

2026-12-04、`main` の `374efc0d` を展開したソースから、Windows x64 の配布候補と浮動小数点の認定候補を作成した。通常16構成と独立校正2件が通過し、各通常構成に保存された release 版 `cytlusc.exe` のSHA-256は、静的Cランタイムで作った配布候補ZIPの実行ファイルと一致した。ZIPから取り出した実行ファイルで5入力を各構成の記録と照合し、生成Cは80比較すべてでバイト一致した。認定チェッカーの受入テスト55件も通過した。

ローカル証拠は `target/windows-cli-374efc0d/` に保存した。ZIPと候補記録の対応は `float-static-artifact-checks.json`、候補検証と認定チェッカーのログは `float-static-transcript.log` と `float-static-release-test.log` にある。既定の認定ディレクトリへの登録と公開判断は保留中。

登録用の16件は同じディレクトリの `cytlus-float-qualification-374efc0d.tar.gz` にまとめた。別ディレクトリに展開した46,608ファイルはアーカイブ化前とバイト単位で一致し、展開先の `qualification/` を `run_float.ps1 -Release -QualificationRoot` に渡すと16件すべて受理された。アーカイブのSHA-256と実行結果は `float-qualification-archive-verification.json` に記録した。記録には検証環境のローカルパスが含まれる。

2026-11-29、可変スライスと飽和加減算を統合した `c037707` で、Windows x64 の16構成とFMA校正2件が成功した。同じ候補を使う `test_release.ps1` も55件すべて成功した。候補と受入ログの保存先は[統合検証記録](../../docs/mutable-slices-saturation-integration.md)にある。認定記録の公開は保留している。

2026-12-06、WSL2 Ubuntu 26.04（glibc 2.43、GCC 14.3.0、Clang 18.1.8）で通常16構成と独立校正2件が通過し、`test_release.ps1` の68件と標準検証の全段が成功した。同日、GitHub の ubuntu-24.04 で `float-linux` ジョブも成功した。環境と結果は[Linuxの検証記録](../../.kiro/specs/linux-float-qualification/verification/linux.md)にある。これはローカルとCIの実測であり、認定recordの公開ではない。

2026-11-04の Linux での括弧検証の結果は、[修正と再現記録](../../docs/parentheses-portability-20261104.md)にある。

2026-10-03に、現sourceの`e2d97d9`をWindows X64で検証した。標準検証14段はすべて成功し、exit 0だった。環境と結果は[検証記録の追記](../../.kiro/specs/expression-evaluation-order/validation.md#追記-現sourceのwindows検証2026-10-03)にある。これはローカル実測であり、認定recordの公開ではない。

別のWindows環境で確かめる場合の条件を次に示す。現行readerが受理する証拠にはWindows X64、LLP64（int/long/pointerが4/4/8 byte）、実際に実行したnumeric PEのCRT import観測が必要になる。PowerShell 7.5以上（`ConvertFrom-Json -DateKind`）、edition 2024対応Rust/Cargo、git、gcc、clang、objdumpを用意し、CPUのFMA対応とcompilerの最適化・link構成も実測する。ツールがインストールされているだけでは認定にならない。

最低限、同じWindows checkoutで次を直列実行する。2本目は、1本目の`logs=`が示す今回のcandidateを明示する。

```powershell
pwsh -NoProfile -File tests/float/run_float.ps1
pwsh -NoProfile -File tests/float/test_release.ps1 -CandidateDirectory '<今回生成されたcandidateのdirectory>'
```

必要なのはgcc/clang×C99/C11/C17/C23×O0/O2の16構成と独立FMA校正2件が揃った証拠であり、部分実行や`-NoCalibration`は代用にならない。Linux上の`.exe` symlinkでもWindows確認を代用できない。新Windows laneの追加・実行はprivate repositoryの費用とtoolchainが未確認のため保留している。

2026-09-13の[過去の修復記録](../../.kiro/specs/c-target-fidelity/implementation-inventory-repair.md)には成功が記載されているが、そのcandidate/raw証拠は今回のcheckoutにない。現sourceの成功証拠として流用しない。Windowsで両commandが成功しても、認定recordの公開とrelease判断は別工程のままである。
