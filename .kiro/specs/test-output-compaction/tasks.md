# Implementation Plan

- [x] 1. 共有process capture境界をcontract testから実装する
- [x] 1.1 stdout/stderrとexit codeを失わず取得するcapture primitiveを作る
  - success/failureの模擬commandを先に用意し、期待する保存内容とexit伝播が未実装状態で失敗することを確認する
  - file pathとargument listを分離してprocessを起動し、両stream、duration、log pathを明示的resultとして返す
  - success時にchild outputが呼出元へ漏れず、failure probeのstdout/stderr sentinelとexit code 7が保存結果へ残る状態にする
  - _Requirements: 2.1, 2.2, 2.5, 3.1, 4.3, 5.1, 5.2_
  - _Boundary: CapturedCommand, OutputContractTests_
- [x] 1.2 process開始失敗とlog保存失敗を明示的な結果にする
  - 存在しない実行fileと作成不能なlog directoryをcontract testへ追加し、例外や暗黙の成功で通過しないことを先に確認する
  - process開始前後の失敗を非0 exit、理由、可能なlog pathとして返し、呼出側が同じfailure表示経路を使えるようにする
  - log directoryは自動作成し、作成不能時は検証を開始せず非0で終了することを確認する
  - _Requirements: 2.2, 2.5, 3.1, 5.2, 5.4_
  - _Boundary: CapturedCommand, OutputContractTests_

- [x] 2. 既存oracle runnerの内部診断を保持する
- [x] 2.1 (P) snapshot runnerのbuild/transpile診断を失敗時だけ表示する
  - 既存case列挙、成功表示、差分、SKIP failure、update modeを維持する
  - buildまたはtranspileが失敗したとき、該当commandのstdout/stderrとlog pathが直接実行結果へ現れるようにする
  - 一時的なinvalid fixtureと必要なcompanionを作成してtranspile failureを発生させ、診断と非0 exitを確認した後に対象fileだけを必ず除去する
  - 直接実行で23件のcase別PASSと集計が従来どおり表示され、一時fixtureのexpectedをupdate modeが現在出力へ無条件更新することを確認し、検証後は既存expectedを事前byte列へ復元する
  - _Depends: 1.2_
  - _Requirements: 2.4, 3.5, 4.1, 4.2, 4.4_
  - _Boundary: SnapshotRunner_
- [x] 2.2 (P) E2E runnerのtranspile/compile/program診断を失敗時だけ表示する
  - 既存case列挙、期待exit、trap、成功表示、SKIP failureを維持する
  - build、transpile、C compile、program executionのいずれかが失敗したとき、該当commandのstdout/stderrとlog pathが直接実行結果へ現れるようにする
  - 一時的なinvalid inputで内部failureを発生させ、両streamの診断、log path、非0 exitを確認した後に対象fileだけを必ず除去する
  - gcc/clangの直接実行で各23件のcase別PASSと集計が従来どおり表示される状態にする
  - _Depends: 1.2_
  - _Requirements: 2.4, 3.5, 4.1, 4.4_
  - _Boundary: E2ERunner_

- [x] 3. compact入口を統合して標準検証を短い証拠へ変換する
- [x] 3.1 success summary parserをcontract testで固定する
  - Rustの複数test binary集計とsnapshot/E2Eの最終集計を表す成功・failure・parse不能のsampleを先に追加する
  - hard-codeした件数に依存せず、passed/failed/ignoredまたはPASS/FAIL/SKIPを構造化して返す
  - child exit 0でも期待するsummaryを解釈できない場合はreporting contract failureにする
  - _Depends: 1.2_
  - _Requirements: 1.2, 1.3, 2.3, 3.1, 5.1, 5.2_
  - _Boundary: CompactValidationRunner, OutputContractTests_
- [x] 3.2 4step orchestrationとfailure replayを接続する
  - Rust、snapshot、gcc E2E、clang E2Eを固定順で実行し、Rustには`--all-targets --no-fail-fast`を必ず渡す
  - success時は各step 1行とlog directory 1行の合計10行以内にし、per-test成功行とbuild進捗を表示しない
  - 途中のstepが失敗しても残りを実行し、失敗stepは両stream全文・exit code・log pathを、成功stepはcompact summaryを表示する
  - probe orchestrationで失敗後の継続、stdout/stderr sentinel、exit code、成功stepのcompact表示、全体非0を確認する
  - _Depends: 2.1, 2.2, 3.1_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 2.3, 2.5, 3.1, 3.2, 3.3, 3.4, 4.3, 5.1, 5.2, 5.4_
  - _Boundary: CompactValidationRunner, OutputContractTests_
- [x] 3.3 利用手順と実suiteの互換性を最終検証する
  - steeringへAI向けcompact commandとfull logの場所を追加し、CIと個別runnerの入口は変更しない
  - compact入口のfresh実行でRust全target、snapshot 23/23、gcc 23/23、clang 23/23、SKIP 0、全体exit 0を確認する
  - compact成功出力が10行以内であること、個別runnerは従来のcase別成功行を表示すること、snapshot update modeの無条件更新を一時fixtureで確認して検証後に既存expectedを事前byte列へ復元する
  - compiler source、fixture、expected C、既存CI、ユーザー編集中の他spec/roadmapに新しい差分が無いことを監査する
  - _Depends: 3.2_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2, 4.3, 4.4, 5.3_
  - _Boundary: CompactValidationRunner, SnapshotRunner, E2ERunner_

## Implementation Notes

- 各sub-taskは、task-local testのREDを確認してからGREENへ進める。
- `(P)`のsub-taskは依存task完了後に並行実装できるが、同じfileを編集しないことを確認してから開始する。
- 完了判定ではchild processのexit codeを正本とし、summary文字列だけで成功扱いにしない。
