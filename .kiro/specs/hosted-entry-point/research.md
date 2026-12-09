# hosted-entry-pointの調査と設計判断

## Summary

- Feature: hosted-entry-point。既存コンパイラの拡張としてlight discoveryを実施した。
- 調査対象版: `30254aa30bcfdad7e98954d389ba3b5b4abd41e4`。プロダクトコードは公開main `4afe3f5273c423cea2320e55651f42321edf42e5` と同じで、差はこのfeatureの要件文書4ファイル。
- 現在の要件の仮承認版: SHA-256 `813cb02ad8a78f016876f6172edfc2bccfc092501ba72b3c096f6b41f66fcafc`。4節13項を独立レビューがPASSとし、利用者の名前衝突方針を反映した。設計の正式承認を意味しない。
- 主な発見: CNamesがroot mainを固定し、解決済み戻り型をそのままCへ出すため、通常関数とC startupが同一化されている。deferを含む通常本体を分ければ、Cytlus呼び出しの型と一回実行を保てる。

## 設計ゲートの結果

旧要件版 `1560b615` では、末尾にlimits.hをincludeするだけでは予約識別子の適合性を保証できなかったため、設計の確定を保留した。利用者が16ビットCでも正確な終了値を優先し、名前の衝突時だけ診断する方針を選択した。独立PASS・仮承認済みの新版 `813cb02a` の4.1・4.2によって、この境界を具体化した。

新版の設計案は、hosted i32起動にだけlimits.hを追加する。既存KeepSetで保持されるexport/extern固定名のうち、C99から共通する標準macro名はCytlusの宣言名spanで診断し、C23等の条件付き名は対象Cのdefined条件で#errorにする。改名可能な内部名は専用の名前写像で安全化し、全体予約集合は変えない。末尾include案は採用しない。

設計時のHEADは `3e5558aef9a807ca4fe2635cd3e31d4b2e8940e1`。前回調査基点30254aaからsrc・testsに差がないことを `git diff 30254aa HEAD --stat -- src tests` で確認した。以前のコーパス・通常本体の証拠はこの同一範囲で再利用する。

ローカルのdesign-review-gateでは13要件すべてのtraceability、境界4節、具体ファイル、componentとfileの対応を確認した。既存低水準APIの互換、固定名の保持集合、条件付きC診断、安全な位置直列化、16bit SDKがない場合の証拠範囲も設計へ反映した。design.mdの生成は設計承認や実装完了を意味せず、独立設計レビューは別に行う。

## Research Log

### 手順と索引の証拠範囲

`kiro-spec-design` と、そのdesign-principles、design-discovery-light、design-synthesis、design-review-gateを使用した。文章にはwriting、検証計画にはsoftware-test、構造調査にはcodebase-memoryの指針を用いた。既存の型・検証済み境界・名前レジストリを再利用し、起動部だけを拡張する。

MCPのindex_statusでHのcheckoutを確認した。projectは `C-Users-local-user-Documents-GitFiles-newlang_to_C-target-wt-hosted-entry-point`、世代は `2026-11-28T03:03:59Z`。search_graphでcompile_program、compile_with_profile、validate_for_compilation、generate_function、function_c_nameを特定し、compile_programのoutbound depth 1を10件すべて確認した。validate_for_compilationのexact snippetを確認した。

coverageでsrc/lib.rs、main.rs、codegen.rs、cnames.rs、validated.rs、ast.rs、semantic.rs、reachability.rs、creserved.rs、cmacros.rs、types.rs、semantic/generic_types/functions.rsとsnapshot runnerを確認した。metadata_changedだったため該当の実ソースを読んで補完した。不存在の `src/semantic/generic_functions.rs` は実パス `src/semantic/generic_types/functions.rs` に訂正した。targetは索引対象外。fixtureのcoverageはnot_tracked、scopeでは0件なので、コーパス全体の件数と生成結果はファイル列挙とCLI実測を根拠とした。索引のgapなしを網羅性の証明に使っていない。

### API、署名、診断位置

Sources: `src/lib.rs:62-148`、`src/main.rs:78-115`、`src/validated.rs:404-470`、`src/ast.rs:158-190`、`src/types.rs:45-58`。

- compileはhostedのcompile_with_profileへ委譲する。importありはcompile_programへ委譲し、CLIは常にcompile_programを使う。
- どちらのcompile経路もvalidate_for_compilationの後で生成する。そこでprofile固有の計画を構築すれば、既存意味解析の診断を覆わず公開エラー型を維持できる。
- ParameterのnameとTypeSyntaxにspanがあるため、新しいParser位置フィールドなしで引数のある箇所を示せる。戻り型のTypeSyntaxにもspanがある。
- compile_programは統合spanをProgramFailureのSourceMapに束縛し、CLIがrender_inで表示する。起動署名の独自ファイル名やline計算は不要。

### 通常本体、defer、到達可能性

Sources: `src/codegen.rs:735-885`、`src/reachability.rs:19-43`。

format_signatureは宣言型を使う。generate_returnはdeferがある場合に宣言型のreturn localへ値をcaptureしてからdeferを出す。起動時の変換はこの関数から戻った後へ置けばよく、return式やdeferを別に描画する必要がない。

KeepSetはrootの通常関数とexport関数を既に保持する。起動部は検証済みFunctionIdを直接呼ぶだけなので、ASTへの疑似関数挿入やreachabilityの新rootは不要。

親の別checkoutから受け取った証拠はHを基準に `../` で示す。これらはGit管理外であり、別cloneには含まれない。

親が提供した別調査 `../entry-caller-baseline-3b4lir3v/results.json` は公開版における通常呼び出しの基準。旧Cの起動名のみを試験用に退避し、Cytlusのexport関数からmainを呼ぶ16条件で、Unitのtrace `3 1 2 4` と戻り値77、i32の同traceと戻り値65536を観測した。両profile × GCC/Clang × C99/O0・C23/O2。新wrapperの実装試験ではなく、維持すべき通常本体の挙動である。

### 既存の宣言・名前規則

Sources: `src/semantic.rs:307-319`、`src/semantic/generic_types/functions.rs:83-89`、`src/cnames.rs:181-215, 1534-1555, 1819-1846`、`src/cmacros.rs:264-303, 767-774`、`src/semantic.rs:2248,2366`。

- non-rootのmainとexport mainは既存の位置付き診断を持つ。generic mainは最初の型parameterを指す既存診断を持つ。
- CNamesの単一入力とmodule入力の割当経路をともに確認した。module経路はroot mainを局所名のために改名しない。
- NameRegistryはsource識別子、prelude、可搬な有効文字数と既存割当を追跡する。新名は既存割当の末尾で確保し、root mainの占有は解放しない。本体はstaticにして別翻訳単位のsymbolとの衝突を避ける。
- cmacrosはlimits.h名も持つが、利用箇所はrepr(C)型・fieldの検査であり、通常関数やexportへの一律拒否を意味しない。親の実測 `../entry-identifiers-lg5ccowi/export.cyt` と `export.c` ではINT_MAXは既に拒否される一方、export名CHAR_BITは受理される。新しいheaderの追加とmacro展開の回避だけでは、その全宣言の標準適合性は証明できない。

### 新しい名前境界の実測

親がH内に保存した `target/entry-design/header-profiles/profiles.json` はGCC/ClangのC99・C11・C17・C23でのmacro定義を記録する。CHAR_BIT等は全laneにあり、LONG_WIDTH等のC23名はdialectによって異なる。BOOL_MAXの定義も処理系差があるため、Rust実行ホストで得た値を全targetへ固定しない。

同ディレクトリの `conditional.c` と `conditional.json` は#lineで `consumer/library.cyt` の7行を示し、LONG_WIDTHのdefined時だけ#errorにする試作。GCC/Clang × C99・C11・C17の6条件はCビルドexit 0、実行結果29。C23の両処理系は#errorと元の7行でCビルドexit 1だった。Cytlus実装の検証ではなく、対象環境限定guardの成立を示す。設計では同じ方針を#errorの宣言元columnと安全なsource_name直列化まで拡張する。

`target/entry-design/name-retention/retention.json` は7形 × 2profileで、rootの未呼出extern CHAR_BITが残ること、未到達moduleのexternが除かれること、未呼出module exportが残ることを確認した。呼び出しの有無ではなく、生成器の保持関数・canonical extern集合そのものを検査対象にする。Unitやlibraryで固定名が残る場合も、新しい起動用検査は適用しない。

cmacrosのlimits.h既存行はC99共通19名とC23追加15名を持つ。内容を全体予約集合へ追加せず、同じ行へ起動計画専用のavailability accessorを設ける設計とした。内部名は全対応規格のunionで安全化し、固定名は共通名のCytlus診断と条件付き名のC guardに分ける。

### 基点の生成Cコーパス

基点のコンパイラと両プロファイルの生成Cを `target/entry-design/baseline-30254aa30bcf/` に保存した。保存した実行ファイル（SHA-256 `75484335cf19103836bd1fc1b0fc41653297babe122902aeb321dae45ba01981`）で124入力を再変換し、248件すべてで `corpus.json` の標準出力ハッシュ、標準エラー、終了値との一致を確認した。

Command: `cargo build --locked`、exit 0。続いて `python target/entry-design/measure.py`、exit 0。完全な各条件の結果は同ディレクトリの `corpus.json`。

| 対象 | 件数 / 結果 |
|---|---|
| E2E入力 | 124 |
| hosted / freestandingの変換 | 124 / 124、全件exit 0 |
| hosted snapshot比較 | 124 / 124一致 |
| hostedのi32 main | 115 |
| hostedのmain定義なし | 9 |

両profileの変換stdout hashとstderr、hostedの既存snapshotとの末尾空白正規化比較を保存した。これは現行版の観測であり、設計案の実装結果ではない。

小規模試作 `target/entry-design/prototype.py` は既存Cのmainをstaticな本体へ手変換し、i32結果を一回captureするwrapperを付けた。代表5入力をGCC/Clang × C99/C23 × O2で20件コンパイルし、最終結果は20件すべてexit 0。結果は `prototype.json`。GCCは最初MSYS DLL探索のPATH不足で10件がstderr空・exit 1になった。同じ入力とflagsでPATHにucrt64/binとusr/binを追加すると成功した。試作は手変換なので、名前割当・API接続や実装全体の保証には使わない。

### 狭いintと終了値

`target/entry-investigation/target-integers.json` はClangの実targetの定義。x86-64ではint32、MSP430/AVRではint16かつ32ビット符号付き型はlong intだった。

親の独立試作 `../entry-int-probe-nzcgmmdk/results.json` は11境界値 × C99/C23 × 3 targetsの66条件で、範囲内は値を返し、範囲外は試験用失敗値73を返すIRを観測した。上下限を別の前処理条件で選ぶ方式を確認し、チェック除去・境界まで拒否する比較は計24不一致で検出した。実機実行やCytlus生成器統合の証明とは区別する。

N1256の6.2.6.2は符号付きと符号なしのvalue bitsをM<=Nと規定する。UINT_MAXを1bitずらすだけでINT_MAXと見なす案や、sizeofでint幅を決める案は採用しない。範囲外値をintへ先にcastしてroundtripする案も、実装定義の変換を先に起こすため採用しない。

### 後継specの固定oracle

Hには無名関数の未統合specがない。親の別系列 `6dead1c` の調査 `../closure-declaration-controls-2sgo_75m/entry-signatures-79sxg12_/compat-main-shapes.json` は、固定互換636条件の成功hosted283例にi32 main183例とmainなし100例を記録している。

この母集団をHの124例へ足したり、過去の承認記録を変更したりしない。統合時には183例のhosted生成形に起動部由来の差が生じうる。旧oracleは保持し、起動変更に対応する新しい比較証拠で説明する。freestanding・library・通常本体の意味論に差を認める根拠にはしない。

## Architecture Pattern Evaluation

| Option | Strengths | Risks / Limitations | Decision |
|---|---|---|---|
| C mainへ通常本体を直接置き戻り型だけintへ変える | 生成の差は小さい | 直接呼び出しのUnit/i32、狭いint、deferの値保存を巻き込む | 不採用 |
| hosted起動関数と型付き通常本体を分ける | 呼び出し・deferを既存処理へ委ね、変換を一箇所へ限定できる | 既存i32 mainの生成形も変わる | 新しい名前境界を含めて設計案として選択 |
| target幅でCytlus型や署名を変える | 特定ABIでは直接生成できる | RustホストとC targetを同一視し、通常呼び出しを壊す | 不採用 |

## Design Decisions

### 通常関数の同一性を保つ

一般化する対象は起動時の結果変換だけ。bodyのFunctionIdとCytlus署名をそのまま保ち、startupは別のC関数とする。新しいAST関数、global状態、deferの独自loweringは不要。標準Cの起動規則を使い、新しいruntime libraryは導入せず、整数限界はhosted i32専用のlimits.hで得る。今回の名前衝突規則を合わせて設計案とする。

### 出力互換を例外の箇所で測る

設計原稿ではhosted i32 mainを含む出力のbyte不変を約束しない。main名・リンケージ・対応call・startup以外の差を検出し、libraryとfreestandingは完全一致を求める。生成Cの期待値だけからruntime oracleを導かない。

## Risks & Mitigations

- 既存の低水準CodeGenerator呼び出し契約を破る危険がある。profile検証済み計画を渡す追加経路を使い、既存constructorのSelfをResultへ変えない。
- 新headerの予約識別子への影響は、要件4.1・4.2で保持される固定名だけの診断と内部改名に限定する。Unit・library・未保持extern・freestanding・旧低水準APIへの波及は対照試験で検出する。
- 同幅intの環境だけで狭いintの不具合を隠す危険がある。実targetのIRと独立境界値、失敗値の差し替えを用いる。SDKがなければ独立の最小header shimを使った起動部のIR検証とし、生成C全体の実SDK build・実機実行は未確認として区別する。
- source_nameの制御文字、引用符、逆斜線、C99 trigraphがdirectiveを壊す危険がある。位置表示を1物理行へ安全に直列化し、実Cコンパイラで負例を検証する。
- target以下の証拠はGit管理外。実装検証では再現コマンドと必要なfixtureを正式なtestsへ置き、承認対象の文書に観測と未実施を分けて残す。

## References

- [WG14 N1256](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1256.pdf): 5.1.2.1、5.1.2.2.1–3、6.2.6.2、7.1.3、7.18、7.20。hosted/freestanding、整数表現、予約識別子、終了値。
- [WG14 N3096](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3096.pdf): 5.1.2.2.1–3。C23でもintの起動関数を用いる。
- [要件](requirements.md)、[仮承認の範囲](workflow-delegation.md)、[公開版の再現](brief.md)。
- [tech steering](../../steering/tech.md)、[structure steering](../../steering/structure.md)、[roadmap](../../steering/roadmap.md)。
