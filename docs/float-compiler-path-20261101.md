# 浮動小数の記録readerにおけるcompilerパス比較の修正

2026-11-01 JST。exportの全体回帰で見つかった、上流`c-target-fidelity` Task 10（TargetQualification）の修正である。Cytlusの構文・ABI・生成物は変更していない。

## 原因と変更

WindowsのPATHに`C:/msys64/ucrt64/bin`を含めると、Get-CommandのSourceは`C:/msys64/ucrt64/bin\gcc.exe`になり得る。一方、CapturedCommandの再現情報は`C:\msys64\ucrt64\bin\gcc.exe`へ正規化する。readerが両者を文字列のまま比較し、同じbinaryを全16構成で誤拒否していた。

同じ原本記録について、raw path比較だけがfalse、GetFullPathによる比較・version・実binary hashは全てtrueだった。readerの2箇所で、両方が完全修飾パスであることを要求し、GetFullPath後の値を比較する。記録されたraw値を変更しないため、configuration hash・較正の関連hash・原本は保持される。別compilerや、同じファイルへ解決される相対パスは引き続き拒否する。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: FIX
- CLAIM: 正しいcompiler記録をパス区切り文字の表記差で拒否せず、別compilerと相対パスを拒否する。
- EVIDENCE: clean baseline `d759a7f0a04525e547dc5b50176c169d15e2f3d0`、全820 tracked filesのhashを`target/float-compiler-path-20261101/baseline.json`へ保存した。変更は`tests/float/FloatRelease.psm1`と`test_release.ps1`の2ファイル、818ファイルは不変。
- EVIDENCE: 原本の1構成を読む`repro.py red`と`red-with-tests`はexit 1、同じ原本を読む`green`はexit 0。各JSON・完全stdout/stderrとidentity-probeを同directoryに保存した。
- EVIDENCE: `pwsh -NoProfile -File tests/float/test_release.ps1 -CandidateDirectory target/test-logs/float/candidate-20261101T141141183Z-36340`はexit 0、47 PASS・0 FAIL・0 SKIP。完全16構成の肯定例、区切り文字の肯定2件、別compilerと同一ファイルへの相対パスの陰性、従来の全陰性、CLIからgcc/clangの生成・実行が成功した。約153.35秒で標準入口の240秒枠内。
- EVIDENCE: 完全command・入力hash・両streamは`target/float-compiler-path-20261101/release.json`と`release.stdout/stderr.log`。下位記録は`target/test-logs/float/release-tests-20261101T142653244Z-48356/`。
- EVIDENCE: 独立native reviewerはAPPROVED、必須修正なし。2ファイル差分SHA-256は`62685b1edfb7fad4052ac9c0e128c619d7c7b36a8423db54cc937018ff6e31b4`。reader SHA-256は`c0a4a1af242a0f1bc7af63060bc21f128239dc212cd1f67d9072dfdc2fd116da`、testは`11d24b37bb6e72cb1807576b0ec9f077185075587b73fd792568c74c3d986589`。PowerShellはcccc対応外で未計測。
- GAPS: 正式なrelease承認や認定recordの公開は行っていない。
- NOTES: MCP索引はpartial/metadata_changedだったため、実ソースを読んで補った。記録値の書換えや期待値の緩和は行っていない。

## 標準検証との関係

最初の`pwsh -NoProfile -File tests/run_compact.ps1`は13段成功、float-releaseだけが失敗してexit 1だった。完全な失敗記録は`target/c-export-validation/compact/`と`target/test-logs/20261101T140408632Z-6b557b472c394a2db4e923fa38e294c9/`にある。

他13段に依存されないreaderとそのtestだけを修正したため、その13段の完全証拠を再利用し、影響する最後の1段を再実行した。float候補16構成・独立較正2件の原本は変更しておらず、Cytlus/Rust source、生成C、固定oracle、compiler版も一致する。全14検査の成功と、初回のcanonical command自体がexit 1だった事実を区別する。
