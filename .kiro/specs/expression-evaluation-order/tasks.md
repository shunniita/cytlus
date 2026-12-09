# Implementation Plan

## 進行条件

今回の工程進行は `workflow-delegation.md` のユーザー委任に基づく。各taskの独立レビューと証拠確認を維持し、人間の個別レビューとは区別する。変更は専用branchで積み、mergeしない。

- [x] 1. 実生成Cを測定する検証基盤を用意する
  - 固定oracleを読み、実コンパイラの出力に関数入口traceだけを挿入する。挿入対象の一致件数が違えば失敗する
  - source・生成C・oracleのhash、置換件数、command・stdout・stderr・終了状態を保存する
  - 正常終了・trap・entry markerを伴うbounded timeoutを区別し、timeout単独を成功扱いしない
  - 既存機能だけの小さな対照fixtureで基盤の成功と不正oracle/挿入失敗の拒否を確認する。機能全体のfixtureは後続taskで増やす
  - _Boundary: OrderValidation harness foundation_
  - _Requirements: 3.1, 3.2, 3.3, 4.1_

- [x] 2. 型付き評価計画を用意する
- [x] 2.1 共有契約と必要型の記録を接続する
  - 値capture・aggregate・read access・非配列代入の型候補と役割付きkeyの契約を定義する
  - 型付けから必要型だけを記録し、全式型表やscopeの再解決を追加しない
  - 比較のbool結果とoperand型、scalar/struct/array実引数、literal・添字・代入型が候補へ正しく渡ることを試験する
  - 型候補の記録だけでは受理・診断・生成Cを変更しないことを確認する
  - _Boundary: EvaluationPlanner typed inputs and shared-contract integration_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 4.2, 4.3_
- [x] 2.2 型確定後に感受性と完成計画を決める
  - 感受性operandが0/1/複数の各場合、nested式、PendingFloatを既存数値型確定後に処理する
  - castの停止可能性と既存helperの検査有無を、全整数型の変換組合せで照合する
  - 既存array/call-result計画を再利用し、同一siteの異なる役割を保持する
  - 完成計画だけを検証済み境界から公開し、Unknown/Unit・欠落・同一役割の重複を検出する試験を通す
  - _Depends: 2.1_
  - _Boundary: EvaluationPlanner and ValidatedProgram integration_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 3.1, 4.2, 4.3_

- [x] 3. 一時変数を型と役割で安全に割り当てる
  - 同一spanの複数役割とLegacyを区別し、全要求へ衝突しない名前を割り当てる
  - 同一完全式では別slot、別完全式では型別共有とし、既存算術slotは保持する
  - 63文字制約、ユーザー名との衝突、pointer/value型、nested結果の保持を試験する
  - 全要求が宣言とlookupへ一意に接続され、完全式間の再利用とLegacy互換が命名結果から確認できる
  - _Depends: 2.2_
  - _Boundary: CNames_
  - _Requirements: 3.1, 3.5, 4.2_

- [x] 4. 値を作る式を順序化する
- [x] 4.1 二項式と実引数のcaptureを生成器へ統合する
  - 計画のあるfloat加減乗算・比較・関数引数だけを、型付きcaptureとコンマ式で生成する
  - 全6比較、f32/f64、0/1/多引数、scalar/struct/array引数を確認する
  - 初期値・return・条件・式文・nested operandsで各部分式1回のRED→GREENを残し、不要なcaptureを増やさない
  - _Depends: 2.2, 3_
  - _Boundary: SequencingRenderer value integration_
  - _Requirements: 1.1, 1.2, 1.5, 3.1, 3.2, 3.4, 4.2, 4.3_
- [x] 4.2 配列・struct literalを記述順に構築する
  - 計画済みliteralをprivate storageへ構築し、既存literal slotと二重登録しない
  - struct宣言順と逆のfield、nested配列/struct、配列型fieldのコピー、初期値/return/引数を確認する
  - ユーザーlocalのconstを保持し、全値の完成前にユーザーのコピー先を更新しないことをRED→GREENで確認する
  - 順序付きliteral rootを持つ最大read chainでは、添字captureが空でも構築prefixと名前付きbackingからのprojectionを統合し、comma結果へのmember/index付加を避ける。一般の添字captureは5.1に残す
  - _Depends: 4.1_
  - _Boundary: SequencingRenderer aggregate integration_
  - _Requirements: 1.3, 1.5, 2.2, 3.1, 3.2, 4.2_

- [x] 5. 添字と代入先を順序化する
- [x] 5.1 最大read access chainの順序と寿命を保つ
  - 4.2のaggregate root backing/prefix-tail接続を再利用し、binding/call/literal rootと必要な添字captureを最大chain単位で統合する
  - 主経路の計画は一度だけ消費し、別役割と添字内部の独立planは維持する
  - 多次元、field/index混在、call/literal backing、nested indexをRED→GREENで確認する
  - _Depends: 4.1, 4.2_
  - _Boundary: SequencingRenderer read-access integration_
  - _Requirements: 1.4, 1.5, 3.1, 3.2, 4.2_
- [x] 5.2 場所anchorと代入を統合する
  - 非配列代入にも必要な場所anchorだけを適用し、場所→値→書込みを生成する
  - 代入主経路ではReadAccessを抑止しaddressable tailにだけ&を付け、添字内部の値planは維持する
  - scalar/struct/array代入、自己代入/入替え、const保持、call-resultへの代入拒否をRED→GREENで確認する
  - _Boundary: SequencingRenderer place integration_
  - _Requirements: 1.4, 1.5, 2.1, 2.2, 3.1, 3.2, 4.2, 4.3_

- [x] 6. 短絡・分岐・反復と非終了を保持する
  - 設定式を元の完全式に保ち、短絡RHS・分岐・loop条件の評価回数を維持する
  - 非literal条件whileを恒真loop＋条件判定へ写し、C11の終了仮定を避ける
  - 動的条件trueの非終了をentry trace＋timeout、false終了と有限loopを固定traceで確認する
  - nested短絡・再帰を含むRED→GREENと、保護前whileへ戻す構造対照を残す
  - _Depends: 5.1, 5.2_
  - _Boundary: SequencingRenderer control-flow integration_
  - _Requirements: 3.1, 3.2, 3.3, 3.4, 3.5, 4.1_

- [x] 7. 検証coverageと実行入口を揃える
- [x] 7.1 実生成Cの固定fixtureと負の対照を完成させる
  - binary/引数/literal/read/place/短絡/loop/再帰を、固定値・trace・停止oracleへ対応付ける
  - 順序逆転、operand重複、短絡解除、同一完全式slot衝突、保護前whileの各対照を検出する
  - 改変しない生成CのE2Eで値とtrapを確認し、計測版だけの成功へ依存しない
  - 全15要件とfixtureの対応が明示され、基盤の一致検査/hashを保持した実測記録が残る
  - _Depends: 1, 4.1, 4.2, 5.1, 5.2, 6_
  - _Boundary: OrderValidation fixtures_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2, 4.3_
- [x] 7.2 標準入口とCIへ検証を統合する
  - 標準入口でC11×gcc/clang×O0/O2とharness契約を実行し、集約表示の契約を確認する
  - CI/feature検証でC99/C11/C17/C23×gcc/clang×O0/O2の16構成を指定する
  - 群を直列実行し、失敗・空fixture・起動失敗・欠落ログを成功扱いしない統合試験を通す
  - _Boundary: OrderValidation test-entry integration_
  - _Requirements: 3.1, 3.2, 3.3, 4.1, 4.2, 4.3_

- [x] 8. 文書と最終検証を揃える
- [x] 8.1 snapshotと公開仕様の説明を更新する
  - 意図した順序化・while保護・必要な命名変化に限り期待Cを更新し、末尾改行契約を守る
  - 利用者向け文書とsteeringを実装済み範囲へ合わせ、旧specの委譲はroadmapの読み替えへ記録する
  - 先行3修正の挙動を保持し、source/期待C/説明に矛盾がないことを確認する
  - _Depends: 7.2_
  - _Boundary: documentation and snapshot integration_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 3.1, 3.2, 3.3, 3.4, 3.5, 4.2, 4.3_
- [x] 8.2 最終回帰とfeature検証を行う
  - 当初のblocker（UPSTREAM `c-target-fidelity`の現sourceに対するWindows完全float候補・Release受入・標準compactが未確認、最終assessmentはNO-GO）は、2026-10-03のWindows検証で解消した
  - 2026-10-03: 最終版のWindows標準検証14/14段が成功し、feature gateを再判定してGOとした（`validation.md`の追記と再判定）
  - 最終差分に標準検証・fmt・clippy・配列/const/slot・括弧・既存数値oracle・EO全16構成を実行する
  - 要件coverage・設計整合・境界・環境限界をkiro-validate-implとkiro-verify-completionで判定する
  - 実測済みと未確認を区別し、失敗・不足が残る場合はFEATURE_GOとせず、PRへ正確な制約を記録する
  - _Boundary: OrderValidation feature integration_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2, 4.3_

## Implementation Notes

- 環境は既存Rust/Python/PowerShell/gcc/clangを実測済み。新規導入は不要。PATHは `/workspace/scratch/2238e58107ba/toolchains/env.sh` で設定する。
- full suiteは統合担当1名だけが直列実行する。既知のLinux float制約（parenthesesの.exe固定、Windows PE限定runtime同定）は成功へ読み替えない。
- 実行前baselineと完全ログを保存し、各taskをkiro-reviewによる独立レビューとkiro-verify-completionで確認してから完了扱いする。
- `(P)`は付けない。共通の型付け・命名・描画の接合があるため直列で小さく統合する。

- Task 1完了: 実生成Cの固定oracle harnessを追加。入口marker map・driverの分岐/--list・固定CSV/hashはfixture追加時に同期する。証拠保存には同時点のsource snapshotとcommand metadataを含める。

- Task 2.1完了: EvaluationCandidatesのvalues/aggregates/accesses/assignmentsへ必要型を記録。FloatArithmetic候補は左右spanを持ち、完成時には親siteの最終FloatPlanを型の正本とする。候補はsemantic内部に保持し、完成計画の公開は2.2で行う。

- Task 2.2完了: `evaluation_plans_at`と`evaluation_temp_requests`は完成計画/新規slotのみを公開。最大chainのCallResult/OrderedAggregate rootは空indicesのReadAccessでもprefix/tail統合を指示する。代入主経路にはReadAccess/tempを作らず、添字内部の独立readを維持する。nested OrderedAggregateは各計画を1回構築して親へコピーし、計画なしだけ旧再帰構築を使う。

- Task 3完了: `temp_for(TempKey)`と`evaluation_temps_of(function)`を追加。既存`temps_of`はLegacy宣言のまま。新規poolは既存割当て後に関数単位で作り、別完全式で型/Value・PlacePointerが一致するslotを役割横断で再利用する。rendererの部分接続では未対応planの宣言を出さないこと。

- Task 4.1完了: OrderedValuesを標準Cへ接続。追加slot宣言は使用中の物理名で選別する。既存stack参照にも同じscalar captureを残し、aggregate slotだけの比較条件を維持した。scalarの実stack費用自体がゼロになるという意味ではない。

- Task 4.2境界の具体化: aggregate構築と同時にliteral rootのprefix/tail transportだけを接続する。5.1までcomma結果へのprojectionを残さない。独立調査と設計整合はtask-boundary-refinement.mdに記録。

- Task 4.2完了: `AccessRender`でliteral構築prefixと名前付きtailを分離し、最大read chainの外側で閉じる。nested計画は自身のslotで完成後コピーし、計画なしのnested配列だけを直接再帰構築する。AccessIndexとPlaceAnchorは後続で接続する。

- Task 5.1完了: `render_read_access`がcall/literal backingとAccessIndexを同じAccessRenderへ接続。主経路だけを直接射影し、添字内の独立planは通常入口を使う。代入主経路はplannerでread計画から除外済み。

- Task 5.2完了: 非配列AssignmentPlaceと配列Legacy anchorを共通`render_place_access`へ接続。主経路はaddressable tail、添字内部は通常値入口、RHSは元の置換文脈を使い、場所置換を漏らさない。

- Task 6完了: bool literal以外のwhileを恒真loop＋先頭guardへ変換。元条件・短絡を判定位置に保持し、再帰captureはactivation local。保護前whileとstatic共有captureの負対照を実生成Cで検出した。

- Task 7.1完了: canonical55ケース/57入口、全16構成で1,760観測と96変異を確認。test_orderはStandard/Optを受け、positive runの完全証拠を再利用可。再帰static共有はClangで値が一致し得るためautomatic storage構造oracleも使う。

- Task 7.2完了: `run_matrix.ps1`でcompactのC11四構成と既存Ubuntu CIの16構成を直列統合。集約契約140件で空結果・lane欠落/重複・起動/timeout・不完全logを拒否し、compact全体の失敗を保持する。

- Task 8.1完了: 英日README・言語仕様・steeringを実装へ同期し、旧specの委譲はroadmapで読み替えた。snapshot91件と先行3修正を維持。Windows残検証はfloat READMEへ集約し、設定/実測/CI/正式認定を区別する。

- Final remediation 1完了: 最終統合検証で見つかった変異harnessのCRLF誤拒否を修復。比較値だけを正規化しraw証拠を保持、20 synthetic契約と全16構成で検証、独立レビューAPPROVED。正式Windows float認定の不足とは別のLOCAL修復。

- 最終assessment: 独立レビューAPPROVED（判定の正確性のみ）。LOCALは修復済み、必須full suiteは12/14成功・exit1のためNO-GO / FEATURE_GO NOT_VERIFIED。task8.2とgroup8は未完了を維持し、上流Windows検証後に再判定する。
- 再判定（2026-10-03）: 最終版のWindows標準検証14/14段成功、harness変更の独立レビューPASSにより GO。判定後のレビュー指摘への修正は独立レビュー未実施（`validation.md`の「最終版の変更」）。task 8.2とgroup 8を完了にした。release承認と人間のレビューは別工程。
