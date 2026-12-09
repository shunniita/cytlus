# Task 1.2 C標準headerのmacro名の表の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 3.2・3.3が参照する`src/cmacros.rs`の`is_standard_macro_name`。C99–C23の標準headerがobject-like macroとして定義する名前の完全一致表（45行）と、future library directionsがheaderのmacroとして予約する接頭辞の表（26行）。
- EVIDENCE: 一次資料N1256・N1570・N2310・N3220をopen-std.orgから取得し、テキスト化して参照した（作業時のscratchpadに保存。リポジトリ外）。接頭辞表は各版のfuture library directions（C99 7.26、C11/C17 7.31、C23 7.33）の全文と照合した。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）は4版のAnnex Bから全大文字の識別子を抽出し、すべてが完全一致表か接頭辞表で覆われることを確認した。1回目はREJECTED（`static_assert`の漏れ、ほか軽微5件）。修正後の2回目はAPPROVED。残った軽微な1件（`__bool_true_false_are_defined`がC23に残ることの表記）はコメントで補った。
- EVIDENCE: `target/repr-c-task12/`の`build`・`test`・`fmt`・`clippy`・`cccc`がexit 0（修正前）。修正後に`cargo test --lib cmacros`（5件）、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`の成功を再確認した。cccc: 最大は認知7・循環7（test関数）。
- GAPS: C99–C17の個別の版差（各行がどの版にあるか）はC23のAnnex Bと各header節の確認に基づき、C99–C17のAnnex Bを行ごとには照合していない（reviewerの全大文字識別子の抽出で欠落なしは確認済み）。小文字のobject-like macroは抜き取り確認。Annex Kの名前（`RSIZE_MAX`等）、処理系定義の`__STDC_NO_*`は含めない。
- NOTES: 実装はsubagent（sonnet）、修正は担当agent。1.3で呼ばれるまでの`allow(dead_code)`は1.3で外す。正式な利用者承認は保留。
