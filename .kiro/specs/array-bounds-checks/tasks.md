# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。gccを使う検証はBashツールから`pwsh`で起動する。

- [x] 1. 範囲の記録と定数の診断
- [x] 1.1 `BoundsSite`を記録し、整数定数式の範囲外を診断する
  - designのBoundsTypingのとおり、`type_index_access`の入口と出口の診断の件数の差で、配列型と整数型として成功したaccessだけを判定する。`eval_integer_const`が値を返せば範囲内なら`Constant`、外なら長さを含む診断を添字の位置に1件、返さなければ`Runtime { signed, length }`を記録する。`ValidatedProgram::bounds_site_at`・`bounds_sites`を加える。codegenはまだ使わない。
  - `a[(5)]`・`a[-(1)]`・`a[2]`・`a[1 + 2]`・`a[1 / 0]`・`a[256u8]`、代入先、出力されない関数の中、先行する無関係な誤りの後の範囲外2件を、診断の位置・件数・C不出力で確かめる（REDを保存）。範囲内の入力のsnapshotは変わらない。
  - _Boundary: BoundsTyping, ContractTests_
  - _Requirements: 1.1–1.9, 3.1, 3.5, 3.6, 5.1–5.3_

- [x] 2. 実行時の検査
- [x] 2.1 検査helperと共有の型を準備する（未接続）
  - `CNames`が全siteから`cytlus_index_i64`・`cytlus_index_u64`の名前を割り当て、`src/codegen/bounds.rs`がhelperの本文を作る関数を置く。評価計画の「検査済みの捕捉」の印を表す型を加える。どちらもまだ`generate`・評価計画から使わない。
  - helperの本文の形、名前の割当てが到達性で変わらないこと、既存の全test・snapshotが変わらないことを確かめる（REDを保存）。
  - _Boundary: BoundsCodegen_
  - _Depends: 1.1_
  - _Requirements: 2.15–2.19（helperの部分）_

- [x] 2.2 評価計画・完全性の検査・描画を一括で接続する
  - designのBoundsPlanningとBoundsCodegenのとおり、読み出しの段の選択、`AssignmentPlace`と`ArrayAssignPlan.anchors`、完全性の検査、一時変数の割当て、2か所の描画点、helperと`needs_trap`の選択を同じtaskで接続する（途中の状態で`PlanLedger`や完全性の検査と食い違わせない）。範囲内の`Constant`の捕捉とanchorは変えない。
  - `m[f()][g()]`、`a[i] = rhs()`、`a[i] = [rhs()]`、`Box { items: [mark()] }.items[i]`、短絡の右辺の中のaccess、`int64_t`・`uint64_t`という名前の仮引数とlocalを持つ関数で、計画の構造と生成Cの形を確かめる（REDを保存）。非定数の添字を含む11件のsnapshotは差分を確かめて更新し、旧いC形をassertするRustのtest（`tests/evaluation_order.rs`など）を、順序と単回評価のassertを弱めずに更新する。それ以外のsnapshotは変わらない。完了時に通常の`compile`経路と既存の全testを確かめる。
  - _Boundary: BoundsPlanning, BoundsCodegen, ContractTests_
  - _Depends: 2.1_
  - _Requirements: 2.1–2.19, 3.1–3.8_

- [x] 3. 検証・文書
- [x] 3.1 境界値・評価順序・freestandingの実行の検証を追加する
  - `tests/array_bounds/`にrunnerとcase表を置く。case表は、添字の型（i8〜i64・u8〜u64）・配列の長さ・変数を通した添字の値（定数を直接書かず、compile時の診断にしない）・読み出しか書き込みか・期待（値または停止）を列で持つ。16構成で`-Wall -Wextra -Werror`を付けて、境界値（符号付きだけ-1、0、長さ-1、長さ、型の最大値）、長さ300に`i8`・`u8`、小さい配列に`u64`の2^63と最大値、アクセスの形（`a[i] = b`、`a[i][j]`、`a[i].f`、`s.items[i]`、`make()[i]`、`make().items[i]`、for文の各節）、副作用のある式の評価の回数と順序、停止の経路での後段・右辺の未評価、freestandingのhandlerの1回の呼び出しと非復帰を確かめる。証拠は`target/test-logs/array-bounds/<run-id>/`に残す。
  - _Boundary: BoundsMatrix_
  - _Depends: 2.2_
  - _Requirements: 5.4–5.12_

- [x] 3.2 利用手順を文書化する
  - `docs/LANGUAGE_SPEC.md`へ配列の添字の範囲、定数の範囲外の誤り（整数定数式でない例とともに）、実行時の停止（hostedとfreestanding）、対象外を加え、例を実際に実行する。README 2本とsteeringを同期する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 2.2_
  - _Requirements: 4.1–4.4_

- [x] 3.3 全体回帰と統合検証を完了する（統合task）
  - 標準検証の14段、`tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23`、3.1のrunner、module・freestanding・repr(C)・reachabilityのlane、fmt・clippy・変更Rustファイルのccccを1担当が単独で直列実行する。既存の全E2Eの標準出力を、変更前のbinary（`847f506`）の出力と比べて差分を保存する（期待が空出力のcaseも比べる）。そのうえで全ACの対応付けと統合レビューを行い、`implementation-validation.md`を作る。
  - _Boundary: BoundsTyping, BoundsPlanning, BoundsCodegen, ContractTests, BoundsMatrix, UsageAndEvidence_
  - _Depends: 1.1, 2.1, 2.2, 3.1, 3.2_
  - _Requirements: 5.13–5.17_

## Implementation Notes

- 2.1は未接続の準備だけで出力を変えない。評価計画・完全性の検査・描画は2.2でまとめて接続し、途中の状態で`PlanLedger`や完全性の検査と食い違わせない。
- snapshotの更新は意図した出力の変更で、差分を目で確かめてから更新する。
