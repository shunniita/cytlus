# Task 1.2 公開契約の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 1.9、2.1–2.4、3.1–3.6、6.3の意味検査部分。公開scalar/Unit契約、main除外、固定名と31文字衝突を検証する。
- EVIDENCE: clean baseline `7f6683113b55a16a20780be541a1825236028359`。`target/c-export-task12/baseline.json`、`task-only.diff`、`scope-audit.json`に原本・797 tracked filesのhash・差分を保存した。変更はsemanticと既存test末尾だけで、前taskのtestは不変のprefixである。
- EVIDENCE: 実装前の公開float/main/予約名/31文字衝突の5失敗はexit 101。実行command・入力原本・両streamは`red.json`、`red-tests.rs`、`red.stdout/stderr`。
- EVIDENCE: `verified-focused.json`のcargo testは22+15+38件、`verified-semantic.json`は393件成功、各exit 0。`verified-*.{json,stdout,stderr}`に完全command・最終入力hash・両streamを保存した。fmt/diff-check/ccccもexit 0。
- EVIDENCE: cccc 1.8.0、同じ2ファイルは333→349関数、解析エラー0。collect_globalsは認知22→24、循環15→16。共有の型・固定名validatorの指標は不変。
- EVIDENCE: 新規contextの独立native reviewerはAPPROVED、指摘なし。共有signature/namespace・既存extern診断・本体の扱いとtask境界を確認した。
- EVIDENCE: 検証後に削除したのは、本体型検査を未実装扱いしていた古い説明コメント4行だけ。独立reviewerも原本との差分を確認して既存test証拠を再利用した。最終semantic SHA-256は`fb1bf6660bd3258c4c48cf962ea8795d0029d4e6cc4f7e49c7d3c0a4175caac8`、testは`9478a113c33c1d500845a7c8e4bcf141b2e42d6f8b946e2faa35962bd36ead64`。
- GAPS: 導入名の割当ては1.3、本体/call/C生成の統合は2.1、実C連携・全体suiteは後続task。feature GOと正式な利用者承認は含めない。
- NOTES: ABI区分はExternal/Exportedのenumとし、診断表示だけを文字列へ変換する。既存の予約名集合・登録順を変えず、公開signatureの制限をlocal型へ広げていない。
