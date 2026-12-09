# Task 1.3 CLIの`--freestanding`の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 1.1–1.3と6.4のCLI部分。`src/main.rs`へ`select_profile`を加え、第1引数の`--freestanding`だけをprofileの指定と読み、要件1.3の誤りを使い方の表示・stdoutなし・終了コード1で拒否する。flagなしの形と引数なしの文言は変えない。
- EVIDENCE: REDは`target/fs-task13/red.log`（`cargo test --test freestanding_cli`で4件中2件失敗、exit 101）。GREENは`target/fs-task13/test.log`（`freestanding_cli` 4件・`cli` 21件成功）、clippy・fmtがexit 0。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）がAPPROVED。reviewerはbuild済みbinaryで各形を実行し、`tests/cli.rs`が無変更であることを確認した。
- NOTES: designはCLIのtestを`tests/freestanding_profile.rs`に置くとしたが、binaryを起動するtestは`tests/cli.rs`の方式に合わせて新規`tests/freestanding_cli.rs`へ分けた。実装は担当agent。正式な利用者承認は保留。
