# Research Log: repr-c-structs

## Discovery

既存機能の拡張なので軽量の調査とした（2026-11-05）。コード調査は読み取り専用のsubagent（kiro-researcher、sonnet）が行い、主要な事実を担当agentが直接の実行で確かめた。

## Findings

- 通常structは宣言順の`typedef struct N { ... } N;`として出力され、struct定義はprototypeより前に出る（`src/codegen.rs` generate_struct）。通常関数のstruct仮引数・戻り値はすでに値渡しである。
- struct名は`is_remapped(FileScope)`に該当すると`cytlus_`付きへ改名される（実測: `struct FILE` → `cytlus_FILE`）。field名は`errno`・`_x`も字面のまま、C keywordの`int`は拒否される。ユーザーが書いた`cytlus_P`も字面のまま出力され、導入名は全source名の占有集合で避ける。
- `creserved`のheader macro規則は前置する4 header（stdint・stdio・stdbool・stdlib）だけを持つ。errno.h・limits.h・complex.h等のmacroと、大文字・数字が続く予約接頭辞（`E`・`SIG`・`LC_`・`FE_`・`PRI`・`SCN`）は表現されていない（`CharClass`のdocが意図的と明記）。
- `collect_globals`はstructを先に索引へ入れ、同名の関数の側を拒否する。structは索引に残る。
- `validate_fixed_name`はexport/externの固定名を関数とだけ比較し、structとは比較しない。
- `validate_abi_type`は`Int`・`Bool`・`Unknown`（戻り値では`Unit`）だけを受理する。
- 空の通常struct `struct E {}`は`typedef struct E { } E;`として出力される（C99–C17では構文違反）。
- 標準の`run_compact.ps1`はc11のgcc/clang×O0/O2でE2E caseを実行し、全16構成のE2E入口はない（exportは個別の実行記録で16構成を確認した）。

## Design Decisions

- **macro表を`creserved`へ入れない**: 全名前に適用される表へ加えると、通常の名前の受理・改名が変わる（要件5.3・5.4に反する）。repr(C)の名前だけが参照する別moduleとする。
- **CNames・codegenを変えない**: 検証で「改名対象でない」ことを保証すれば、既存の割当てが字面を保つ。repr(C)専用の出力分岐を作らない。
- **属性解析の共通化**: `#[export]`専用の関数を、属性列を読んでから対象で判定する1つの入口へ置き換える。混在・重複の診断を1か所で決めるため。汎用の属性framework（任意の属性名・引数の表現）は作らない。
- **ABI診断文の変更**: repr(C) structを受理するようになると既存の文言が誤りになるため変更する。位置と件数は変えない。要件5.3にこの例外を明記した（要件のpost-review変更）。
- **function-like macroを除外**: 直後に`(`がなければ展開されないので、member宣言とfield参照を壊さない。要件3.2・3.3を「object-like macro」へ絞った（設計レビューの指摘による要件のpost-review変更）。
- **16構成の実行入口を追加する**: exportの前例は一時的な実行記録だったため、再実行できる`tests/repr_c/run_matrix.ps1`を置く。

## Risks

- 標準macro名の表の網羅性。一次資料の節番号で追跡し、正例・負例のtestで固定する。漏れはC側でのcompile errorとして現れ、Cytlus側の誤った受理にとどまる（実行時の不正にはならない）。
- 構造体の値渡しのABI差は、target ABIが同じなら同じになるという前提に立つ。16構成の往復とlayout計測で確かめるが、他のtargetは保証しない。
