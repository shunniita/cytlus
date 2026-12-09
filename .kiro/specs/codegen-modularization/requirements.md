# Requirements Document

## Introduction

CyanコンパイラのC生成処理は、生成本体と大半のunit testが同じ変更単位にあり、整数変換、
検査付き整数演算、hosted環境の停止処理も近接している。今後のC target fidelityと整数shiftの
変更が重なる前に、これらを責務ごとにレビューできる構成へ改める。

本仕様は挙動を変えない内部整理である。「基準実装」は、最初のproduction code変更前に
commit IDで固定し、既存の標準検証が成功したことを完全なログとともに記録した実装を指す。
実装中は同じcommitを比較対象として維持する。「基準検証集合」は、そのcommitに記録された
Rust test、snapshot入力、算術harness入力、gccとclangのE2E入力、C23名前安全入力、および
test output contractを指す。受入判定はこの集合と記録済みログをoracleにするが、挙動を
変えない義務を集合内の入力だけへ狭めない。Cyanソースの受理と拒否、診断、生成C、実行結果、
名前割当、既存の利用経路は、基準実装から変更しない。

## Boundary Context

- **In scope**: unit testとproduction codeの変更単位の分離、整数変換、検査付き整数演算、
  hosted環境の停止処理を個別にレビューできる境界、既存の呼び出し経路と検証経路の維持
- **Out of scope**: Cyanの構文と意味の変更、生成Cの変更、build profileの追加または変更、
  freestanding環境の停止処理、shift演算、C target fidelity、semantic処理の分割、外部依存の追加、
  宣言子・式・文の生成処理に対する追加分割
- **Adjacent expectations**: `core-type-checking-and-inference`、`c-target-name-safety`、
  `checked-integer-arithmetic`が定めた契約を維持する。後続の`c-target-fidelity`と
  `integer-shift-semantics`は、本仕様の完了後にそれぞれの承認工程で挙動変更を定める

## Requirements

### Requirement 1: コンパイラの入出力契約を変えない

**Objective:** As a Cyanコンパイラの利用者, I want 内部構成の変更前後で同じコンパイル結果を得たい, so that 既存のソースと利用手順を変更せずに使い続けられる

#### Acceptance Criteria

1. When 基準実装が診断なしに受理するCyanソースをコンパイルするとき, the Cyan Compiler shall 同じソースを診断なしに受理し、基準実装と文字単位で一致するCコードを生成する
2. When 基準検証集合の入力を基準実装が拒否するとき, the Cyan Compiler shall 診断の件数、順序、文面、および位置情報を記録済みの基準結果と一致させる
3. When 基準検証集合が既存のCLIまたはcompiler libraryを実行するとき, the Cyan Compiler shall 標準出力、標準エラー出力、および終了コードを記録済みの基準結果と一致させる
4. When 既存のCLIまたはcompiler libraryからC生成を呼び出すとき, the Cyan Compiler shall 呼出側の変更を求めず、基準実装と同じ入力契約と結果を提供する
5. If 診断を1件以上報告するとき, then the Cyan Compiler shall 基準実装と同じくCコードを出力しない
6. When リポジトリに含まれる既存のsnapshot入力をコンパイルするとき, the Cyan Compiler shall すべての期待C出力を更新せずに一致させる

### Requirement 2: 生成プログラムの意味を変えない

**Objective:** As a Cyanでプログラムを書く開発者, I want 内部整理後も同じ式が同じ順序と結果で実行されること, so that C処理系や最適化設定による回帰を避けられる

#### Acceptance Criteria

1. When リポジトリに含まれる既存のE2E入力から生成したプログラムを実行するとき, the Cyan Compiler shall 基準実装と同じ終了コードと観測可能な結果を生じさせる
2. When 検査付き二項整数演算を評価するとき, the Cyan Compiler shall 左オペランドを先に評価する
3. When 検査付き二項整数演算の左オペランドが正常に完了したとき, the Cyan Compiler shall 続けて右オペランドを評価する
4. If オペランドの評価中に実行時検査が失敗するとき, then the Cyan Compiler shall 残りのオペランドを評価せず、外側の演算の検査も行わない
5. When 検査付き二項整数演算の検査へ到達したとき, the Cyan Compiler shall 左右のオペランドがそれぞれちょうど1回だけ評価済みであるようにする
6. The Cyan Compiler shall criteria 2から5を、検査付き整数演算が入れ子になっている場合にも各段で維持する
7. If 検査付き整数演算または整数変換の検査が失敗するとき, then the Cyan Compiler shall 基準実装と同じ時点で後続処理を止め、呼出元へ復帰させない
8. While hosted環境で実行するとき, when 実行時検査が失敗するとき, the Cyan Compiler shall 基準実装と同じく正常終了と区別できる終了状態を生じさせる
9. When 整数変換のオペランドを評価するとき, the Cyan Compiler shall オペランドをちょうど1回評価し、表現可能な値と範囲外の値を基準実装と同じ結果にする
10. When 既存のE2E入力と算術検証入力をgccまたはclangの`-O0`または`-O2`でコンパイルして実行するとき, the Cyan Compiler shall 基準実装と同じ合否と実行結果を維持する

### Requirement 3: 既存の境界と検証入口を維持する

**Objective:** As a Cyanコンパイラの保守者, I want 内部整理後も既存の境界と検証入口を使いたい, so that 呼出側や検証スクリプトを同時に移行せずに済む

#### Acceptance Criteria

1. When compiler libraryが`CodeGenerator::new(&ValidatedProgram).generate()`を呼び出すとき, the Cyan Compiler shall 同じ呼び出しを引き続き利用可能にする
2. When Cコードを生成するとき, the Cyan Compiler shall semantic処理が確定した型、整数変換、および検査付き整数演算の判断を消費し、本仕様の変更によって受理または拒否の判断を追加しない
3. When ソース由来またはコンパイラ導入のC識別子を生成するとき, the Cyan Compiler shall 既存の名前割当を使用し、同じ入力に対する字面、衝突回避、および決定性を変えない
4. When 算術検証ランナーが`codegen::tests::emit_arith_harness`を名前指定で実行するとき, the Cyan Compiler shall 同じtest pathで算術harnessを生成する
5. When 既存の個別検証コマンドまたはcompact検証入口を実行するとき, the Cyan Compiler project shall 呼び出すコマンド、対象範囲、および合否判定を変えない
6. The Cyan Compiler shall 内部整理のためだけに新しい公開APIを追加しない

### Requirement 4: 責務を個別にレビューできる変更単位へ分ける

**Objective:** As a Cyanコンパイラの保守者, I want C生成の責務ごとに変更を追跡したい, so that レビュー範囲と回帰原因を必要な処理へ絞れる

#### Acceptance Criteria

1. When production codeを読むとき, the Cyan Compiler project shall unit test本体をproduction codeとは別のsource fileに置く
2. When 整数変換の生成処理を変更するとき, the Cyan Compiler project shall その実装を検査付き整数演算およびhosted環境の停止処理とは別のsource fileに置く
3. When 検査付き整数演算の生成処理を変更するとき, the Cyan Compiler project shall その実装を整数変換およびhosted環境の停止処理とは別のsource fileに置く
4. When hosted環境の停止処理を変更するとき, the Cyan Compiler project shall その実装を整数変換および検査付き整数演算とは別のsource fileに置く
5. The Cyan Compiler project shall 複数の責務が共有する生成順序、型情報、および名前割当の規則について正本を増やさない
6. While freestanding環境の停止方針が承認されていないとき, the Cyan Compiler project shall 未実装の方針を選択するための公開契約または差し替え機構を追加しない

### Requirement 5: 範囲を広げず段階ごとに検証する

**Objective:** As a reviewer, I want 各段階を小さい差分と既存の検証結果で確認したい, so that 挙動変更と内部整理を混同せずに承認できる

#### Acceptance Criteria

1. When 本仕様の最初のproduction code変更を開始する前に, the implementation workflow shall 基準実装のcommit ID、基準検証集合、および標準検証の完全な成功ログを記録する
2. When 1つの責務を新しい変更単位へ分けたとき, the implementation workflow shall その段階のbuild、unit test、および関係する統合検証を、次の責務を分ける前に実行する
3. When 本仕様の実装全体を検証するとき, the implementation workflow shall Rust test、snapshot、算術harness、gccとclangのE2E、C23名前安全lane、およびtest output contractを既存の標準入口から順に実行する
4. If いずれかの段階で生成C、診断、実行結果、または既存の検証入口を維持できないとき, then the implementation workflow shall 次の段階へ進まず、挙動変更を本仕様へ取り込まない
5. The Cyan Compiler project shall 本仕様のために新しい外部crate、外部tool、または外部serviceを要求しない
6. The Cyan Compiler project shall 本仕様でbuild profile、freestanding環境、shift演算、C target fidelity、またはsemantic処理の挙動を変更しない
7. The Cyan Compiler project shall 宣言子、式、および文の生成処理を本仕様の追加分割対象にしない
