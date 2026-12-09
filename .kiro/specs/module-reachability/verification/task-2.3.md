# Task 2.3 helper・停止の入口・strの型定義を選んで出力するの完了検証

- STATUS: VERIFIED
- CLAIM: 「planの選択 → 停止の要否 → 選択したhelperの描画」の順で、checked・cast・float・bitwise・wrappingのhelperを従来の全体の列のfilterで選び、文字列helperは比較・符号付き添字・符号なし添字ごとに保持するsiteから要否を決める。停止の入口（freestandingのhandler宣言を含む）は選んだhelperから決める。`compile_program`は`import`のある入力に`KeepSet::compute`を渡し、出力の除外を有効にした。
- EVIDENCE: RED 101（3件失敗）→ GREEN 9件。到達できない関数にだけある各helper・停止・`str`の型定義の不在、残る単位の基準とのbyte一致と順序、hostedとfreestandingの選択の一致、生成C 74件のgcc `-Werror -Werror=unused-function`でのcompile。`cargo test` 1,184件成功、fmt・clippy exit 0、cccc exit 0（`generate` 20/20）。担当agentが`tests/snapshot/run_snapshot.ps1`（120件成功）と`tests/modules/run_matrix.ps1`（exit 0）を実行した（`target/reach-task23/snapshot-host.log`、`modules-host.log`）。
- NOTES（担当agent）: 実装はCodex（`--fresh --write`）。Codex内のreviewerは修正の要る指摘なし。`docs/LANGUAGE_SPEC.md`の「未使用でも含まれる」は旧動作で、3.3で更新する。
