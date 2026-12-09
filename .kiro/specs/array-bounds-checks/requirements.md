# Requirements Document

本書は2026-11-07の工程進行委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮決定である。利用者の正式承認を受けておらず、human_reviewed=falseのまま次工程へ進む。範囲外の定数の添字を新たに拒否するため、実装の前に利用者の確認を受けることが望ましい。

## Project Description (Input)
Cytlusで固定長配列を使う開発者は、範囲外の添字でprogramが黙って壊れないことを期待する。現行の`cytlusc`は配列の添字を検査せず、`a[5]`（長さ3）や`a[-1]`、実行時に範囲外になる`a[i]`・`a[i] = v`を、そのままCの添字にしてCの未定義動作にしている。整数定数式の範囲外の添字を診断し、実行時の範囲外を共通の停止の入口で止めるようにする。詳細は[brief](brief.md)を参照。

## Introduction

固定長配列の添字は`0`以上`長さ`未満でなければならない。添字が整数定数式で範囲外ならcompile時に拒否し、実行時に範囲外になる添字は、配列の要素へ触れる前に、既存の停止の入口で停止させる。範囲内の整数定数式の添字には実行時の検査を出さない。

## 用語

- **配列アクセス**: 固定長配列の型を持つ式`e`に対する`e[i]`。読み出し、代入先、ほかの場所の一部（`a[i][j]`、`a[i].f`、`s.items[i]`）、呼び出し結果や一時値への読み出し（`make()[i]`、`make().items[i]`）を含む。`str`の添字は含まない。代入先として受理する場所の範囲は変えない。
- **整数定数式**: `core-type-checking-and-inference`の定義どおり、整数リテラル、その周りの括弧、単項の`-`だけで構成された式。`1 + 2`のように二項演算を含む式は、値が定まっても整数定数式ではない（`checked-integer-arithmetic`の要件が`2147483647 + 1`を「整数定数式」と呼ぶのは、この定義とコードに照らして「値が定まるが定義上の整数定数式ではない式」と読み替える）。
- **範囲外**: 添字の数学的な値が0未満、または配列の長さ以上であること。Cの整数変換や添字・長さの型の幅に依存させない。
- **実行時の検査が要るアクセス**: 添字が整数定数式でない配列アクセス。
- **停止の入口**: 既存の検査の失敗で呼ぶ共通の停止（hostedでは`abort`、`--freestanding`では`cytlus_trap_handler`を呼び、戻っても停止し続ける）。

例（長さ3の配列`a`）: `a[(5)]`と`a[-(1)]`は境界の診断、`a[1 + 2]`は実行時に停止、`a[1 / 0]`は既存のゼロ除算の診断だけ、`a[2]`は検査なしで受理。

## Boundary Context

- 対象: 配列アクセスの、整数定数式による範囲外の診断と、実行時の範囲外の停止。hostedとfreestandingの両方。
- 対象外: slice・可変長の配列、`str`の添字（`string-literals`の既存の検査を変えない）、release時に検査を外す設定（roadmapの決定どおりビルドprofileと同時に扱う）、添字の型の制限の変更、整数定数式以外で範囲内と証明できる添字の検査の省略、長さ0の配列（既存の規則で拒否される）。
- 隣接契約: 型検査と既存の定数の診断の優先順位（`core-type-checking-and-inference`）、評価順序（`expression-evaluation-order`の左から各1回、未到達の部分式は評価しない、場所→右辺の完成→store）、停止の入口と後続の処理を行わない規則（`checked-integer-arithmetic`、`freestanding-profile`）、配列の値の表現とコピー（`array-value-semantics`）は変えない。`module-reachability`の出力の選択では、実行時の検査を停止の入口を要する演算として扱う。
- 互換性: 添字がすべて範囲内の整数定数式の入力の生成Cは変えない。範囲外の整数定数式の添字を持つ入力は、新たに拒否する（意図した受理の変更）。実行時の検査が要るアクセスを含む入力の生成Cは変わる（意図した出力の変更）。

## Requirements

### Requirement 1: 定数の添字の診断

**Objective:** As a Cytlus開発者, I want 明らかに範囲外の添字をcompile時に知ること, so that 実行する前に誤りを直せる。

#### Acceptance Criteria
1. If 配列アクセスの配列と添字が既存の型と定数の検査を通り、添字が値0未満の整数定数式である, the Cytlus compiler shall 添字の位置に範囲外の診断を1件出す。
2. If 配列アクセスの配列と添字が既存の型と定数の検査を通り、添字が値が配列の長さ以上の整数定数式である, the Cytlus compiler shall 添字の位置に、配列の長さを含む範囲外の診断を1件出す。
3. If 範囲外の診断を出す, the Cytlus compiler shall Cを出力しない。
4. If 添字の式に既存の型または定数の診断がある, the Cytlus compiler shall その誤りから派生する範囲外の診断を追加しない。
5. The Cytlus compiler shall 整数定数式でない添字を、範囲外と推測できることを理由に拒否しない。
6. When 配列アクセスの配列と添字が既存の型と定数の検査を通り、添字が範囲内の整数定数式である, the Cytlus compiler shall その配列アクセスを範囲の理由で拒否しない。
7. When 配列アクセスの添字が範囲内の整数定数式である, the generated C shall そのアクセスに実行時の範囲の検査を含まない。
8. When 1.1または1.2に該当する添字が代入先にある, the Cytlus compiler shall 読み出しと同じ範囲外の診断を出す。
9. If 出力されない関数（`module-reachability`）に1.1または1.2に該当する添字がある, the Cytlus compiler shall 出力される関数と同じ範囲外の診断を出す。

### Requirement 2: 実行時の範囲の検査

**Objective:** As a Cytlus開発者, I want 実行時に範囲外になる添字でprogramが止まること, so that 範囲外のメモリを読み書きしない。

#### Acceptance Criteria
1. When 実行時の検査が要るアクセスで、添字が範囲内の要素を読む, the generated program shall 従来と同じ要素の値を返す。
2. When 実行時の検査が要るアクセスで範囲内の要素へ代入し、右辺の評価が正常に完了する, the generated program shall 確定した代入先へ、既存の値のコピーの規則に従って右辺の値を格納する。
3. If 実行時の検査が要るアクセスの添字が実行時に範囲外である, the generated program shall 要素を読み書きする前に停止の入口を呼ぶ。
4. If 停止の入口を呼ぶ, the generated program shall 後続の処理を行わない。
5. If 評価した添字の数学的な値が0未満である, the generated program shall その添字を範囲外として扱う。
6. If 評価した添字の数学的な値が配列の長さ以上である, the generated program shall その添字を範囲外として扱う。
7. When 配列アクセスの評価へ到達する, the generated program shall 配列の式を1回評価する。
8. When 配列の式の評価が正常に完了する, the generated program shall 添字の式を1回評価する。
9. When 実行時の検査が要るアクセスの添字の式の評価が正常に完了する, the generated program shall 要素へ触れる前に範囲の検査を行う。
10. If 入れ子のアクセスのある段で範囲の検査に失敗する, the generated program shall それより後の段の添字の式を評価しない。
11. If 短絡または分岐によって配列アクセスへ到達しない, the generated program shall そのアクセスの範囲の検査を行わない。
12. When 実行時の検査が要るアクセスが代入先にある, the generated program shall 右辺を評価する前に、場所の評価と範囲の検査を行う。
13. If 代入先の範囲の検査に失敗する, the generated program shall 右辺を評価しない。
14. When 入れ子の場所（`a[i][j]`、`a[i].f`、`s.items[i]`）を読むまたは書く, the generated program shall 実行時の検査が要る各段の添字を、その段の配列の長さで検査する。
15. When 配列アクセスがfor文の初期化・条件・更新・本体にある, the generated program shall そのアクセスへ到達するたびに同じ範囲の規則を適用する。
16. Where `--freestanding`を指定し、実行時の範囲の検査に失敗する, the generated program shall `cytlus_trap_handler`を1回呼ぶ。
17. If 範囲の検査の失敗で呼んだ`cytlus_trap_handler`が戻る, the generated program shall 後続の処理を行わず停止し続ける。
18. When 出力する関数（`module-reachability`）に実行時の検査が要るアクセスがある, the generated C shall 共通の停止の入口をちょうど1つ含む。
19. Where `--freestanding`を指定し、出力する関数に停止の入口を要する演算がない, the generated C shall `cytlus_trap_handler`の定義をlinkに要求しない。

### Requirement 3: 互換性

**Objective:** As a Cytlus開発者, I want 範囲内の既存のprogramが変わらないこと, so that 検査の導入で動作や生成Cが不必要に変わらない。

#### Acceptance Criteria
1. When 配列アクセスの添字をすべて範囲内の整数定数式で書いた入力をcompileする, the Cytlus compiler shall 従来と同じC出力を返す。
2. When 実行時の検査が要るアクセスを含む入力を範囲内だけで実行する, the generated program shall 従来と同じ終了コードを返す。
3. When 実行時の検査が要るアクセスを含む入力を範囲内だけで実行する, the generated program shall 従来と同じ標準出力を出す。
4. The Cytlus compiler shall `str`の添字の診断を変えない。
5. The generated program shall `str`の添字の実行時の検査を変えない。
6. The Cytlus compiler shall `str`の添字の生成Cを変えない。
7. The Cytlus compiler shall 添字の型として受理する整数型の範囲を変えない。
8. The Cytlus compiler shall 代入先として受理する場所の範囲を変えない。

### Requirement 4: 利用手順

**Objective:** As a Cytlus開発者, I want 添字の規則を知ること, so that 範囲外の扱いを予測できる。

#### Acceptance Criteria
1. The project documentation shall 配列の添字の範囲が0以上長さ未満であることを説明する。
2. The project documentation shall 整数定数式の範囲外の添字がcompile時の誤りになることを、整数定数式でない例とともに説明する。
3. The project documentation shall 実行時の範囲外が停止の入口で止まることを、hostedとfreestandingについて説明する。
4. The project documentation shall release時に検査を外す設定とsliceを、提供する機能として説明しない。

### Requirement 5: 検証

**Objective:** As a Cytlus開発者, I want 範囲の検査を実際のcompilerで確かめること, so that 検査の漏れと過剰を検出できる。

#### Acceptance Criteria
1. When 定数の添字を検証する, the project validation shall Requirement 1の各規則について、診断の位置が期待どおりであることを確認する。
2. When 定数の添字を検証する, the project validation shall Requirement 1の各規則について、診断の件数が期待どおりであることを確認する。
3. When 定数の添字を検証する, the project validation shall 範囲外の入力でCが出力されないことを確認する。
4. When 実行時の検査を検証する, the project validation shall 整数定数式でない添字で、各整数型が表せる境界の値（符号付きだけ-1、0、長さ-1、長さ、型の最大値）の読み出しと書き込みが、範囲内なら正しい値になり範囲外なら停止することを確認する。
5. When 型と長さの組み合わせを検証する, the project validation shall 長さ300の配列に`i8`の添字（0と127は正常、-1は停止）、小さい配列に`u64`の添字（2^63と`u64::MAX`は停止）、型の最大値が長さ未満の組み合わせ（停止しない）を確認する。
6. When 配列アクセスの形を検証する, the project validation shall `a[i] = b`（要素が配列）、`a[i][j]`、`a[i].f`、`s.items[i]`、`make()[i]`、`make().items[i]`、for文の各節の中のアクセスのそれぞれについて、該当するRequirement 1・2の受入基準を満たすことを確認する。
7. When 評価順序を検証する, the project validation shall 副作用のある配列の式・添字・右辺について、成功する経路で評価の回数が既存の規則どおりであることを確認する。
8. When 評価順序を検証する, the project validation shall 同じ式について、成功する経路で評価の順序が既存の規則どおりであることを確認する。
9. When 評価順序を検証する, the project validation shall 範囲外で停止する経路で、後の段の添字と代入の右辺が評価されないことを確認する。
10. When 実行の検証を行う, the project validation shall 4–9の実行のcaseを、gcc/clang×C99/C11/C17/C23×O0/O2の16構成で実行する。
11. When freestanding出力を検証する, the project validation shall 範囲外でhandlerが1回呼ばれることを確認する。
12. When freestanding出力を検証する, the project validation shall handlerが戻っても後続の処理を行わないことを確認する。
13. When 互換性を検証する, the project validation shall 範囲内の整数定数式だけを使う既存の入力のsnapshotが変わらないことを確認する。
14. When 互換性を検証する, the project validation shall 既存の全E2Eの終了コードが変わらないことを確認する。
15. When 互換性を検証する, the project validation shall 既存の全E2Eの標準出力が変わらないことを確認する。
16. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させる。
17. When featureの検証を完了として記録する, the project validation shall 対象revision・compiler version・完全command・stdout/stderr・終了コードと各構成の結果を保存する。
