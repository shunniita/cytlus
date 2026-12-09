# c-target-fidelity 最終実装検証

2026-09-13。実装基準commitは`e36c5bc`。全10taskを完了し、独立レビュー後の修正と再検証を終えた。

## Validation Report

- DECISION: GO（承認された実装・統合検証の範囲）
- MECHANICAL_RESULTS:
  - Tests: PASS。`pwsh -NoProfile -File tests/run_compact.ps1` exit 0、全12step成功。
  - Record inspection: PASS。fresh候補への`test_records.ps1 -InspectComplete -CandidateDirectory <候補>` exit 0。
  - Static checks: PASS。`cargo fmt --check`、`cargo clippy --all-targets --locked -- -D warnings`、`cargo build --locked` exit 0。PowerShell parserと差分のwhitespace検査も成功。
  - TBD/TODO grep: CLEAN。実装範囲に新規placeholderなし。
  - Secrets grep: CLEAN。新規の具体的なsecretなし。
  - Smoke boot: PASS。現行`cyanc.exe`がCyanをCへ変換し、gccとclangがそれぞれbuild・実行してexit 0。
- INTEGRATION:
  - Cross-task contracts: PASS。FloatTypingのliteral bits・FloatPlanをSemanticModelが保持し、ValidatedProgramの参照API、CNamesの割当、FloatCEmitterと式描画へ渡す。検証済みplanの欠損を補完しない。
  - Shared state consistency: PASS。qualification writerとreaderは設定・校正関連hashの正本を共有する。実測と固定oracleを照合し、保存された成功labelだけでは受け入れない。
  - Boundary audit: CLEAN。compilerは認定recordを読まず、認定runnerだけが外部C compilerを実行する。掲載recordは読み取り専用。予約名・整数演算・既存停止入口の意味を変更していない。
- COVERAGE:
  - Requirements mapped: 6/6 sections、49/49 criteria。下表に原番号で対応を示す。
  - Coverage gaps: 実装・契約検査の欠落なし。1.6のrelease認定・公開という条件は今回発火していない。
- DESIGN:
  - Architecture drift: なし。小さいFloatEmission/FloatPlan、型付きhex literal、typed volatile helper、Divのcomma lowering、CExprForm/context、manifest、独立TargetQualificationを採用した。
  - Dependency direction: 既存のsemantic → validated → names/codegenを保持。codegenから意味解析・名前割当を呼び直さない。
  - File Structure Plan vs actual: 指定compiler 9ファイルと既存test入口を変更。record・数値・停止・literal・release検査は`tests/float/`内の補助ファイルへ分割した。lexer/parser/AST/numeric、既存runtime/arithmetic、新crate、CI変更なし。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A（今回の新規欠陥なし）
- BLOCKED_TASKS: なし
- REMEDIATION: なし
- RELEASE_STATUS: NOT_READY。掲載済み認定recordは作成・公開しておらず、release認定は行っていない。このGOはrelease認定を意味しない。

## 最終実測の証拠

標準検証のログは`target/test-logs/20260912T162522775Z-02893ff159764d0686b56b24057eb38f/`。

| step | 成功数 | 失敗・skip |
|---|---:|---|
| Rust | 598 | 0 |
| snapshot | 64 | 0 |
| arith | 544 | 0 |
| gcc/clang E2E O0/O2 | 各64 | 0 |
| gcc/clang C23 E2E | 各1 | 0 |
| output contract | 1 | 0 |
| float candidate | 18 | 0 |
| float release boundary | 26 | 0 |

fresh候補は`target/test-logs/float/candidate-20260912T162721155Z-22552/`。gcc/clang × C99/C11/C17/C23 × O0/O2の通常16構成は各493測定、独立FMA校正2構成は各363測定、計8,614実process測定がqualified。親も全18recordのsource identityと起動・timeout・期待終了、現行20検証入力を直接読みbad 0を確認した。

認定対象のRust/Cargo source hashは`50ca62a5d22009cde03abf8764f59275af8a82c6b2993396dd06b7f1a999e92e`。sourceはCRLFだけをLFへ揃えてhash化し、成果物とlogはbyte単位で検査する。commit名は観測情報であり、sourceや検証入力の一致に代わる条件にはしない。

完全候補の追加検査ログは`target/test-logs/float/record-tests-20260912T163758391Z-1500/`。独立release境界・CLI smokeのログは`target/test-logs/float/release-tests-20260912T163451249Z-31684/`。実Release入口の16/16成功、空の掲載directoryでNOT_READY、20の陰性検査、cyanc→gcc/clang実行までを確認した。これらはtarget内の隔離コピーであり、掲載directoryへ書き込んでいない。

必須環境は実測したWindows x86-64/LLP64。ABIにはCHAR_BIT=8、int/long/pointer=4/4/8と_WIN32/_WIN64/__LP64__、FE_TONEARESTを保存し、C runtimeは実PE importsから観測した。他OS、未測定のcompiler・設定・実行環境を認定済みとは扱わない。

## 要件の対応表

以下の証拠記号は上記の最終実測を指す。Nは通常16構成の345固定numeric oracle、Sは38停止oracleのtest/hosted/未改変productionの3経路、Lはliteral固定bits/sign、Pは311型合法な括弧ケースと値・LRLR trace・指定warning、UはUnit生成・snapshot・実行、Rはrecord readerと26受入境界検査、Fは598 Rust tests。

| 原番号 | 実装の正本・検査 | 証拠 |
|---|---|---|
| 1.1 | FloatEmission F32/F64、emit_float、形式の個別観測 | F、N、Q-FORMAT |
| 1.2 | 幅の意味を型側で固定。compilerにFPU・target認定入力の分岐なし | F、source監査。未測定soft-float targetの認定は主張しない |
| 1.3 | identity/compiler/build/runtime/evidence/result、全引数・影響環境・ABI/FE/CRT・実測 | 18候補record、R |
| 1.4 | unverified/nonconforming、未起動・timeout・失敗・欠損の拒否 | R、独立record inspection |
| 1.5 | 型解決後のliteral bitsとFloatPlan。targetへ型を合わせない | F、L、source監査 |
| 1.6 | gcc/clang × 4規格 × 2最適化の各slotを1件以上要求、欠損・重複を拒否 | 16通常record、R。release公開は未実施 |
| 1.7 | source-only compile→validate→generate入口を保持 | F、N、CLI smoke |
| 1.8 | original constant/runtime両経路と、別FMA校正のraw runtime融合bits | N、校正2構成、R |
| 2.1 | 正規化した元字面から解決幅へ直接parse | Fのdirect-rounding tests、L |
| 2.2 | 最近接の直前・直後case | F、L |
| 2.3 | midpoint偶数丸めcase | F、L |
| 2.4 | f32へ直接parse、f64再丸めを経由しない | 固定witness 3f800001、F、L |
| 2.5 | bitsから型付きhexを決定的に生成 | F、L、snapshot 57 |
| 2.6 | unary/call/return/assign/struct/array/indexのliteral使用位置を型付きに保持 | Fの全使用位置test、L |
| 3.1 | 演算ごとのtyped volatile結果保存・読出し | Nの四則midpoint・nested cases |
| 3.2 | 外側演算に丸めた値を渡す。contraction/内部精度oracle | NのT5、校正2構成 |
| 3.3 | signed zero表現を保持 | NのT6、L |
| 3.4 | 正負zeroを数値比較で等しい値とする | Nのzero比較6種 |
| 3.5 | process入力からのsubnormal入力・結果を個別に保持 | NのT6、FTZ/DAZ陰性検証 |
| 3.6 | half-minimumなどの最近接・偶数とsigned zero | NのT6 |
| 3.7 | 四則のzero符号 | NのT6/T7 |
| 3.8 | finite overflowを符号付きinfへ丸める | Nのoverflow直前・tie・以後 |
| 3.9 | inf/zeroのinvalid四則はNaN | Nのinvalid add/sub/mul/div |
| 3.10 | zero除算以外のNaN伝播 | NのNaN左/右、Sのnonzero NaN |
| 3.11 | NaNを含むeq/lt/le/gt/geはfalse | NのNaN比較 |
| 3.12 | NaNを含むneはtrue | NのNaN比較 |
| 3.13 | unary minusのfinite/inf/zero/NaN | Nのunary、T7-nan-unary-32/64 |
| 3.14 | valid inf四則と有限値/infのzero符号 | Nのinf add/sub/mul/div |
| 3.15 | finite/±inf/同符号infの比較 | Nの比較6種 |
| 4.1 | 左temp代入をcommaで先行させる | SのLRGQPC trace |
| 4.2 | operandは到達ごとに1回 | Sのsuccess/loop trace |
| 4.3 | 左のnested停止後に右へ進まない | Sのleft-nested BGT |
| 4.4 | 右のnested停止後に外側guard・商・後続へ進まない | Sのright-nested LBGT |
| 4.5 | typed denominator guardが商より先 | Sのguard/商trace |
| 4.6 | ±zero denominatorから共有trapへ接続 | Sの±zero/rounded-zero |
| 4.7 | 型検査済み定数zero除算を診断せず生成 | F、Sの定数±zero/rounded-zero |
| 4.8 | finite/NaN/±inf分子よりzero denominator停止を優先 | Sの両幅16特殊分子・zero組 |
| 4.9 | nonzero denominatorの結果を丸める | Nのdivision、Sのnonzero特殊値 |
| 4.10 | 既存trap_entry、未改変production、復帰・後続を許さない | Sの3経路、停止入口置換probe |
| 4.11 | hosted childの実起動と正常から区別できる実終了 | S、R。timeout/CPU時間推定を成功にしない |
| 4.12 | profile依存分岐なし、debug/release生成Cの完全一致 | 16通常recordの等価観測、Task 8の32構成実行 |
| 5.1 | CExprForm/contextでpriority/grouping/grammarを保存 | F、P |
| 5.2 | 必要な構文・結合・warning括弧だけを生成 | F、Pの全16warning検査 |
| 5.3 | condition全体の構文括弧は1組 | F、snapshot 63、P |
| 5.4 | lowered commaの文脈保護とinitializer専用生成 | F、Pの値・副作用・LRLR |
| 6.1 | manifestのUnit typedefだけを削除 | F、U、snapshot 64 |
| 6.2 | Unit戻り値はvoidへ変換 | F、U |
| 6.3 | Unit組込み予約・return/call/type診断を維持 | F、U |
| 6.4 | 残るtypedef/PreludeTypeの双方向一致、field Unitとvoid予約を保持 | F、U、既存63 snapshotの各1行削除 |

Task 7のFTZ/DAZ陰性検証は実生成関数へ子process限定で設定を注入し、gcc/clang × O0/O2 × 両幅のsubnormal入力・結果16観測すべてが固定oracleから外れた。ログは`target/test-logs/float/parent-ftz-20260912T144101606Z-21048/`。丸めモードの子process故障注入も、子のexit 0だけで成功にせずFE_DOWNWARDとNearestの不一致を拒否した。ログは`target/test-logs/float/parent-rounding-mode-20260912T153344149Z-6436/`。

## 敵対的レビューと修正の収束

primary review_task6_freshは最終版の標準検証・record inspection・static checksを自分で実行し、Task 10をAPPROVED。第2レビューreview_task4_freshは現行source・生成/reader境界と最終logを直接確認し、feature全体49/49でAPPROVED。第2レビュアーのmodel識別子は不明として記録する。

設定された3モデルによる新規fanoutは実行していない。thread上限のため非実装者の既存threadを再利用した。Lunaの外部CLI実行はautomatic approval reviewがrepository情報の外部送信について拒否し、processは起動していない。別CLI等で迂回せず、nativeの独立レビューと主担当の判断で検証を完了した。3モデルの合意やLunaの結果は主張しない。

userが別途依頼したClaude Codeの読み取り専用レビューは[claude-implementation-review.md](claude-implementation-review.md)。対象は`8040dad..8ff47cc`のTask 1〜9だけで、Task 10の判定には代用しない。共有targetを使わないisolated buildと追加probeでliteral・plan・括弧・丸め・nested/短絡/loopを攻撃し、範囲内の実装修正指摘はなかった。

採用した修正は、ABI key regex、reason/schema必須判定、補助測定nonzero偽装、raw constant補助観測の存在、UTF-8 capture契約。最終26境界検査と全12stepの再実行で解消した。将来の入力を仮定した汎用型guard、署名、DB、公開lock、index、依存追加は導入しなかった。

## F1の保証範囲

Claudeの`boom() + spin()`反例は、gccがspinを先に評価して除算へ到達せず、clangはboomへ到達して停止するという観測である。既存整数演算とfloat Divは左tempのcommaで順序を固定するが、float add/sub/mulにはその順序を新設しない。これはrequirementsの明示的Out of scopeとdesignのDiv-only temp方針に一致する。

**Requirement 4の停止保証は、対象の除算のoperand評価へ到達し、zero denominatorによって停止する実行経路に適用する。** 加減乗算の別operandが先に無限ループへ入る経路を、新たな左→右評価で除算へ到達させる保証は含めない。ケース62は親演算子が除算である場合の順序検査であり、全演算子への順序保証ではない。ここでは既存の承認範囲を説明し、requirements/designの意味や実装を変更していない。

WindowsのWER等でchildが終了しない場合、CPU時間が増えないことだけをabort成功の証明にしない。認定recordではStarted=true、timeout/startErrorなし、期待する実終了状態と固定oracleが必要。終了が観測できなければunverifiedとして非掲載にする。

## 残る範囲外の注意

- 既存の全配列代入が不適法C brace代入を生成する制約は、本feature以前の配列値の受理境界に属する。今回は診断・受理を拡張していない。将来array-parameter-semanticsが配列引数/returnの診断を外す際は、initializer専用経路とArrayLiteralの到達条件を再検証する。
- literalの符号は現在unary ASTが所有する。将来の畳み込みで符号付きbitsをliteral表へ記録する場合はFloatTyping/FloatCEmitter境界を再検証する。
- 未採用のclang `-Wcomma`、別compiler版・flag・ABI・runtime・丸め/subnormal環境は別構成として再検証する。今回の候補をそのまま流用しない。
- 認定証拠の掲載と本機能を提供するreleaseの認定はmaintainerの別工程。今回は実装・レビュー・検証を完了し、掲載済みdirectoryは変更していない。
