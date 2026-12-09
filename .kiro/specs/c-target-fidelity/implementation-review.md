# 実装レビューと検証

## Task 1

- 実装者: implement_task1。レビュー: review_task1、APPROVED。修正を要する指摘なし。
- RED: `cargo test float_fidelity --lib`、一時flag OFFでexit 1、3 failed / 1 passed。ONでexit 0、4 passed。その後flagを除去した。
- 最終局所検証: 同commandで5 passed、`cargo test --quiet` exit 0、`cargo fmt --check` exit 0、`cargo clippy --all-targets -- -D warnings` exit 0。
- 独立した標準検証: `pwsh -NoProfile -File tests/run_compact.ps1` exit 0。Rust 581、snapshot 56、arith 544、gcc/clang E2EはO0/O2各56、C23各1、contract 1。
- ログ: `target/test-logs/20260912T133618661Z-cf03c4bfaf0543f5a6506f9dec75831d/`。
- kiro-verify-completion: TASK VERIFIED。現行差分の4ソースファイル、局所テスト、独立標準検証、未解決指摘なしを照合した。C生成とtarget認定はこの判定に含まれない。

## Task 2

- 実装者: implement_task2。レビュー: review_task2、APPROVED。親が指摘したrunnerの固定`.exe` suffixを既存のplatform判定へ修正後、修正を要する指摘なし。
- RED: `cargo test float_literals_ -- --nocapture`、flag OFFでexit 1、新2件が旧描画とhex出現数で失敗。ONで2 passed、flag除去後も成功。
- 独立検証: `tests/run_compact.ps1` exit 0、Rust 584、snapshot 57、既存arith/E2E/C23/contract成功。`cargo fmt --check`、Clippyもexit 0。
- 標準検証ログ: `target/test-logs/20260912T134535175Z-438a0da9fb494666b8b909ce66685783/`。
- `tests/float/run_literals.ps1`はgcc/clang × O0/O2の全4構成でexit 0。生成Cyan関数の戻り値をharnessで観測し、直接丸めbits、negative zeroのsignbit、最小subnormal、f64の2.6を確認した。
- kiro-verify-completion: TASK VERIFIED。現行コードの生成Cの実測、独立標準検証、未解決指摘なしを照合した。全target認定と四則演算helperは後続工程である。

## Task 3

- 実装者: implement_task3。独立レビュー: review_task3、APPROVED。修正を要する指摘なし。
- RED: `cargo test float_helpers -- --nocapture`、flag OFFでexit 1、helper定義期待1に対して実測0、raw nested式で失敗。ONで新2件成功、flag除去後も成功。
- 最終実装者検証: Rust 586、整形、all-targets Clippy、snapshot 58、arith 544、新E2Eのgcc/clang × O0/O2が成功。
- 独立標準検証: `tests/run_compact.ps1` exit 0。Rust 586、snapshot 58、arith 544、gcc/clang O0/O2各58、C23各1、contract 1。
- ログ: `target/test-logs/20260912T135313677Z-fdcf1442d4b34671ba661021bc83d943/`。
- kiro-verify-completion: TASK VERIFIED。現在のhelperの保存・読出し、使用組だけの割当、nested接続、未解決指摘なしと標準検証を照合。除算と完全なruntime数値認定は後続工程。

## Task 4

- 実装者: implement_task4。独立レビュー: review_task4_fresh、APPROVED。修正を要する指摘なし。
- RED: `cargo test float_division -- --nocapture`、一時flag OFFでexit 1、3 failed。ONで成功し、flag除去後も成功。
- 独立局所検証: `cargo test float_division` exit 0、3 passed。整形とall-targets Clippyもexit 0。
- 独立標準検証: `tests/run_compact.ps1` exit 0。Rust 591、snapshot 62、arith 544、gcc/clang O0/O2各62、C23各1、contract 1。
- ログ: `target/test-logs/20260912T140344545Z-5c4f16064ef548ef9621baf99bc0e8f7/`。
- kiro-verify-completion: TASK VERIFIED。現行差分、整数とfloatの位置順temp、左から右の単一評価、typed ±zero guard、shared trap、独立実行結果と未解決指摘なしを照合した。完全な数値oracleと停止trace認定はTask 7/8で行う。

## Task 5

- 実装者: implement_task5。独立レビュー: review_task5_fresh、APPROVED。修正を要する指摘なし。
- RED: `cargo test parentheses_top_comparison_condition_has_one_syntax_pair -- --nocapture` exit 1、旧`if ((1 < 2))`で失敗。意味を保存する描画refactorとして標準RED→GREENを実行した。
- 独立局所検証: `cargo test parentheses_ -- --nocapture` exit 0、7 passed。整形とall-targets Clippyもexit 0。
- warning検証: `tests/parentheses/run_parentheses.ps1` exit 0。型合法311ケース、bool全8入力、値と固定trace `LRLR`がgcc/clang × C99/C11/C17/C23 × O0/O2の全16構成で成功。ログ: `target/test-logs/parentheses-20260912T142011999Z-28700/`。
- 独立標準検証: `tests/run_compact.ps1` exit 0。Rust 596、snapshot 63、arith 544、gcc/clang O0/O2各63、C23各1、contract 1。ログ: `target/test-logs/20260912T142025329Z-ea943e216500428782a435ceffdb4ff2/`。
- FYI: 既存の全配列代入は不適法Cのbrace代入を生成する。今回の専用initializer接続では受理を拡張せず、従来入力でのpanicを増やさないことを確認した。
- kiro-verify-completion: TASK VERIFIED。現行差分、全再帰callsite移行、実lowered form、comma文脈保護、grouping、prefix token、条件括弧、独立実行値とwarning、未解決の修正指摘なしを照合した。

## Task 6

- 実装者: implement_task6。独立レビュー: review_task6_fresh、APPROVED。修正を要する指摘なし。
- RED: `cargo test unit_calls_and_fields_need_no_unit_typedef` exit 1、一時flag OFFで`typedef void Unit;`が残る実出力に対して失敗。ONで成功し、その後flagを除去した。
- 独立局所検証: 同test exit 0、整形とall-targets Clippy exit 0。新Unit fixtureはgcc/clang × C99/C23 × O0/O2の8構成で成功。
- 独立標準検証: `tests/run_compact.ps1` exit 0。Rust 598、snapshot 64、arith 544、gcc/clang O0/O2各64、C23各1、contract 1。ログ: `target/test-logs/20260912T142832670Z-8708a3d4670e4820ae383f05e2b3cce9/`。
- 既存63 snapshotは各1行のUnit typedef削除のみ。残るtypedefのsource/aliasとPreludeTypeは双方向で一致し、Unitの組込み予約、void keyword、field Unit受理と専用診断を確認した。
- kiro-verify-completion: TASK VERIFIED。現行差分の予約分類・prelude・診断境界、独立実行結果、未解決指摘なしを照合した。

## Task 7

- 実装者: implement_task7。独立レビュー: review_task7_fresh、APPROVED。修正を要する指摘なし。
- RED: fixture欠損で数値runnerがexit 1。oracle境界testはguard追加前に空CSVをexit 0として受け入れて失敗し、追加後はempty/duplicate/missing/malformedを各exit 1で拒否した。
- 独立数値検証: gcc/clang × C99/C11/C17/C23 × O0/O2の全16構成で各345件成功（T5 31、T6 84、T7 230）。CSV SHA-256は`ed57806f2480d10f0548eb259471a09284a06291bc23bbf4eabf244d429efd75`。
- 独立FMA校正: gcc/clangの別構成でoriginalはconstant/runtime両幅とも正zero。volatile結果保存だけを外したraw runtimeはf32 `a8800000`、f64 `b970000000000000`へ分岐した。raw constantは正zeroを補助観測として記録した。ログ: `numeric-gcc-c11-O2-20260912T144735371Z-26952`、`numeric-clang-c11-O2-20260912T144744499Z-24292`。
- 親の故障注入検証: 実際の生成関数にFTZ/DAZ設定を子process限定で注入し、gcc/clang × O0/O2 × 両幅のsubnormal入力・結果16観測すべてがzeroとなり固定oracleから外れることを確認。ログ: `target/test-logs/float/parent-ftz-20260912T144101606Z-21048/`。
- 独立標準検証: `tests/run_compact.ps1` exit 0、Rust 598、snapshot 64、arith 544、gcc/clang O0/O2各64、C23各1、contract 1。整形とall-targets Clippyもexit 0。ログ: `target/test-logs/20260912T144804332Z-1dc62189425646dda4054a053befb148/`。
- kiro-verify-completion: TASK VERIFIED。現行6ファイル、個別Q-FORMAT観測、runtime入力境界、固定oracle、陰性対照、独立実行結果と未解決指摘なしを照合した。完全recordとrelease検査はTask 9/10で行う。

## Task 8

- 実装者: implement_task8。独立レビュー: review_task6_fresh、APPROVED。新規threadの上限により既存レビュアーを再利用した。Task 8の実装には関与せず、Task 6の結果を根拠にせず現行ファイルを再検証した。追加fresh reviewerの作成も上限で拒否され、実行していない。
- RED: fixture欠損時にrunnerがexit 1。親のレビューで未使用のvolatile trace bufferを削除し、flush済みstderrの実測へ一本化した。その修正前の32構成は最終証拠に数えない。
- 独立停止検証: 現行6ファイルでgcc/clang × C99/C11/C17/C23 × O0/O2 × debug/releaseの32構成を再実行。各38固定oracle・114子process、計3,648子processが成功。最終ログ: `target/test-logs/float/stop-clang-c23-O2-release-20260912T151334246Z-27708/`。
- test trap、元のabortを使うhosted trace、未改変の生成関数とtrapを使うproductionの3経路を分離。固定traceで左一度→右一度→検査→商→戻りを確認し、nested停止、短絡、loop、±zeroと丸めzero、特殊な分子を検証した。debug/releaseの生成Cは一致した。
- 独立陰性対照: Guard/Order/Termination/Fixture/Oracleの5変異を拒否しexit 0。ログ: `target/test-logs/float/stop-negative-20260912T151350369Z-16220/`。通常ケースにtimeoutは無く、故障注入のtimeoutは拒否の検出だけに用いた。
- 独立回帰検証: gcc/clang C11 O2で数値各345件成功。標準検証exit 0、Rust 598、snapshot 64、arith 544、gcc/clang O0/O2各64、C23各1、contract 1。整形・all-targets Clippyもexit 0。標準ログ: `target/test-logs/20260912T151456452Z-d1c53b269fde4cd2ab94ee3c9ed5ac8a/`。
- kiro-verify-completion: TASK VERIFIED。現行差分、coverage欠落範囲を含む直接ソース確認、実測trace、独立した終了結果、profile一致、共有harnessの回帰、design hash不変、未解決指摘なしを照合した。`a.out`と未承認shift草案は変更・コミット対象外。

## 中間統合レビュー（Task 1–8）

- review_task4_freshが`8040dad..b1d4014`のproduction差分を独立監査し、APPROVED。FloatTypingからValidatedProgram、CNames、codegenまでの接続、演算ごとのvolatile保存・読出し、除算順序、式文脈、Unitの予約境界に修正指摘なし。
- 静的ソース監査はSPOT_CHECKED。重いテストを並列実行しないため、この監査では標準テストを再実行していない。Task 9/10のrecord生成・release検査は対象外であり、feature全体のGOではない。
- 過剰設計レビューも指摘なし。新しい依存crate、IR、target/profile分岐、汎用描画層は追加していない。最終統合レビューではTask 9/10も含めて再判定する。

## Task 9

- 実装者: implement_task8をTask 9専用に再利用。独立レビュー: review_task6_freshを再利用し、最終APPROVED。初回は標準検証・ソース照合の未完了でREJECTEDとなり、残りの検証を続行して解消した。コードの修正指摘はなく、Task 6/8の結果を現行証拠に流用していない。
- RED: 実装前の`tests/float/test_records.ps1`が`Task9 qualification runner missing`でexit 1。
- 現行の凍結資産で`tests/float/run_float.ps1`がexit 0。候補`target/test-logs/float/candidate-20260912T153714761Z-24952/`は通常16構成と独立FMA校正2構成がqualified。通常各493、校正各363、計8,614件の実process測定を記録した。中断・古い候補は成功件数に含めない。
- 独立`test_records.ps1 -InspectComplete`はexit 0。全18record・成果物byte hash・固定oracle・校正の関連付けを検査し、実NoCalibration runnerは通常493測定が成功しても各cellをunverifiedとしてexit 1にした。起動不能、timeout、予期しない終了、期待nonzero、bits/trace不一致、設定hashのmap順序と引数順序、旧候補保存も検証した。ログ: `target/test-logs/float/record-tests-20260912T154945725Z-21768/`。
- 独立標準検証はexit 0。Rust 598、snapshot 64、arith 544、gcc/clang O0/O2各64、C23各1、contract 1。整形・all-targets Clippyもexit 0。標準ログ: `target/test-logs/20260912T155103954Z-d2d9d32804774690b458485387d06f3f/`。
- 親も現行9ファイル、coverage欠落範囲、全18record、実標準ログを確認した。候補のCyan source hashは現行の`50ca62a5d22009cde03abf8764f59275af8a82c6b2993396dd06b7f1a999e92e`と一致。必須6sections、全compile/link引数、影響環境、ABI/FE/CPU/実PE imports、自己完結したsource・fixture・生成物・log・校正を保持する。
- C runtime識別はWindows PEで観測し、他OSはunverified。release生成Cの完全一致を別実行と記録せず、raw constantは補助観測に限定した。掲載record・release判断・標準検証への接続は本工程の対象外。
- kiro-verify-completion: TASK VERIFIED。現行の成功候補、失敗境界、独立レビューと回帰結果、source/input安定性、未解決の修正指摘なしを照合した。

## Task 10

- 実装者: implement_task8を再利用。独立primary: review_task6_fresh（Task 10の実装には関与せず）、最終APPROVED。全体の第2レビュー: review_task4_fresh、49/49要件でAPPROVED。thread上限のため既存threadを再利用し、以前のtask結果を現行の標準検証へ代用していない。
- RED: reader不在時の`tests/float/test_release.ps1`が`Task10 release record reader missing`でexit 1。
- 修正した受入境界: ABI観測keyの数字を落とすregex、欠損したresult.reason、booleanのschema版を拒否する判定を修正。さらに補助測定の期待終了をnonzeroへ変えて実終了7を成功に見せる穴を、固定zeroと同時改変の陰性testで塞いだ。停止のtest/hosted/productionは固定CSVが個別のzero/nonzeroを決める。raw constant校正は両幅の補助観測の存在を要求し、融合値は強制しない。
- 修正前の標準検証はactual exit 1、Started=true、timeoutなし、758,205ms。旧10stepとfloat 18/18は成功したが、test_releaseの日本語出力がUTF-8ではなく、strict captureがbyte 8Dで失敗した。この全体FAILを成功証拠に数えない。test_releaseにUTF-8出力設定を加え、収集側のstrict判定を保持した。
- 修正後の独立標準検証: `tests/run_compact.ps1` exit 0、全12step成功。Rust 598、snapshot 64、arith 544、gcc/clang O0/O2 E2E各64、C23各1、contract 1、float 18、float-release 26。整形・locked all-targets Clippy・locked buildもexit 0。ログ: `target/test-logs/20260912T162522775Z-02893ff159764d0686b56b24057eb38f/`。
- 独立fresh候補: `target/test-logs/float/candidate-20260912T162721155Z-22552/`。通常16構成と別校正2構成、計8,614実process測定がqualified。親も全18recordの現行source hash、20検証入力、Started/timeout/startError/期待終了を直接確認しbad 0。
- 独立`test_records.ps1 -InspectComplete -CandidateDirectory <上記候補>`はexit 0。現行hash・分類・失敗保存境界を検査した。ログ: `target/test-logs/float/record-tests-20260912T163758391Z-1500/`。
- 受入検査26/26は、隔離した完全16recordを実Release入口で受け入れ、欠損・失敗・timeout・空・15組・部分JSON・重複・古いsource・oracle/成果物/log/校正改変・期待nonzero偽装を拒否。現行cyancからC出力、gcc/clangによるbuildと実行もexit 0。独立ログ: `target/test-logs/float/release-tests-20260912T163451249Z-31684/`。
- `-Release`は検査のみ。掲載済みrecordの作成・更新、release判断は行っていない。標準検証の候補はtarget内に限定した。旧candidateの失敗や修正前のFAILも保持する。
- kiro-verify-completion: TASK VERIFIED。現行7実装ファイルと欠落coverage範囲、独立した最終実行結果、CLI liveness、失敗境界、design hash不変、未解決指摘なしを照合した。全体の判定と保証の境界は[implementation-validation.md](implementation-validation.md)へ記録する。
