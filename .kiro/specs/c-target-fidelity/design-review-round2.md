# 第2回設計レビューは証拠と値経路の修正が必要

2026-09-12。`design-review.md`の第1回レビュー（REJECTED、A1未修正）に続く再検証である。
`kiro-review`、`code-review`、`ponytail-review`、`interrogate`の4観点を適用した。
総合判定は **REJECTED**。A1が未修正であることに加え、B1（contraction oracleに検出力が無い）、
B2（literal値経路の入力指定が実装できない）、B3（`-O2`で特殊値oracleが畳み込まれ不適合環境を通す）を修正対象とする。

B1とB3は同じ構造の欠陥である。どちらも「必須16構成のPASS」が、検証したい性質を測っていない。
設計の生成方式そのものを覆す反例は今回も出ていない。問題は方式ではなく、方式を守っていることを示せないoracleにある。

## Intent

承認済み49基準に従い、元の10進字面を型へ直接丸め、各演算後の丸め・特殊値・除算の評価順序と停止を
標準Cへ保存する。レビューはこの設計の実現可能性と検証可能性を対象とする。

対象は`design.md`、`research.md`、`design-probes/`、`spec.json`。requirementsと承認記録は入力として読み、変更していない。
review対象designのSHA-256は`E0CB0123783718DD824A368475742DD283CD6B374F3BF8D63F79D12D0C9AC777`で、
第1回レビュー時点から変化していない。A1に対する設計修正は行われていない。

## Act On

### B1: T5とQ-ROUNDのoracleは、volatile機構の有無を区別できない

- 重要度: Critical。`code-review`観点で検出し、`interrogate` Reviewer Bが決定的な陰性対照まで詰め、親reviewで再現した。
- 場所: `design-probes/run-probes.ps1:11`、`design.md:299`（Q-ROUND）、`:337`（T5 oracle）、`:378`。
  主張側は`design-review.md:77, 86`と`research.md:98-104`。
- 対象契約: 1.8、3.2。
- 問題: flag matrixが`-march`を渡さないため、16構成すべてがFMAを持たないbaselineを対象にしている。
  contractionは物理的に発生しえず、PASSはcontraction抑止について何の情報も持たない。
  決定的なのは陰性対照の結果である。probeから`volatile`だけを除いた変種も、同じ16構成で16/16成功する。
  つまり現在のoracleは、設計の中心機構が有るときと無いときを区別できない。
- 再現:
  - `volatile`除去版、設計と同一flags: gcc・clang各8構成すべて`constant=0 runtime=0`（差が出ない）。
  - `volatile`除去版に`-mfma`だけ追加: なお`runtime=0`。`-mfma`単独は弁別因子ではない。
  - `volatile`除去版に`-mfma -ffp-contract=fast`（およびgcc `-std=gnu11 -mfma`）: `runtime=11`で融合を観測。
  - 同flagsで`volatile`を保持（設計の機構）: `runtime=0`。機構は実際に効いている。
  - 親reviewの独立確認: `clang -std=c17 -O2 -march=x86-64-v3`は既定の`-ffp-contract=on`で生の式を融合し`a8800000`、
    volatile helper経由は`00000000`。同条件のgccはISO modeの既定が`-ffp-contract=off`のため融合しない。
  - `FP_FAST_FMAF`と`__FMA__`は16構成のいずれでも未定義。
- 影響: 機構自体は正しい。危険なのはoracleの検出力が無いことで、実装者がhelperを`return lhs + rhs;`へ縮めても
  T5とQ-ROUNDは通る。`design.md:378`の「計画oracle定義済み」は、失敗しえないtestを数えている。
  `run_float.ps1`が同じmatrixを継承すると、認定工程も同じ空振りになる。
- 副次点: `design.md:299`・`:337`の内部二重丸め反例`3ff0000000000001`は、算術としては正しく弁別的だが、
  probeでは`FLT_EVAL_METHOD == 0`のmacro gate（`rounding-probe.c:29-31`）を通過した後にしか到達しない。
  したがって機構ではなくmacroを検査している。`research.md:84`自身が「volatileは広い形式の丸めを戻さない」と認めている。
  また定数畳み込みは正しく丸めるため、constant経路は原理的に融合を観測できない。
  1.8が両経路を要求するのは正しいが、constant成功をcontraction証拠として数えてはならない。
- 必要な修正: releaseの必須行列は増やさない（D1の領域）。T5へ機構レベルの陰性対照を1件置く。
  生成helperのTUを`-O2 -mfma -ffp-contract=fast`（およびgcc `-std=gnu11 -mfma`）でcompile・実行して成功を要求し、
  `volatile`を除いた変種が同flagsで失敗することを`research.md`へ記録する。
  `research.md:98-100`の「contraction抑制flagやfast-mathは使用していない」は、
  「ISO modeかつFMA無しではcontractionが起きないため機構を試していない」へ書き直す。

### B2: `record_float`へ渡す入力の指定が実装できない

- 重要度: Critical。`interrogate`の4 reviewerすべてと親reviewが独立に検出した。合意度が最も高い指摘である。
- 場所: `design.md:227`。対象契約: 2.1–2.4。
- 問題: 「元字面を直接`parse::<f32/f64>()`へ渡し」とあるが、`Token.literal`は`src/token.rs:183`のとおり
  書かれたままの字面で、`_`区切りと`f32`/`f64` suffixを含む。Rustの浮動小数parseはどちらも受け付けない。
  `design.md:224`は内部不変条件違反をpanicと定めているため、literal通りに実装すると
  `let a: f32 = 1.5f32;`のような通常のソースでcompilerがpanicする。
- 具体的な経路: `src/semantic/typing.rs:509`が`token.literal`を複製し、`:517`で`float_literal_exceeds`へ渡す。
  `float_literal_exceeds`は`typing.rs:641-642`で`replace('_', "")`と`split_float_suffix`を自前で行う。
  `typing.rs:1888-1889`のtestは`"3.4e38f32"`と`"3.4_0e3_8"`が実入力であることを示している。
- 影響: 実装不能なのは指定であって方式ではない。正規化は同じ関数の2行隣にあり`split_float_suffix`は`pub(crate)`なので、
  到達可能である。`research.md:67`は「suffixは既存関数で分離しunderscoreを除く」と正しく書いており、
  `design.md`のArchitecture節だけがこの段を落としている。
- 必要な修正: `design.md:227`から「直接」を外し、`float_literal_exceeds`と同じ正規化を適用した桁列を
  parseへ渡すと明記する。`design-probes/literal-probe.rs`はsuffixも`_`も持たない字面しか解析していないため、
  実際の入力形をprobeへ加える。

### B3: `-O2`では特殊値oracleが定数畳み込みで答えられ、不適合環境がqualifiedになる

- 重要度: Critical。`interrogate` Reviewer Aが検出し、親reviewで再現した。
- 場所: `design.md:299`（Q-ROUND）、`:338-339`（T6、T7）、`:345-346`（constant/runtimeの二経路をT5にだけ規定）。
  `rounding-probe.c:25-28`と`:35-45`。
- 対象契約: 1.3、1.4、3.5、3.6。
- 問題: `design.md:345-346`はconstant経路とruntime経路の分離をT5にだけ課しており、
  T6・T7とQ-ROUNDのsubnormal・正負zero・無限大・NaNの各項目は無言のままである。
  probeでも`argv`が届くのはcontraction検査（`:25-28`→`:32-34`）だけで、`:35-45`は常にliteralを使う。
  `-O2`ではこれらがC compilerによって翻訳時に畳み込まれ、targetのFPUに一度も触れない。
  結果として、要件3.5・3.6に違反する実行環境でもoracleが成功を報告する。
- 再現: FTZ+DAZを有効にするconstructorを同じTUへlinkした場合。

  ```
  gcc -std=c11 -O0 rounding-probe.c ftz.c  ->  exit 12   (rounding-probe.c:36のsubnormal検査が実際に落ちる)
  gcc -std=c11 -O2 rounding-probe.c ftz.c  ->  exit 0    (畳み込みでPASS。FPUはsubnormalをzeroへ潰している)
  ```

- 影響: 必須16セルのうち8つが`-O2`である。要件1.4は失敗構成を掲載しないことを求めるが、
  半数のセルは不適合環境を検出できずqualifiedを与える。
- 併せて、Q-ROUNDの「丸め・subnormalモードを実行中に変更しない実行環境を記録する」には観測手段が無い。
  標準Cは`fegetround`を持つがFTZ/DAZ状態やtrap有効状態を公開せず、`design.md:41`はcompiler拡張への依存を禁じている。
  「記録する」が何を根拠にするかが未定義である。
- 同じ型の欠落が余分な精度の脚にもある。Q-FORMATの`FLT_EVAL_METHOD == 0` gateは、
  二重丸め反例が失敗しうる構成を先に弾くため、反例は棄却済み構成では到達せず、受理構成では畳み込まれる。
  `gcc -std=c11 -O2 -mfpmath=387`はexit 10（`rounding-probe.c:31`）で、`:35`へ到達しない。
- 必要な修正: T5のconstant/runtime規律をT6・T7とQ-ROUNDへ明示的に広げる。
  特殊値oracleごとに、C optimizerが見通せないruntime境界からoperandを入れる変種を必須にする。
  これはQ-ROUNDの「subnormalモード」に、記録不能な環境メモに代えて実際の観測を与えることにもなる。

## Consider

### C1: Q-FORMAT・Q-ROUNDの観測項目が、引用したprobeの実測より広い

`design.md:298`は`CHAR_BIT == 8`と「指数範囲」を観測項目に挙げるが、`rounding-probe.c`は
`<limits.h>`を含まず`CHAR_BIT`を見ておらず、指数は`FLT_MAX_EXP`/`DBL_MAX_EXP`だけで
`FLT_MIN_EXP`/`DBL_MIN_EXP`を見ていない。`design.md:299`は浮動小数例外trapが無効な環境を記録するとするが、
probeは`fetestexcept`系を呼んでいない。
probeは設計段階の実現可能性確認であって認定runnerではないため、これ自体は欠陥ではない。
ただし`design-review.md:77`の「確認」はprobeの実測範囲を超えているので、記述を実測へ合わせるか、
`run_float.ps1`が同じ差を継承しないよう項目を先に埋める。

なお`rounding-probe.c:31`は`#pragma STDC FENV_ACCESS ON`なしで`fegetround()`を呼んでいる。
実害は観測されていないが、標準C適合を主題とする証拠としては整理しておくとよい。

### C2: 丸めでzeroになる字面と停止契約の組合せがfixtureに無い

`float_literal_exceeds`は上限だけを見るため、`1e-50f32`のような字面は診断なく`+0.0f`へ丸まる。
その値を分母に置くと要件4.6の停止契約に入る。T3とT8はどちらもこの経路をfixtureとして名指ししていない。
利用者から見て最も意外な挙動なので、T8のzero分母fixtureへ「丸めでzeroになった字面」を1件加える。

### C3: 単項マイナスのNaN符号を観測する認定項目が無い

要件3.13は単項マイナスがNaNを保持することを求めるが、T7のoracleは「NaN具体bitsは比較しない」とし、
T6のGivenは正負zeroとsubnormalでNaNを含まない。Q-FORMAT・Q-ROUNDにも該当項目が無い。
CのunaryマイナスはNaNの符号反転を標準では保証しないため、観測点をT6かQ-ROUNDへ明示する。

### C4: 過剰設計として削れる設計判断（ponytail観点）

- `design.md:218-220` `float_operations()`は`float_operation_sites()`からSpanを落としただけで、
  helper集合はいずれにせよ重複除去が要る。削除して呼出し側で`map`する。
- `design.md:270` `CExprForm::Initializer`は括弧判断を持たない。値位置の可否は`design.md:286`のとおり
  ValidatedProgram側なので、`Atom`へ畳む。
- `design.md:241` helperの局所3名をCNames registryへ登録する必要がない。3行のstatic関数の
  引数とblock局所で、外から見えない。制約は互いとtrap入口との区別だけで、
  生成prefix不変条件（`src/cnames.rs:539`）と63文字有効長の両方を固定名で満たせる。
- `design.md:110` `qualified-targets.json`は`tests/float/qualification/`のディレクトリ一覧の写しである。
  ディレクトリを列挙すれば、`design.md:317`が挙げる重複hash・欠損record・hash不一致の失敗類型は消える。

## Noted

第1回レビューのA1は未修正のまま残る。今回の判定はA1を含み、B1・B2・B3を追加するものである。

B1・B3の陰性対照に要る`-ffp-contract=fast`、`-mfma`、`-std=gnu*`はgcc/clangの拡張である。
標準の`#pragma STDC FP_CONTRACT`はclangが解釈しgccは無視するため、可搬な代替にならない。
`design.md:41`は「実装差に依存する必須機構を追加しない」と定めるので、
この依存はtest専用であって生成Cの機構ではない、と修正時に明記する必要がある。
そう書かないと、remediationがこの制約と衝突する。

requirements.md、その`approved=true`、design.md、第1回レビューがすべて単一commit `36436cc`に入っている。
人間の承認記録自体は`.kiro/steering/roadmap.md:264-278`の日付入りゲートに残っているため、承認の不在ではない。
ただしgit履歴だけでは「designが承認済みrequirementsに対して書かれた」ことを、
「両者が同時に育った」ことと区別できない。今後のphaseはゲートごとにcommitを分けると監査しやすい。

repository rootに0バイトの`Unit`と`` void` ``が残っている。
原因は検索patternに含まれる`->`や`=>`をshellでquoteし損ねたことで、
`grep "Unit -> void"`のような呼び出しが`void`という名前のファイルを作る。
`` void` ``の末尾backtickはPowerShell側の同じ誤りである。
`.gitignore`は`/target`と`*.exe`しか除外しないため、`git add -A`で取り込まれる。
このレビュー中にも同じ原因で5件が生成されたので、そちらは削除済みである。
検索patternは常にquoteする。

## 攻撃したが成立しなかった角度

除算のcomma loweringに反例は見つからなかった。有用な陰性結果なので記録する。
現行cyancは設計が挙げる位置すべて、さらに配列initializer、compound literal field、call引数、
`while`条件、`&&`右辺、単項マイナスoperand、入れ子の分母でもfloat除算を受理する。
設計どおりの出力形（関数頭のtemp、`static inline`＋`volatile`結果＋除算前zero guard、hex `f`定数）を
手描きして16構成すべてで`-Wall -Wextra -Werror -Wparentheses(-equality)`を通し、警告0・値一致を確認した。
同じcomma形は既存snapshot（`tests/snapshot/expected/10_array.c:37`、`08_struct.c:54`、`15_logical_ops.c:43`）に
initializer・`return`・代入の各位置で既に出ている。`src/cnames.rs:146-166`のtemp割当は
関数ごとのSpan順で、float siteへそのまま拡張できる。
Cyanに file-scope の`let`が無い（`src/ast.rs:8-13`、`src/codegen.rs:245-268`はstructと関数しか出さない）ため、
除算がC定数式の文脈へ落ちる経路も存在しない。

`research.md:114`のギャップ主張も再現した。現行出力は`f32 a = 2.6;`／`if ((a < 2.6))`で、
`gcc -std=c11 -O2`はexit 1になる。

## Dismissed

### D2: 加減乗算のoperand評価順序が整数と非対称である

整数経路はcomma/tempで左から右を保証するのに対し、float加減乗算はhelper呼出しの引数となり、
Cでは引数評価順序が未規定である。ただし要件4の評価順序契約は除算だけを対象とし、
requirementsのOut of scopeが「浮動小数の加算、減算、乗算に左から右のoperand評価順序を新設すること」を
明示的に除外している。設計のNon-Goalsは承認範囲と一致しており、逸脱ではない。

### D3: 値域検査がIEEEより厳しい

`float_literal_exceeds`の上限は`(2^24-1)*2^104`、すなわち`f32::MAX`ちょうどである。
一方IEEEの最近接丸めがinfになる閾値は`2^128 - 2^103`なので、
`3.4028235e38`は`parse::<f32>()`では有限（`f32::MAX`）になるがCyanは診断する。
これはrequirementsのAdjacent expectationsが「丸めれば有限値になる場合も診断する」と明記した承認済みの選択である。
むしろこの厳しさが`design.md:243`の「NaN・無限大はliteral emitterの入力には存在しない」を成立させている。

## Mechanical Results

| 確認 | 結果と範囲 |
|---|---|
| 標準検証 | `pwsh -NoProfile -File tests/run_compact.ps1` exit 0。Rust576、snapshot56、arith544、gcc/clang O0/O2各56、C23各1、output contract1 |
| 標準検証ログ | `target/test-logs/20260911T163611386Z-d5e4bfc813a94c4d872d4e71b70041a1/` |
| 設計probe | `pwsh -NoProfile -File .kiro/specs/c-target-fidelity/design-probes/run-probes.ps1` exit 0。16構成PASS |
| probeログ | `target/c-target-fidelity-design/probes-8992/probe-results.txt` |
| design hash | `design.md`のSHA-256が第1回レビュー記録の値と一致。設計は未修正 |
| 境界 | commit 36436ccは`.kiro/`の外を変更していない。`src`・`tests`・`Cargo`への変更0 |
| placeholder | spec配下に`TBD`/`TODO`/`FIXME`/`HACK`/`XXX`なし |
| 要件coverage | requirementsの基準49件に対しtraceability 49行、Components表の被参照ID 49件が一致 |
| contraction再現 | `-march`なしでは生の式もhelperも`00000000`。`clang -O2 -march=x86-64-v3`で生`a8800000`／helper`00000000` |
| contraction陰性対照 | probeから`volatile`のみ除去した変種が同一16構成で16/16成功。`-mfma -ffp-contract=fast`でのみ`runtime=11`へ分岐 |
| 生成形のC適合 | `(temp = lhs, div(temp, rhs))`を配列initializer・compound literal field・while条件・式文へ置いた手書きCが、gcc/clang × c99/c23 × `-O2 -Wall -Wextra -Werror -Wparentheses(-equality)`で警告0・値一致 |
| 定数zero分母の現状 | `report_zero_divisor`（`src/semantic/typing.rs:1166`）は`eval_integer_const`だけを見るため、float `a / 0.0`は現在も受理される。要件4.7に対し設計側の削除作業の欠落は無い |
| FTZ/DAZ再現 | FTZ+DAZ有効host上で`gcc -std=c11 -O0`はexit 12（subnormal検査が落ちる）、`-O2`はexit 0（畳み込みでPASS） |

標準testの成功は現コンパイラの基準状態である。新方式のCyan production実装、生成Cに対する全契約、release認定は未実施。

## Reviewers

第1回と同じ対象へ、A1とD1を除外したうえで4モデルを独立に走らせた。

| Reviewer | モデル | 主な所見 |
|---|---|---|
| A | opus | B3を単独検出。B1を陰性対照込みで確認。除算loweringの陰性結果を実測 |
| B | fable | B1の陰性対照（volatile除去版が同一16構成で全通過）を確定。B2 |
| C | sonnet | B2を`typing.rs:509/517`とtestまで遡って確定。C1 |
| D | haiku | B1、B2、C1を独立に確認 |

合意度はB2が4/4で最も高く、B1が3/4（およびcode-review観点）、C1が2/4、B3は1/4だが親reviewで再現済みである。
4モデルとも、削除可能な過剰設計は指摘しなかった。C4はponytail観点の単独所見である。

## Review Verdict

- VERDICT: REJECTED
- TASK: `c-target-fidelity`の設計資料の再レビュー。実装taskの承認ではない。
- FINDINGS: Critical 3件（B1、B2、B3）、Consider 4件。第1回のA1は未修正のまま継続。
- REMEDIATION: 優先順は B3 → B1 → B2 → A1。
  B3とB1はTesting Strategy全体の検出力に関わるため、T5・T6・T7・Q-ROUNDを同時に直す。
  B2は`design.md:227`の1文。A1は第1回の指摘のまま。
- next_phase: design修正と再レビュー。人間によるdesign承認、tasks生成、実装、releaseは未実施。
- `spec.json`はrequirements承認済み、design生成済み・未承認、tasks未生成、`ready_for_implementation=false`を維持する。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 第2回敵対的レビューを実施し、本書へ記録した。`design.md`、`spec.json`、`src`は変更していない。
- EVIDENCE: `tests/run_compact.ps1` exit 0。`run-probes.ps1` exit 0（16/16、run-id `probes-8992`）。
  `design.md`のSHA-256が第1回記録値と一致。`git status`は本書の追加のみ。
  B1・B3の反例と陰性対照、B2のparse失敗を親reviewで再実行して確認。
  `suiko lint --genre tech --reading-load` は`antithesis_repetition` 1件を検出し、修正後0件。
- GAPS: 本検証は「設計が承認可能」「本機能が完成した」という主張を含まない。A1・B1・B2・B3はいずれも未修正である。
  B3の修正方針は「T5の二経路規律をT6・T7・Q-ROUNDへ広げる」までで、具体的なfixture設計は未定である。
  実装後の生成Cに対するT1–T11、Windows以外の構成、release認定はいずれも未実施のままである。
- NOTES: 次はB3 → B1 → B2 → A1の順に設計を修正し、再レビューする。
