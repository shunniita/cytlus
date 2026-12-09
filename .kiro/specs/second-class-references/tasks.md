# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。gccを使う検証はBashツールから`pwsh`で起動する。

- [x] 1. 参照の受理と生成
- [x] 1.1 構文・型・束縛・呼び出しの検査を加える（生成は未接続）
  - designのReferenceSyntax・ReferenceTypes・ReferenceBindings・ReferenceCallsのとおり、`TypeSyntax::Reference`、`Expression::ReferenceArgument`、型と前置の`&`・`&mut`・`&&`の解析、`ParameterType`（`FunctionSignature.params`）、書けない位置と外部Cとの境界の診断、参照の仮引数の束縛（`BindingOrigin::ReferenceParameter`）と`check_place_update`の共有、呼び出しの渡し方・場所・権限・型の検査、`ReferencePlacePath`と排他性（要件4.1〜4.5）、完全式の中の別名（要件4.6）、`ValidatedProgram`の公開入口を加える。codegenは参照を含む入力をまだ扱わない（1.2で接続する）。1.1の間、参照を含む入力の生成Cは検証しない。
  - 要件8.1・8.2の診断と受理（1.2〜1.4、2.2〜2.6、2.9、3.3、3.4、4.1、4.6の拒否の位置・件数・C不出力、1.1、1.5、2.1、2.7、2.8、3.1、3.2、4.2〜4.5の受理）を`tests/second_class_references.rs`で確かめる（REDを保存）。参照を含まない入力のsnapshotは変わらない。
  - _Boundary: ReferenceSyntax, ReferenceTypes, ReferenceBindings, ReferenceCalls, ReferenceBoundary, ContractTests_
  - _Requirements: 1.1–1.5, 2.1–2.9, 3.1–3.4, 4.1–4.6, 6.2, 8.1, 8.2_

- [x] 1.2 評価計画・名前・生成を接続する
  - designのReferencePlans・ReferenceNames・ReferenceCodegen・ReferenceIntegrationのとおり、`EvaluationPlan::ReferencePlace`、`OrderedValues`の`ReferenceAddress`のcapture、`validate_completeness`、`TempRole::ReferenceAnchor`・`ReferenceAddress`と`ReadOnlyPlacePointer`、signatureの`const T *`・`T *`、`(*p)`の描画、実引数の`&場所`（再受け渡しは`&(*p)`）、`body_expressions`と`cnames.rs`の走査、used_types、`defer`との組み合わせを加える。
  - 生成Cの形（`const`の整合、wrapperと`str`のpointer、`(*p)`のfieldと要素、`&(*p)`、不変の局所変数の`&x`）、`g(&mut a[i()], j())`の順序と停止、多次元の先の範囲外で後の添字と呼び出しが動かないこと、参照先の配列の境界検査、`PlanLedger`、参照の関数をdeferだけから呼ぶmoduleの保持を確かめ、gccで`-std=c11 -Wall -Wextra -Werror`を通す（REDを保存）。参照を含まない入力の生成Cは変わらない。
  - _Boundary: ReferencePlans, ReferenceNames, ReferenceCodegen, ReferenceIntegration, ContractTests_
  - _Depends: 1.1_
  - _Requirements: 5.1–5.10, 6.1_

- [x] 2. 検証・文書
- [x] 2.1 実行の検証を追加する
  - `tests/references/`に`references.cyt`・`library.cyt`（module越しの参照の関数）・`harness.c`・`record.c`・`cases.csv`・`run_matrix.ps1`を、`tests/defer/`と同じ形（case数の定数、各profileの観測数の照合、stderrが空、hostedの`SIGABRT`の印）で置く。Cからは参照を持たないexport関数を呼び、その中で参照を使う。
  - scalar・struct・固定長配列・field・要素の参照の更新、読み出しが呼び出し時点の値であること、値へのコピー、実行時の添字の検査と停止（後の実引数と呼び出しが動かない）、参照先の配列の境界検査、権限を弱める再受け渡し、再帰、module越しの呼び出し、`defer`の中の参照（戻り値の評価の後の更新）を、hostedとfreestandingの16構成で確かめる。証拠は`target/test-logs/references/<run-id>/`に残す。
  - _Boundary: ReferenceMatrix_
  - _Depends: 1.2_
  - _Requirements: 8.3, 8.4_

- [x] 2.2 利用手順を文書化する
  - `docs/LANGUAGE_SPEC.md`へ参照の仮引数・実引数・呼び出し先での読み書き、仮引数は不変という規則の例外、書けない位置とその理由、排他性（要件4.1と4.6）と「重なる」の判定、外部Cとの境界とCからの`NULL`が未決定であることを加え、例を実際に実行する。README 2本とsteeringを同期する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 1.2_
  - _Requirements: 7.1–7.4_

- [x] 2.3 全体回帰と統合検証を完了する（統合task）
  - 標準検証の14段、`tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23`、2.1のrunner、`tests/defer/`・`tests/array_bounds/`のrunner、module・freestanding・repr(C)・reachabilityのlane、fmt・clippy・変更Rustファイルのccccを1担当が単独で直列実行する。既存の全E2Eを`tests/e2e/compare_baseline.ps1`で変更前のbinary（`4934276`）と比べる。そのうえで全ACの対応付けと統合レビューを行い、`implementation-validation.md`を作る。
  - _Boundary: ReferenceSyntax, ReferenceTypes, ReferenceBindings, ReferenceCalls, ReferencePlans, ReferenceBoundary, ReferenceNames, ReferenceCodegen, ReferenceIntegration, ContractTests, ReferenceMatrix, UsageAndEvidence_
  - _Depends: 1.1, 1.2, 2.1, 2.2_
  - _Requirements: 8.5, 8.6_

## Implementation Notes

- 1.1は生成を接続しない。1.1と1.2の間、参照を含む入力の生成Cは正しくない。
- 外部Cとの境界の参照は、利用者が決めるまで1.4の診断で拒否したままにする。
