# Task 1.1 属性構文の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 1.1–1.8、6.3の構文部分。通常関数の公開属性、Span、不正位置・重複・未知名の診断と後続宣言への回復を実装した。
- EVIDENCE: baselineは`7bb59711f92ea49adb3b8e6d41091c74597de4fd`、clean tree。原本参照・全tracked hash・空の差分は`target/c-export-task11/baseline.json`。task差分と新規testは`task-only.diff`、対象外の変更なしは`scope-audit.json`。
- EVIDENCE: 公開属性の受理testは実装前に未知文字`#`でexit 101となった。`red.*`と`red-source/`にcommand・原本・完全streamを保存した。関数ヘッダーの回復で診断が重複する追加REDも`header-red.*`に残した。
- EVIDENCE: `cargo test --test c_export_functions --test diagnostics --test extern_c_functions`は12+38+15件、parser 54件、lexer 16件が成功。fmt、diff-checkはexit 0。完全command・終了値・各stdout/stderr・検証時のsource原本とhashは`target/c-export-task11/verification.json`、同directoryのlogと`green-source/`。
- EVIDENCE: cccc 1.8.0、6ファイル230関数、解析エラー0。新規parse_export_functionは認知5/循環6、parse_export_attributeは1/2。parse_blockは6/9→9/11。対象外を成功扱いしていない。
- EVIDENCE: 新規contextの独立native reviewerはAPPROVED、必須指摘0件。同期点の説明に`#`がないFYIは3コメント行だけ修正し、再確認もAPPROVED。最終parser SHA-256は`d416803ad9c09ff8fd466a74c08b715ca140ff6e14fd4b89ed43090429ffd050`。他5対象ファイルは検証時hashと一致する。
- GAPS: 公開ABI型・main・固定名の意味検査は1.2、導入名の割当ては1.3、統合・実C連携・全体suiteは2.xに属する。feature GOは未判定。
- NOTES: 検証後のsource変更は同期点一覧へ`#`を加えた3コメント行のみで、独立reviewerも原本との差分を確認した。実行testとccccはこの非動作変更に対して再利用した。正式な利用者承認は保留。
