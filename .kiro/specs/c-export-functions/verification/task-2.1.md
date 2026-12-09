# Task 2.1 本体・call・C生成の統合検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 2.5、2.6、4.1–4.3、4.6、4.7、5.1、5.2、6.3、6.4の統合部分。公開関数も通常の本体・呼び出し・C生成の契約を使う。
- EVIDENCE: clean baseline `f2079e26a81a03faf6934e505ab1c5875dd7dbb5`。変更は`tests/c_export_functions.rs`の4test・214行追加だけ。799 tracked filesの監査、既存test prefixと112 goldenの不変、task差分は`target/c-export-task21/{baseline.json,scope-and-checks.json,green-tracked-hashes.json,task-only.diff}`。
- EVIDENCE: 全scalar/Unit/ゼロ引数のprototypeと定義、非static、main/callerなしの生成、通常/公開の前方・再帰・extern callと生成Cの一致、13負例の診断文・span断片一致、非ABI型の通常callee/localを直接確認した。共通codegen・semanticは変更していない。
- EVIDENCE: `cargo test --all-targets`は1013件成功。fmt、clippy全targetのwarnings拒否、snapshot 112 PASS・0 FAIL・0 SKIP、diff-checkは全てexit 0。command・完全stream・hashは`scope-and-checks.json`と各`*.command.json/stdout.txt/stderr.txt`、原本は`green-source/`。
- EVIDENCE: cccc 1.8.0、同じtest 1ファイルは34→40関数、解析エラー0、最大認知8/循環5は不変。新規contextの独立native reviewerは原本・差分・完全ログを照合してAPPROVED、阻害事項なし。
- EVIDENCE: 最終test SHA-256は`2794bdf6bc6d231631fbd008da07486d4e632fbd0b83483c8f7306d936e216b3`。snapshotの下位完全ログは`target/test-logs/snapshot/20261101T135131408Z-ec870c06f40a4c8b9793992a3a804eaf`。
- GAPS: 別TUからの実link/run・全16構成は2.2、利用文書は2.3、標準14段とEO全16構成を含むfeature判定は2.4。feature GOは未判定。
- NOTES: REDはN/A。既に正しい統合経路の直接検証を承認済みtaskが許可しており、production動作の変更はない。保存された初回のtest作成上の構文・fixture誤りはbehavioral REDとして扱わない。
