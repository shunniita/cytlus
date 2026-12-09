# 実装前の検証基準

- 実装開始基準: `aecc795e92616c6de673e41c07b95f95ce3c6293`（先行3修正を保持）
- 専用branch: `feat/expression-evaluation-order`
- 実測した環境: Rust/Cargo 1.99.0、PowerShell 7.6.6、Python 3.12.14、GCC 14.2.0、Clang 21.1.8、Linux x86_64
- 初期treeにコンパイラ実装の変更はない。design-onlyのspec一式のみ追加した。

## 先行検証から引き継ぐ環境限界

先行3修正の検証記録を実ファイルで確認した。標準12段のうち前半10段は成功、float/float-releaseは失敗している。

1. parentheses runnerはLinuxでも `target/debug/cyanc.exe` を起動しようとし、ファイルがなく開始に失敗する。
2. 独立FMA校正のruntime識別はWindows PEのみ対応し、Linuxはunverifiedとなる。
3. 完全なfloat候補が作成されないためrelease受入条件も満たさない。

先行作業では未変更mainの隔離checkoutでも同じ原因を再現し、float source 3本の生成Cがmainとparser修正後で同一だったと記録されている。これを今回のfloat生成Cの合格証拠として再利用しない。今回の変更に対応する数値/順序試験を実行し、環境限界と新しい失敗を分ける。

確認元（同一workspaceの先行成果物）: `cyan-deliverables/README.md`、`cyan-deliverables/platform-limit-evidence.json`。元の詳細ログは `cyan/target/test-logs/float/candidate-20261001T231540942Z-8014/`。

この記録は実装後の全検証成功を意味しない。
