# Task 6.2: 公開compileと実生成C

## Scopeと原本

- 開始HEAD: `f21a09247e9b154fb868e7a7b3cabd273c2784c3`、branch `feat/generic-named-types`、事前clean。
- `target/generic-named-types/task-6.2/start/`にtracked.zip、Git原ログ、77 Rust/Cargo入力のraw hashを保存。開始入力はTask 6.1の最終archiveと一致した。
- 変更は解析入口・型使用走査・凍結・型検査・pattern・検証済み境界と契約テストの既存10 Rustファイル、新規codegen test 1ファイル、smoke用4 fixture。Cargo・既存fixture/期待C・要件/設計/tasks条項は不変。

## 接続した境界

宣言の型仮引数に加え、field/payload、parameter/return、参照/配列の内側、local注釈、全構築式、cast先の型引数を検出して具体化の経路へ渡す。本体は既存walk_bodyを使い、未使用関数・短絡・defer・for内も対象とする。型引数のない既存programは従来経路を維持する。generic宣言のない不正な型引数も具体化側のarity診断へ到達する。

全ての暫定generic拒否を外し、完成した実SemanticModelを公開validate_programからC生成へ渡す。Task 6.1のtest専用semantic入口を削除し、同じ内部統合テストも公開境界から取得する。型別の評価計画・C描画・一時値・関数localの実装は既存処理を使う。

凍結済みSourceTypeUsesは収集完了を保持し、型syntaxとstruct構築の実消費でcache欠落を内部不変条件違反として止める。旧経路のoptional lookupは維持する。patternはinstantiation seedにせず、宣言lookupと対象enum originで解決する。未知pattern名はcacheへ戻さず、既存の名前解決による診断を返す。

## REDとレビュー修復

以下は`target/generic-named-types/task-6.2/`配下。command.jsonはargv/cwd/時刻/timeout/exit/stream hashを保持し、stdout/stderrに完全raw logを保存した。

- red-public: exit 101、28成功/4失敗。以前から保留した公開成功期待を有効にし、未使用template、構築、pattern、所有/参照/deferがpending guardで止まる実失敗を保存した。最終公開契約は32成功/0 ignored。
- red-cache-omission: exit 101。実collect/freeze/finish後の注釈/構築entryを故障注入で一件ずつ除くと、旧lookupへ進めてしまう実失敗。checked境界を接続し、green-cache-omissionはexit 0。
- red-pattern-boundary: exit 101。収集完了後にMissing::Someを読むと非seedのpattern spanをcacheで要求してpanicした。未知名解決をcache非依存に分離し、green-pattern-correctedは2成功。未知module、private、別宣言、struct kindの既存負対照も維持する。

primitiveのi32 patternは既存parserが拒否する。初回green-pattern-boundaryはsemantic診断を誤期待したため失敗し、既存文法の診断へ期待を修正した。新codegen testの初回green-codegenも既存C型表記をintと誤認したassertで失敗したため、公開compile成功と実C build/runtimeで確認する形にした。両ログを保持し、製品処理や文法をテストへ合わせていない。

## 実生成Cの固定oracle

`tests/generic_types/smoke.cyt`とsmoke_support.cytを公開CLIからCへ変換し、smoke-driver.cとgcc C11/O0/hostedでbuildして実行する。Pair・Maybe・Outcome、copy/move、別moduleの同名Box、配列、共有/可変参照、観察match、defer逆順、再帰が範囲。固定期待はsmoke-oracle.jsonのexit 0と4行のtrace `8 / 2 / 20 / 10`で、実行結果から作らない。

レビューを受け、配列の一要素を変更した後に他要素と元のpairが変わらないことを検査した。再帰は戻り値をtailへ受けてから自分のlocalを読むため、呼出し前の退避だけで誤った共有storageが隠れない。C buildと実行はTask 6.2の一構成で、32構成とrunner失敗契約はTask 7の範囲。

## 最終検証

最終532入力のraw archive SHA-256は`c145eebf22af2207209652ad94f75f5353de389ab755c09ee8a7f94d1aa7f2a3`。最終clippy/build/fmtは各exit 0、全Rustは31群1,534成功/0 ignored。ccccは同じ1.8.0・設定・`--no-cache`で、開始版既存10ファイル/1,235関数/parse error 0、最終同じ10ファイル/1,245関数/parse error 0。新規testを含む11ファイル/1,246関数/parse error 0。開始sourceは77入力と前Taskのraw archiveへ照合した。

analyze_semanticsは認知6/循環7、type_struct_literalは32/19を維持。resolve_pattern_enumは8/8から12/10、requires_instantiationは6/6、has_argumentsは3/4、checked_type_atは0/1。値だけで分割せず、patternと通常の型使用という契約の違いで責務を決めた。前後集約はcccc-comparison.json。

最終互換原ログは`target/generic-named-types/task-1/compare-20261116T204922890033Z/`、comparison.json SHA-256は`ccf01a48df3f7629247aa0a81d7c448897b28919e4d7bad900535b8962242e17`。636全recordが一致した。初回比較も含む合計2,324 command（task内48件）の全stream、532現入力/全archive entry、開始77入力、旧固定入力/42開始source/tool・最終比較compilerのhashをverify-evidence.pyで照合し、exit 0のevidence-check.jsonを保存した。

smoke-finalのtranslate/gcc-build/runtimeは各exit 0で、固定traceと一致した。生成Cはtranslateのstdout hashと一致し、runtime executable、oracle、最終compilerもhashで固定した。CLI 3拒否対照は未知pattern・非genericへの型引数・move後の再使用についてexit 1、空C、所定の診断を確認した。panicへ流れず、pending診断にも戻らない。

graphはroot一致ready、最終coverage generationは`2026-11-16T20:45:52Z`。関連16pathはno_recorded_issueでもmetadata_changedのため実sourceを確認した。関連queryは28結果でhas_more false。索引だけによる網羅性の主張はしない。

収集漏れを内部不変条件として検出するという設計条項に実装が足りなかった点を修復した。正式human承認・feature GO・公開は保留。標準14段の最終適用、32構成・runner契約・利用文書は後続taskで確認する。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 6.2
- MECHANICAL_RESULTS:
  - Tests: PASS。全Rust31群1,534成功/0 ignored、公開契約32成功、636全record一致。
  - TBD/TODO grep: CLEAN。暫定generic拒否・test専用semantic入口の残存なし。
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy/build/fmt各exit 0、ccccは11ファイル/1,246関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。公開入口を実解析/C生成へ接続し、非generic経路を維持。
  - RED phase: VERIFIED
- FINDINGS: 未解決の必須指摘なし。収集漏れ検出とpattern panicの指摘は解消。配列独立性・再帰後localの実行検査も確認。
- REMEDIATION: なし。
- SUMMARY: 別担当も532入力、2,324 commandの全stream、archive/比較SHA、636全record、実gccと固定trace、CLI拒否3件を直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い検証・MCP照会を再実行していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 6.2の公開compileと実生成Cの限定完了。
- EVIDENCE: 公開受理・cache欠落・patternの実RED、全Rust/静的確認/636比較、532入力と完全ログ、公開CLIから実生成Cの固定値/trace、別担当APPROVEDを直接確認した。
- GAPS: Task 6.2の範囲ではなし。32構成、runner契約、利用文書、最終統合審査はTask 7〜9。
- NOTES: 正式human承認・feature GO・公開は含まない。次はTask 7.1。
