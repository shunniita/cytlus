# 浮動小数の意味を既存のsemantic-to-codegen境界で保存する

## Summary

- 対象: `c-target-fidelity`。2026-09-12承認のrequirementsに対するgap分析と設計調査。
- 調査区分: 既存コンパイラの拡張。既存の型推論・名前管理を調べ、Cの中間丸めについて一次資料と小さな実行実験で補った。
- 元の10進字面、厳密な値域検査、型推論、名前registry、停止入口は再利用できる。追加が必要なのは丸め済みfloat値と演算計画、Cの丸め境界、括弧の文脈、target認定工程である。
- 設計ではRust標準ライブラリによる直接丸めと標準Cの型付き`volatile`保存を採る。独自の10進丸め器、新crate、soft-float backendは導入しない。
- 設計実験は生成方式の実現可能性を示す。実装済みのCyanから生成した新方式のCでも、releaseのtarget認定でもない。

## 現在の状態と調査証拠

基点はcommit `67d344b`と作業ツリーの承認済みrequirementsである。要件・brief・承認記録・steeringには依頼前の変更がある。これらを保ち、design承認、tasks生成、実装へは進めない。
`codegen-modularization/spec.json`は`validated`で、生成helperは`codegen/arithmetic.rs`、`casts.rs`、`runtime.rs`へ分割済みだった。

### MCP接続

登録はenabled。通常ユーザー環境のCLIで`CBM daemon is active or starting but could not accept this client within 30000 ms`を再現した。
コマンドラインが`--cbm-daemon-internal`のPID 26988だけを確認して停止し、`list_projects`と`index_status`の成功を確認した。
projectは`C-Users-shuny-Documents-GitFiles-newlang_to_C`、状態は`ready`、5,464 nodes・13,880 edges。
全体再索引も`indexed`となり、partial・skipは0だった。

一方、coverageのgenerationは`2026-09-10T16:55:41Z`、recorded_atは`2026-09-11T15:27:19Z`のまま、主要ソースの`metadata_changed`が残った。
構造検索は32件、`has_more=false`。`generate_expression`のsnippetは現ソースと一致したが、両方向traceは実際のRust呼出しを十分に返さなかった。
したがって証拠tierはVerifyとし、下表の主張は直接ソースと呼出し箇所の確認で補った。再索引成功を索引の完全性と同一視しない。
このセッションにMCP tool handleは無い。以降の調査は復旧したCLI経由で行った。

### Requirement-to-Asset Map

| 要件 | 既存資産・現ソース | ギャップ |
|---|---|---|
| 1.1–1.8 | `types.rs:62`のFloatWidth、`codegen.rs:93`のf32/f64型名、`tests/e2e/run_e2e.ps1`のcompiler・std・opt引数 | Missing: 形式・実行環境・全設定・証拠を記録する認定工程。既存E2Eは認定manifestを作らない |
| 2.1–2.4 | `lexer.rs:239`、`parser.rs:548`、`ast.rs:125`の原字面。`numeric.rs:120`のsplit_float_suffix。`typing.rs:640`のfloat_literal_exceeds | Missing: 型確定後の直接丸めと保存。`value: f64`をf32へcastする方式では二重丸めが残る |
| 2.5–2.6 | `typing.rs:181`のrecord_float、`:404`と`:521`の確定経路、`validated.rs`の非公開構築境界 | Missing: 型付きbitsのside table。`codegen.rs:457`は両型を同じf64 debug表現で出す |
| 3.1–3.15 | `typing.rs:144`のPendingFloat、`:301`のmerge_pending、`:1039`と`:1117`のtype_infix | Missing: 保留式と確定式の両方にfloat演算計画。raw C演算は中間丸めを保証しない。Constraint: NaNの具体bitsは契約外 |
| 4.1–4.12 | `codegen.rs:476`の整数用comma/temp/helper、`codegen/runtime.rs:8`のtrap_entry、`cnames.rs:92`のCNames::build | Missing: float除算planとtemp、zero guard、floatだけの入力でのtrap出力。既存の整数zero定数診断をfloatへ拡張しない |
| 5.1–5.4 | `codegen.rs:452`のgenerate_expression、`:362`のif、`:423`のwhile。`parser.rs:713`の優先順位 | Missing: C構文と警告に応じる描画文脈。infixを常時括弧で囲むため条件が二重になる |
| 6.1–6.4 | `creserved.rs:1521`のTYPEDEFS、`:542`のprelude予約、`:1656`の双方向一致テスト、`codegen/tests.rs`のprelude一致 | Missing: Unitの組込み予約根拠と生成typedefの分離。出力フィルタだけで消す案は正本を壊す |

`SemanticModel`、`BodyOutputs`、`analyze_bodies`は`src/semantic.rs:254,1057,1070`にある。`semantic/mod.rs`は存在しない。
意味解析の値・演算計画のproducerから`ValidatedProgram`までを一体で更新する必要がある。
負のリテラルは`typing.rs:580`と`:891`で単項minus列を剥がすため、literal tokenのSpanを使う設計が必要になる。
`Unit`は宣言位置では既存の固有診断で拒否されるが、field名としては受理される。`semantic.rs:399,973,4228`を境界証拠とする。

### アプローチ比較

| 案 | 変更範囲 | 利点 | 制約・リスク |
|---|---|---|---|
| A: 現在の関数へ追加 | typingとcodegenへ直接追加 | ファイル数が少ない。既存side tableと停止入口を再利用できる | 純粋なfloat描画と式の文脈処理がcodegen本体へ集中する |
| B: 新しいIRと数値backend | すべての式を新IRへlowering | 全式の値・順序を一括表現できる | 非対象の式と整数経路を広く移す。新IRを必要とする既存要件は無い |
| C: 既存境界を拡張し純粋なfloat生成だけ分離 | 型層の小さなplan、既存side table、`codegen/floats.rs`、既存描画文脈、認定runner | 型の正本を維持し、C固有の浮動小数描画を既存helper分割に合わせられる | 保留型推論、名前収集、生成、検証を同じ契約で接続する必要がある |
| 現状維持 | 変更なし | 作業量0 | 承認済み2.6と3・4を満たせない。実行反例がある |

gap分析としてはCを設計段階の有力候補とする。規模はL、リスクはHigh。
厳密なfloat値とC最適化の境界を扱い、16構成の検証、既存snapshot全56件の更新も必要になるためである。これは見積もりであり日程の確約ではない。

設計へ持ち越したResearch Neededは、Rustの直接丸め契約、標準Cでのcontraction抑制、広い内部精度による二重丸め、条件括弧の警告、target証拠の公開方法だった。
前3件は次節で調査した。後2件は設計の描画規則と受入runnerへ具体化する。

---

## Research Log

### 直接丸めを標準ライブラリへ任せる

Rustの`FromStr`は最も近い表現可能値を返し、基本演算と同じ丸め規則を適用する。f32の基本演算規則は最近接・偶数丸めである。
元字面から`parse::<f32>()`または`parse::<f64>()`を呼ぶ。suffixは既存関数で分離しunderscoreを除く。
リテラルの数学的値と最大有限値の比較は、これより前に既存の`float_literal_exceeds`で行う。
資料: [Rust f32 FromStr](https://doc.rust-lang.org/std/primitive.f32.html#impl-FromStr-for-f32)、[Rust f64 FromStr](https://doc.rust-lang.org/std/primitive.f64.html#impl-FromStr-for-f64)、[Rust dec2flt実装](https://doc.rust-lang.org/src/core/num/imp/dec2flt/mod.rs.html)。

Rust 1.98.0の実験では`1.0000000596046448`の直接f32変換が`3f800001`、f64経由が`3f800000`になった。
厳密な中点`1.000000059604644775390625`は`3f800000`。`2.6`は`40266666`だった。
この差は独自変換器を作る根拠ではなく、元字面を捨てない根拠である。

### Cリテラルと演算の丸め境界

丸め済みbitsから値を正確に表す16進浮動小数定数を出す。f32には`f`を付ける。
2の冪のradixでの16進定数の丸めとsuffix型は[C99 TC3 N1256 §6.4.4.2](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf)を根拠とする。

四則演算は型ごとの小さなhelperで1演算ずつ行い、結果を型付き`volatile`自動変数へ保存して次の文で読み戻す。
代入式の値をそのまま返す形では読み戻しにならない。[GCC Volatiles](https://gcc.gnu.org/onlinedocs/gcc/Volatiles.html)もこの違いを説明している。
sourceの変数やhelper引数を一律にvolatile化する方式は採らない。

`volatile`は広い形式で一度丸めた値を正しい直接丸めへ戻す機能ではない。
初期認定では`FLT_EVAL_METHOD == 0`とbinary32/binary64の形式条件を要求し、IEEE算術・zero・subnormal・NaNを値で検証する。
これは外部target構成の適合条件であり、Cyan CLIのC出力拒否条件へ持ち込まない。
資料: [C11 N1570 §5.2.4.2.2、§6.7.3、Annex F](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)、[Clang浮動小数設定](https://clang.llvm.org/docs/UsersManual.html#controlling-floating-point-behavior)、[GCC最適化設定](https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html)。

### 設計実験

Windows上のgcc 16.2.0、clang 22.1.8、target `x86_64-w64-windows-gnu`で検証した。
実験用ソースとrunnerは`design-probes/`に保存する。出力は`target/c-target-fidelity-design/`へ置く。

```powershell
pwsh -NoProfile -File .kiro/specs/c-target-fidelity/design-probes/run-probes.ps1
```

全16構成でcompile・constant経路・optimizerが見通せないprocess入力を使うruntime経路がexit 0。
通常行列の設定は`-std=<c99|c11|c17|c23> -<O0|O2> -Wall -Wextra -Werror -Wparentheses`、clangには`-Wparentheses-equality`も加えた。この設定だけではFMA contractionが起きず、volatile保存を除いた版も通るため、通常行列の成功をcontraction抑止の証拠にはしない。

oracle校正としてgcc/clang各1構成を`-std=c11 -O2 -mfma -ffp-contract=fast`で実行した。volatile helperはexit 0、volatile保存だけを除いた陰性対照は融合結果を観測してexit 11となった。これらの拡張flagはtestを失敗可能にするためだけに使い、生成方式や通常16構成の必須flagにはしない。

| 観測 | 独立oracle | 結果 |
|---|---|---|
| f32の積と加算の間の丸め | `(1+2^-23)*(1-2^-23)-1`を演算ごとに丸めると正zero、融合なら`-2^-46` | constant/runtimeとも`00000000` |
| f64の同境界 | `(1+2^-52)*(1-2^-52)-1`は正zero、融合なら`-2^-104` | constant/runtimeとも`0000000000000000` |
| f64の内部二重丸め | `0x1.0000000000001p0 + 0x1.ffep-54`を直接丸めると`3ff0000000000001` | 同値 |
| subnormal | process入力の最小normal×0.5、最小subnormal×1、最小subnormal×-0.5を固定bitsで比較 | 16構成で成功 |
| 特殊値 | process入力からoverflowの無限大、無限大の差のNaN、NaN伝播・単項minus・比較、有限値÷無限大の負zero | 16構成で成功 |
| contraction感度 | 同じruntime fixtureをvolatile helperと保存なし陰性対照へ入力 | gcc/clangともhelper exit 0、陰性対照exit 11 |
| FTZ/DAZ感度 | x64のtest専用constructorでFTZ+DAZを有効化し、同じruntime fixtureをO0/O2で実行 | gcc/clangともO0/O2でexit 12。不適合環境をO2でも拒否 |
| literal入力形 | underscoreと`f32`/`f64` suffixを含む元字面を既存規則と同形に正規化して直接丸め | f32直接`3f800001`、f64経由`3f800000` |

期待値はtarget上の別の浮動小数式で計算していない。binary32/64の表現間隔から固定した整数bitsを比較する。
runtime入力は`strtof`/`strtod`で実行時に読み、contractionだけでなくzero、subnormal、最大有限値、無限大、NaNの全観測へ渡す。定数が見える経路は補助証拠として別に評価する。
これは候補helperの実験であり、生成C全体、zero除算の副作用順序、警告集合の網羅、release認定は未検証である。

現行Cyanの`let a: f32 = 2.6; if a < 2.6 { return 1; } return 0;`はC出力成功後、gcc C11 O2でexit 1となった。2.6の契約で期待するexit 0とのギャップを実測した。

### 基準状態の標準検証

`pwsh -NoProfile -File tests/run_compact.ps1`はexit 0。
Rust 576、snapshot 56、arithmetic 544、gcc/clang E2EのO0/O2各56、C23名前安全各1、output contract 1がすべて成功した。
ログは`target/test-logs/20260911T154703753Z-e6db3e6c64b548dd946a5b3eaf1577d7/`。
これらは既存実装の基準状態であり、未実装のfloat要件を満たす証拠には使わない。

## Design Decisions

| ID | 設計判断 | 採らなかった案と理由 | 再検証条件 |
|---|---|---|---|
| D1 | 型確定時にFloatEmissionのbitsとFloatPlanを記録する | codegenで再推論、f64からのcast、全式IRの新設は不要 | 型推論、suffix、AST Spanの意味変更 |
| D2 | C99 hex定数と型別volatile結果helper | decimal再丸め、単なる文分割、compiler拡張は根拠が弱いか制約外 | C compiler、評価形式、最適化設定変更 |
| D3 | 除算だけ既存のcomma/temp/trapを拡張する | 全四則へ左から右の評価規則を追加しない | profile、停止入口、C interop追加 |
| D4 | 描画済みのC式の形と使用文脈から括弧を決める | 生成文字列の外括弧を削る後処理は構文と副作用を壊し得る | 演算子・lowering追加 |
| D5 | TYPEDEFSからUnitを除き予約由来を分離する | 出力フィルタはmanifestと不一致になる | ヘッダ、予約名、Unit型契約の変更 |
| D6 | projectの認定runnerが実装済みCyanの生成Cを検証する | target databaseをcompilerへ組み込む必要はない | runner、oracle、runtime、link設定変更 |

判断の状態はすべてdesign提案である。人間によるdesign承認へ昇格していない。
共通化するのは同一形式・同一演算のC helperと既存の停止入口だけとする。
FloatEmissionとFloatPlanは値と演算という異なる責務を持つため、汎用numeric planへ統合しない。

## Risks & Mitigations

- `FLT_EVAL_METHOD`などの形式確認だけではIEEE演算を証明できない。生成Cのbit/classification、zero符号、評価trace、停止を認定条件へ含める。
- volatile結果は生成コードとメモリアクセスを増やす。今回の優先品質は承認済みの数値意味保存。削除・高速化は同じoracleを通る別変更として再評価する。
- 型推論の保留経路にplanが欠けると一部式だけraw Cへ漏れる。suffix・文脈・既定型・比較operand・単項minusの各経路を検証する。
- Unitの予約分類変更でfield名まで拒否すると互換性を壊す。既存scope別の受理・拒否と診断を比較する。
- 初期実験はWindowsの1環境だけ。Linux/macOSや別CPUを認定済みとは扱わない。release時は対応一覧へ載せる各構成そのものをrunnerで検証する。
