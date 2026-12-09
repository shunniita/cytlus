# Requirements Document

## Project Description (Input)

Cyanで書いたプログラムをCへ変換して使う開発者が、浮動小数の型、リテラル、演算結果、
浮動小数除算の評価順序について、C処理系や最適化設定に左右されないCyanの意味を得られるようにする。
あわせて、式の意味を保ったまま生成Cの余分な括弧と未使用の`Unit`型定義を除く。

## Introduction

本書は4回の敵対的検証レビュー後、2026-09-12に承認されたrequirementsである。
旧承認との違いは[`review-remediation.md`](review-remediation.md)、追加承認事項は
[`boundary-review.md`](boundary-review.md)に記録する。

現在のコンパイラは、浮動小数リテラルを保持中の`f64`値からそのまま描画し、浮動小数演算を
Cの演算子へ直接変換している。このため、解決された型への丸め、ゼロ除算、除算の評価順序、負のzero、
subnormalなどの意味をCyan側で保証できない。本仕様は、`f32`と`f64`の意味および対応targetの
条件を定め、生成Cがその意味を保存することを要求する。本仕様でいうtarget構成は、C処理系、
C言語版、コンパイル設定、および実行環境の組み合わせを指す。
数値結果の保証は検証済みの対応target構成で生成Cをコンパイル・実行する場合に適用する。
CyanによるC出力の成功と、外部のCビルド・実行環境の適合確認は別の結果である。
本仕様で追加するtarget認定は、Cyan projectが対応target構成と検証証拠をrepository内へ公開する受入工程であり、
新しいCyan CLI機能や既存工程の存在を前提としない。

## Boundary Context

- **In scope**:
  - `f32`と`f64`の形式、既定の丸め、負のzero、subnormal、無限大、NaN、比較
  - 解決済みの型に従う浮動小数リテラルの丸めとC表現
  - 浮動小数除算のゼロ検査、停止、評価回数、評価順序
  - 式の意味を保つために必要な括弧と、不要な括弧の除去
  - 生成Cから未使用の`typedef void Unit;`を除くこと
- **Out of scope**:
  - 動的な丸めモード変更、方向を指定する丸め演算、浮動小数例外フラグ、trap handler
  - 浮動小数の加算、減算、乗算に左から右のoperand評価順序を新設すること
  - NaNのpayload、符号、quiet NaNの具体的なビット列
  - Cの`float`と`double`で契約を満たせないtarget向けの専用runtime、soft-float backend、ABI
  - target依存の配列長上限、hosted/freestanding profileの選択、`long double`、`i128`、`u128`
  - 整数演算の検査、予約名集合の拡張、一般的な生成Cの最適化
  - Cyan CLIによるC compilerの起動、target選択機能、将来の実行環境の自動検出
- **Adjacent expectations**:
  - 浮動小数リテラルの型決定と値域外診断は、`core-type-checking-and-inference` Requirement 4 criterion 22を維持する。数学的な絶対値が最大有限値を超える字面は、丸めれば有限値になる場合も診断する。Requirement 2の丸めはこの検査を通過したリテラルにだけ適用する
  - 停止の観測可能な意味は、検査付き整数演算と同じ契約を用いる
  - 生成識別子が必要な場合は、既存のC名前安全性規則に従う
  - 将来のC相互運用と専用runtimeは、本仕様で確定するCyanの浮動小数の意味を変更しない
  - 既存の型検査を通過する浮動小数除算は、分母が定数zeroでも受理し、runtimeの停止契約を適用する

## Requirements

### Requirement 1: 浮動小数型と対応target

**Objective:** As a Cyanを書く開発者, I want `f32`と`f64`の意味がtargetに左右されないこと, so that 同じソースの数値を予測できる

#### Acceptance Criteria

1. The Cyan Compiler shall `f32`をIEEE binary32、`f64`をIEEE binary64として扱う
2. The Cyan Compiler shall 浮動小数hardwareの有無にかかわらず、criterion 1の意味を維持する
3. When target構成を対応一覧へ掲載するとき, the Cyan Project shall target識別子、C compilerの版、C言語版、全コンパイル・リンク設定、実行環境、および生成Cに対する形式・各演算後の丸め・意味上のcontraction・余分な精度・丸めモード・負のzero・subnormal・無限大・NaNの検証手順と結果をrepository内へ記録する
4. If criterion 3の必須検証が欠けるか失敗したとき, then the Cyan Project shall その構成を未検証または不適合として報告し、対応一覧へ掲載しない
5. The Cyan Compiler shall 同じCyanソースの意味を、C処理系の既定の浮動小数形式へ合わせて変更しない
6. When 本機能を提供するreleaseを認定するとき, the Cyan Project shall gccおよびclangのそれぞれについてC99、C11、C17、C23の`-O0`と`-O2`を検証し、少なくとも各組み合わせで1つの対応target構成と再現手順をrepository内へ公開する
7. When 既存の型検査を通過する本仕様範囲の浮動小数ソースを変換するとき, the Cyan Compiler shall 外部Cビルドの設定、実行環境、またはtarget認定情報が与えられていないことだけを理由にC出力を拒否しない
8. When criterion 3の意味上のcontractionを検証するとき, the Cyan Project shall 定数伝播可能な非`volatile`のCyan変数と、実行時に値を受け取る非`volatile`のoperandを別々に用いて各Cyan演算後に丸める結果と融合結果を値で区別し、FMA命令の有無だけを適合根拠にしない

### Requirement 2: 浮動小数リテラルの丸めと出力

**Objective:** As a Cyanを書く開発者, I want リテラルが解決済みの型へ一貫して丸められること, so that 生成Cでも意図した値を得られる

#### Acceptance Criteria

1. When 既存の値域検査を通過した浮動小数リテラルの型が`f32`または`f64`へ解決されたとき, the Cyan Compiler shall ソースに記された10進値を解決済みの型へ直接丸める
2. When criterion 1の丸め対象が隣接する2つの表現可能値の間にあるとき, the Cyan Compiler shall 最も近い値を選ぶ
3. When criterion 1の丸め対象が隣接する2つの表現可能値から等距離にあるとき, the Cyan Compiler shall 仮数の最下位ビットが偶数になる値を選ぶ
4. The Cyan Compiler shall `f32`へ解決した値を`f64`への丸めを経由して再度丸めない
5. When 値域内の浮動小数リテラルをCへ変換するとき, the Cyan Compiler shall 対応targetで解決済みの値を再現する決定的なC表現を生成する
6. When `f32`へ解決した浮動小数リテラルをC式へ変換するとき, the Cyan Compiler shall 単項演算のoperandを含むすべての使用位置で解決済みのbinary32値を使用し、Cのリテラル型や暗黙変換によってCyanの値または比較結果を変えない

### Requirement 3: 境界値と特殊値

**Objective:** As a Cyanを書く開発者, I want zero付近と値域端での計算結果が定義されること, so that target固有の省略で値が変わらない

#### Acceptance Criteria

1. When 個々の浮動小数加算、減算、乗算、または除算の数学的な結果をその式の型で正確に表現できないとき, the Cyan Compiler shall その演算結果を外側の演算で使用する前に最近接・偶数丸めを適用する
2. When 生成Cを対応target構成でコンパイルして実行するとき, the Cyan Compiler shall C compilerが式をcontractするか余分な精度を保持できる場合でも、各Cyan演算をその式の型へ丸めてから外側の演算へ渡した結果と一致するCを生成する
3. The Cyan Compiler shall `+0.0`と`-0.0`を異なる表現として保持する
4. When `+0.0`と`-0.0`を数値として比較するとき, the Cyan Compiler shall 両者を等しい値として扱う
5. The Cyan Compiler shall subnormalを入力値および演算結果として保持し、一律にzeroへ置き換えない
6. When zeroではない数学的な結果の絶対値が最小のsubnormalより小さいとき, the Cyan Compiler shall 最近接・偶数丸めに従って表現可能値またはzeroを選び、zeroへ丸める場合は丸め前の数学的な結果の符号を保持する
7. When 浮動小数演算が正確なzeroまたはzeroへ丸められる結果を生じるとき, the Cyan Compiler shall IEEE 754の最近接・偶数丸めにおける加算、減算、乗算、および除算のzero符号規則に従う
8. When 有限値に対する浮動小数演算の正しく丸めた結果を対象形式の有限値として表現できないとき, the Cyan Compiler shall 結果の符号に応じた正または負の無限大を返す
9. When 浮動小数演算が異符号の無限大の加算、同符号の無限大の減算、zeroと無限大の乗算、または無限大同士の除算であるとき, the Cyan Compiler shall NaNを返す
10. When NaNをオペランドに含む浮動小数加算、減算、乗算、または除算を行い、Requirement 4のzero除算に該当しないとき, the Cyan Compiler shall NaNを返す
11. When NaNを含む値を`==`、`<`、`<=`、`>`、または`>=`で比較するとき, the Cyan Compiler shall falseを返す
12. When NaNを含む値を`!=`で比較するとき, the Cyan Compiler shall trueを返す
13. When 浮動小数値へ単項マイナスを適用するとき, the Cyan Compiler shall 有限非zero値と無限大の符号を反転し、`+0.0`と`-0.0`を入れ替え、NaNに対してはNaNを返す
14. When 無限大を含む加算、減算、乗算、または除算がcriterion 9の無効演算にもRequirement 4のzero除算にも該当しないとき, the Cyan Compiler shall 加算では無限大operandと同符号の無限大を返し、減算では左operandが無限大ならその符号、右operandだけが無限大ならその反対符号の無限大を返し、zeroではない有限値または無限大との乗算では負のoperandが1つだけなら負となる無限大を返し、有限値を無限大で除算すると同じ符号規則のzeroを返し、無限大をzeroではない有限値で除算すると同じ符号規則の無限大を返す
15. When NaNを含まない浮動小数値を比較するとき, the Cyan Compiler shall 負の無限大をすべての有限値より小さく、正の無限大をすべての有限値より大きく、同符号の無限大同士を等しく扱い、有限値同士は数値の大小と等価性に従って比較する

負のzeroの符号に関する受入検証は、生成CをC99の`signbit`で観測する専用harnessを使用し、
zero除算には依存しない。新しいCyan公開APIは要求しない。
criteria 14と15の無限大に関する規則は、2026-09-12に`FLOAT-EVALUATION-FIDELITY`として
追加承認された。`FLOAT-DIV`の旧承認からは継承しない。

### Requirement 4: 浮動小数除算と評価順序

**Objective:** As a Cyanを書く開発者, I want 除算の停止条件と副作用の順序が決まっていること, so that C処理系によらず同じ動作を得られる

#### Acceptance Criteria

1. When 浮動小数除算を実行するとき, the Cyan Compiler shall 左オペランドを評価してから右オペランドを評価する
2. When 浮動小数除算のオペランド評価へ到達したとき, the Cyan Compiler shall そのオペランドを1回だけ評価する
3. If 左オペランドの評価が停止したとき, then the Cyan Compiler shall 右オペランドを評価しない
4. If 右オペランドの評価が停止したとき, then the Cyan Compiler shall 分母の検査、除算、およびその実行経路の後続処理へ進まない
5. When 両オペランドの評価が完了したとき, the Cyan Compiler shall 除算を行う前に右オペランドの値を検査する
6. If 右オペランドの値が`+0.0`または`-0.0`であるとき, then the Cyan Compiler shall 除算を行わず、その実行経路を停止させる
7. When 既存の型検査を通過する浮動小数除算の右オペランドがコンパイル時に`+0.0`または`-0.0`と分かるとき, the Cyan Compiler shall その式を診断せずにCを生成し、実行時にcriterion 6の停止を適用する
8. If 右オペランドがzeroであり、左オペランドが有限値、無限大、またはNaNであるとき, then the Cyan Compiler shall criterion 6の停止を優先する
9. When 右オペランドがzeroでないとき, the Cyan Compiler shall Requirement 3の規則に従って除算結果を返す
10. When 浮動小数のzero除算で停止するとき, the Cyan Compiler shall `checked-integer-arithmetic`のRequirement 4 criteria 1、2、4、5、および7と同じく、演算と後続文を実行せず、呼び出し元へ復帰せず、C処理系と最適化設定によって変わらず、演算結果を後続処理へ渡さず、プログラム中の定義で置き換えられない停止結果を生じさせる
11. While hosted環境で実行するとき, when 浮動小数のzero除算で停止するとき, the Cyan Compiler shall `checked-integer-arithmetic`のRequirement 4 criterion 3と同じく、プログラムを起動した環境が正常終了と区別できる終了状態を観測できるようにする
12. While 任意のbuild profileで実行するとき, the Cyan Compiler shall criteria 1から10までの評価、検査、結果を変更しない

criterion 12は、すべてのprofileに共通する評価と停止の規則だけを対象にする。
criterion 11はhosted環境に限って停止結果の観測方法を追加するため、criterion 12の列挙へ含めない。
hostedとfreestandingのprofile選択自体は本仕様の対象外である。

### Requirement 5: 式の括弧

**Objective:** As a 生成Cを読む開発者, I want 式の意味を保つために必要な括弧だけが出力されること, so that 生成結果を読みやすく保てる

#### Acceptance Criteria

1. The Cyan Compiler shall Cyanの演算子優先順位、結合、式のgrouping、またはC構文を保存するために必要な括弧を生成する
2. The Cyan Compiler shall criterion 1または対応するC言語版でのgccとclangの`-Wparentheses`およびclangの`-Wparentheses-equality`で括弧関連の警告を出さないために必要な括弧だけを生成する
3. When `if`、`else if`、または`while`の条件を生成するとき, the Cyan Compiler shall C構文が要求する条件全体の括弧を1組保持し、その内側に同じ条件全体を囲む不要な括弧を追加しない
4. When 括弧を減らすとき, the Cyan Compiler shall Cyanプログラムの値、副作用、評価回数、評価順序、診断を変更しない

本Requirementは括弧の整形だけを制約する。Requirement 3・4の意味保存に必要な一時変数、
文への分解、標準Cの修飾子を禁止せず、それらを除去する根拠にはしない。
警告検証は通常のtarget設定に警告が含まれるとは仮定せず、Requirement 1の対応gcc/clang構成へ
`-Wparentheses`およびclangでは`-Wparentheses-equality`を明示的に追加して`-O0`と`-O2`で行う。

### Requirement 6: `Unit`のC表現

**Objective:** As a 生成Cを使う開発者, I want 未使用の型定義がpreludeへ出力されないこと, so that 読む必要のない宣言を減らせる

#### Acceptance Criteria

1. The Cyan Compiler shall 生成Cのpreludeへ`typedef void Unit;`を出力しない
2. When Cyanの戻り値型`Unit`をCへ変換するとき, the Cyan Compiler shall 既存の規則どおり`void`を出力する
3. The Cyan Compiler shall `typedef void Unit;`の削除によってCyanの型検査、診断、関数の呼び出し規則を変更しない
4. The Cyan Compiler shall 本Requirementを理由に、`typedef void Unit;`以外の生成prelude宣言とinclude、および既存の名前予約の受理・拒否結果を変更しない

出力の正本であるmanifest、内部予約分類、およびそれらに対応するテストの更新は本specの範囲である。
`Unit`をCyanの組み込み型として予約し続ける根拠と、生成typedefの存在を分離する。
manifestと生成preludeの一致を維持し、出力時のフィルタで正本との不一致を隠さない。
