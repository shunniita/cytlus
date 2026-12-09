# Task 4.1 検証記録

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: OrderedValuesの型付きcaptureによりfloat加減乗算・比較・実引数を順序化し、既存helper・短絡・値コピーを維持するtask 4.1
- EVIDENCE: clean baseline `fea7478e0c4c4af112eb97e77246cbdfa1f353cb`、対象11ファイルのtask-only patchと現行hashが一致。実装担当READY_FOR_REVIEW、独立レビューAPPROVED
- GAPS: 標準compactのfloat/float-releaseは既知のLinux環境制約で失敗。feature全体は未完了で、FEATURE_GOではない
- NOTES: 以下の実測と完全ログを再利用。commit前の文書・task状態更新はテスト対象sourceを変更していない

## 実測

- 構造試験8件、cargo全858件、snapshot87件成功
- GCC/Clang × C11 × O0/O2で6ケース × 計測版/元C、計48観測成功。全6比較、f32/f64加減乗算、nested/混合引数、短絡、trapとentry marker付きtimeoutを確認
- REDでは第1引数boomより第2引数spinが先に動き、`@S`付きtimeout。GREENでは`@T`付きtrap。構造試験も実装前に7件失敗を記録
- array generated-C/const 128件、slot/stack 69件、名前衝突4構成、fmt、clippy、diff check成功
- 標準compactは前半10群成功、全体exit 1。floatのparentheses起動先`cyanc.exe`固定、FMA runtime同定Windows PE限定、その候補不足によるfloat-release失敗を確認

完全ログ・command・source snapshot: 同一workspaceの `cyan-evaluation-baselines/task4.1/` 配下。REDは `red-structure-valid/`、`red-trace/`。GREENは `green-focused/`、`green-trace/`、`cargo-final/`、`fmt-clippy/`、`compact/`、`arrays/`、`collision/`、`green-slot-model-final/`、`final-format-diff-2/`。task-only patchとhashは `target/task-evidence/task-4.1/`。

## 付随するstack参照修復

独立debugの判定はRETRY_TASK。旧runnerのregexと参照Cが、新しいi32引数captureを含まないため65/67となった。参照にも等価なscalar captureを残し、2 Payload / 1 arrayというaggregate slot数・型サイズ・上限式・paddingは変更せず、69/69へ修復した。fresh repair担当と独立reviewerが保存source/hashと生の測定値を確認した。

RED/GREENの生成C SHA-256は同一の `aece30fa4d34c31ee96d709d3efdce33a54f4b1eb90dd7732f35065947cefddb`。Clang O0生成側1848 bytes、参照1336 + 2 × 256 = 1848 bytes。全stack量が不変だと主張するものではない。

aggregate/read/place/while保護、EO全16構成、標準入口への新harness統合は後続task。
