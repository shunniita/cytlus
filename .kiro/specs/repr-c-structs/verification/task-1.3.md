# Task 1.3 repr(C) structの名前とfield型の検証の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 2.1–2.4、3.1–3.8、5.1・5.2・5.4と7.3の意味部分。`RawGlobalIndex`へrepr(C)の列を加え、`validate_repr_c_structs`・`validate_repr_c_field`でstruct名・field名・`main`・31文字衝突・field型・空structを検証する。`validate_abi_type`は未変更。
- EVIDENCE: REDは`target/repr-c-task13/red.log`（実装前に`cargo test --test repr_c_structs`が17成功・10失敗）。
- EVIDENCE: GREENは同directoryの`fix-test`（`cargo test --all-targets` exit 0、失敗0件、`tests/repr_c_structs.rs`は29件成功）・`fix-fmt`・`fix-clippy`（いずれもexit 0）。
- EVIDENCE: 改名される相手（`int…_t`）との31文字比較の除外は、除外を一時的に外すと新しいtestだけが失敗することを実装担当が確認した。
- EVIDENCE: cccc（認知/循環）: 新規`validate_repr_c_structs` 17/11、`validate_repr_c_field` 8/9、`is_portable_c_spelling` 1/3。`validate_fixed_name`は3/6から3/4。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）は1回目REJECTED（改名される相手との衝突除外のtest欠落、ほか軽微4件）、修正後の2回目APPROVED。reviewerはtest・clippy・fmtを再実行した。
- GAPS: `is_remapped(name, Member)`の分岐は、該当する規則がすべて`_`始まりで文字種の検査に先に落ちるため、現状では到達しない（designの規定として残す）。ABIでの受理は1.4。
- NOTES: 生成Cでは通常の`struct FILE`が`cytlus_FILE_0`、repr(C)の`cytlus_FILE`が字面のまま出る。実装はsubagent（sonnet）。正式な利用者承認は保留。
