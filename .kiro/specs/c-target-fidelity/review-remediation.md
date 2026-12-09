# 再レビュー対応記録

2026-09-12。対象はrequirementsと関連steering。2026-09-12のrequirements承認を記録し、design、tasks、実装の承認や完了は記録しない。
ユーザー提示の第4回レビュー本文と`verdict-v4.md`までを照合した。

## 指摘と修正の対応

| 指摘 | 修正・判断 | 関連契約と検証対象 |
|---|---|---|
| A1: 未知targetで全変換を拒否 | R1.3・1.4の主体を外部release検証へ変更。R1.6で対応構成の空集合を禁止、R1.7で既存入力の受理を維持 | `checked-integer-arithmetic` R6.1。Cyan出力成功、Cビルド結果、対応認定を別々に観測する |
| A2: `f32`とリテラルの比較がdoubleへ昇格 | R2.6を算術以外の全使用位置へ拡張 | `let a: f32 = 2.6; if a < 2.6 { return 1; } return 0;`はexit 0。比較6種、引数、代入、戻り値も型付き値を保存する |
| A3: Unit削除と正本テストの衝突・便益不足 | R6.4は生成宣言と名前予約結果の保存に限定。manifest・予約分類・整合テストの更新を明示。Objectiveを不要宣言の削減へ訂正 | `src/codegen/tests.rs`のprelude一致と`src/creserved.rs`の双方向照合を更新対象に含める。`void`と`Unit`の既存拒否結果は維持する |
| A4: contraction禁止の主語 | R3.2を最終C実行結果の保証へ変更 | Cyanが融合しないだけでは不十分。命令選択にかかわらず中間丸めの有無を実行値で区別する |
| A5: リテラル上限と演算overflow | R2.1–2.3に既存値域検査を前提として明示 | CTCI R4.22を変更しない。リテラルと演算の非対称性は既存の契約として明記 |
| A6: 旧承認文言の上書き | 旧判断と`FLOAT-OVERFLOW-REVISION`を分離し、brief・tech・roadmapも再承認待ちへ同期 | 最大有限値を超えても有限値へ丸まる区間の結果変更を明示 |
| 単項否定・正常な無限大演算の欠落 | R3.13–3.15を追加 | `-(+0)`、`-(-0)`、`∞ + 1`、`2 / ∞`、無限大の比較を確認 |
| 括弧の警告設定・while漏れ | R5.2に警告集合を列挙、R5.3に`else if`と`while`を追加 | C構文の必須括弧は保持。括弧警告の検証は対応gcc/clang構成で行う |
| R5.1の「評価順序」→「grouping」 | 前回変更を明示的に記録 | 括弧が保存する構文上のまとまりと、R4およびR5.4が保存する実行順序を区別する |
| volatileとR5の衝突という指摘 | R5は括弧だけを制約すると明記 | 意味保存に必要な一時変数・標準C修飾子の採否は設計で実証する。最小括弧と最少命令数は同じ要件ではない |
| updated_atの日付 | UTC時刻を更新 | `2026-09-10T16:53:01Z`は日本時間2026-09-11。日付表記だけを理由に古いとは判定しない |
| v3 A1: FMA命令を伴わない意味上のcontraction | R1.8で定数伝播可能な非`volatile`変数と実行時operandによる値の弁別を必須化し、R3.2を各演算後の丸め結果へ固定 | `clang -std=c11 -O2`でFMA命令が0でも融合結果になり得る。命令数ではなく実行値をoracleにする |
| v3 A2: 存在しないRelease Validation | 「既存工程」という記述を撤回し、Cyan Projectがrepository内へ追加する受入工程としてR1.3・1.4・1.6を改訂 | C出力成功、外部C検証、対応一覧の公開を別々に観測する |
| v3 A3: `FLOAT-EDGE`承認の流用 | 演算ごとの丸め、contraction・余分な精度、演算結果のzero符号を`FLOAT-EVALUATION-FIDELITY`へ分離 | `boundary-review.md`、`brief.md`、`tech.md`、`roadmap.md`で再承認待ちとして同期する |
| v3 A4: 単項マイナス位置の`f32`昇格 | R2.6を列挙から全使用位置へ一般化 | `if (-a > -2.6)`はfalse。単項operandを含む式位置でbinary32値を保存する |
| v3 A5: zero除算実装が負のzero検証を破壊 | R3の受入証拠を生成CのC99 `signbit` harnessへ固定 | `1.0 / -0.0`を符号観測に使わず、R4の停止契約と独立させる |
| 残存境界: 定数zero除算・build profile | R4.7とR4.12を追加 | 定数zeroも診断せずruntime停止し、全profileでR4.1–R4.10を維持する |
| 残存境界: C99+・警告検証 | R1.6へC99/C11/C17/C23のgcc/clang行列を追加し、R5へ警告flagの明示追加を記載 | 通常構成に警告flagがあるとは仮定しない |
| v4 A1: R3.14・3.15の承認ゲート未所属 | 無限大の通常算術と比較を`FLOAT-EVALUATION-FIDELITY`へ追加し、`FLOAT-DIV`の旧承認範囲外と明記 | requirements 3.14と3.15の無限大比較部分を再承認時に明示する |
| v4 A2: briefのcontraction検証が実行時operandだけ | 定数伝播可能な非`volatile`変数と実行時operandの2系統、および独立した期待bit patternをbriefへ追加 | 同じtarget構成でコンパイルした別式を参照oracleにしない |
| v4 A3: techのNaN比較と符号規定の脱落 | NaN比較6種の結果と、payload・符号・具体bit patternの非保証を英文・和文へ復元 | `FLOAT-DIV`の承認済み範囲をsteering単体で確認できる |
| v4 Consider: R4.12の範囲理由 | R4末尾へcriteria 1–10だけを対象にする理由を追記 | hosted限定のcriterion 11とprofile共通規則を区別する |
| v4 Consider: R3.14の外部規格への委任 | 通常の無限大算術をCyanの結果として列挙 | 無効演算とzero除算を既存criteriaへ残し、正常系の期待値を直接判定できる |

## リテラルと演算の境界

`3.4028235e38`を`f32`として書くと既存CTCI R4.22により診断される。
数学的な値が最大有限値を超えるためであり、丸めれば有限値になることでは救済しない。
最大有限値の正確な字面`340282346638528859811704183484516925440.0`は受理し、
これに演算で微小量を足した結果は、承認済みのR3.8により最近接・偶数丸めで決まる。
リテラルの利便性のためにこの非対称性を解消するなら、CTCI R4.22と関連テストを
変更・再承認する別の判断が必要。本修正はその変更を含めない。

## 後続設計・実装で必要な反例検証

以下は後続のCyan→C検証仕様であり、その実行は未着手。対象構成ごとの手順・期待値・実測結果を残す。

| 対象 | 期待する観測 |
|---|---|
| `f32`の`2.6`比較 | 同じ型へ丸めた値同士の`==`はtrue、`<`はfalse。Cyan→C→実行で確認 |
| 長いリテラル`1.00000005960464477539062518` | binary32の1の次の値。f64経由の二重丸めを検出 |
| f32の`a=1+2^-13, b=1-2^-13, c=-1`による`a*b+c` | 定数伝播可能な非`volatile`変数と実行時に値を受け取る非`volatile` operandを別々に使い、個別丸めの`+0`と意味上の融合による`-2^-26`を値で区別。FMA命令数はoracleにしない |
| 負のzeroとsubnormal | 生成Cの専用harnessでC99 `signbit`と値を観測。zero除算や新しいCyan公開APIには依存しない |
| 演算overflow境界 | 最大有限値へ丸まる結果と無限大へ丸まる結果を別々に確認。承認済みR3.8を検証 |
| 既存入力とUnit | 56件の既存入力の受理と実行結果を維持し、意図したC出力差分だけをsnapshotへ反映 |
| contraction・余分な精度 | 各Cyan演算後の丸め結果と融合結果を実行値で区別し、対象loweringがgcc/clang、C99/C11/C17/C23、`-O0`/`-O2`で前者を保つことを確認 |

2026-09-11の追加確認で、旧例の`a=1+2^-12, b=1-2^-12`は積`1-2^-24`をbinary32で正確に表せるため、
個別丸めでも融合でも`-2^-24`になり、contractionを区別できないと判明した。
訂正した上表の値は、PowerShellで乗算後と加算後を明示的に`[single]`へ丸めた結果と
`.NET MathF.FusedMultiplyAdd`の結果を比較し、ビット列がそれぞれ`00000000`と`B2800000`になることを確認した。
これは検証例の期待値の確認であり、Cyanの生成Cやgcc/clangの適合確認ではない。

ユーザー提示のgcc/clang実測はレビュー証拠として受領したが、本修正で独立再実行はしていない。
`#error`はCビルドの失敗であり、先に終了するCyanの診断の代用にはしない。
単なる文分割によるcontraction防止を保証手段として採用しない。
[GCC公式の最適化設定](https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html)でも
contractionの設定は区別されている。具体的な既定値はcompiler版・言語設定を記録して確認する。
標準Cによるloweringの成立を設計段階で示せない場合は、未検証のまま実装へ進めず、
briefの制約変更案を具体的な根拠とともに提示する。

## 承認状態

2026-09-12の会話「おｋ．承認」により、`FLOAT-EVALUATION-FIDELITY`、`FLOAT-OVERFLOW-REVISION`、`FLOAT-QUALIFICATION`とrequirements全体を承認した。
既存のCTCI、checked-integer-arithmeticの承認やGOを変更しない。
design、tasks、実装は未承認である。
