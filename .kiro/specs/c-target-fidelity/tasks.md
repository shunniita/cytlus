# 実装計画

2026-09-12のdesign承認と実装開始指示に基づく。番号順に実装し、各項目を独立レビューと現行コードの検証後に完了にする。

- [x] 1. 浮動小数の確定値と四則計画を検証済み入力へ接続する
  - suffix付き、文脈付き、既定型のliteralを、既存の厳密値域検査後に元字面から直接丸める。保留式のmergeと確定時にも内部の全四則位置を保持する。
  - 意味解析の記録と検証済み入力の公開境界を統合し、診断のある入力の部分結果を外へ出さない。
  - 中点前後・二重丸め反例・normal/subnormal/zero・unary・保留mergeの型と固定bits、全演算位置をRust testで確認する（T3）。
  - _Boundary: 統合 — FloatTyping、SemanticModel、ValidatedProgram、共有typesと同モジュールtest_
  - _Requirements: 1.1, 1.2, 1.5, 1.7, 2.1, 2.2, 2.3, 2.4_

- [x] 2. 確定したliteralの値を全使用位置で保存するCを生成する
  - 型付きhex定数の描画を生成へ接続し、ASTのf64値を使う旧描画を除く。符号は元のunary式に保持する。
  - 比較6種・call/return/代入/struct/配列/index・unary文脈を確認し、2.6比較、直接丸め反例、negative zeroが固定oracleへ一致する生成Cを実行する（T4）。
  - _Boundary: 統合 — FloatCEmitter、CExpressionEmitter、literal回帰testと当該snapshot_
  - _Depends: 1_
  - _Requirements: 2.5, 2.6, 3.3, 3.4, 3.13, 3.15_

- [x] 3. 加減乗算の演算境界を型別helperで保存する
  - 使用する型と演算だけの名前割当とhelper描画を生成へ接続する。設計の独立したvolatile保存と読出しを維持し、加減乗算のraw経路を削除する。
  - 生成Cの局所testとsnapshot、既存runner回帰で、使用helperの型と独立した保存・読出し、nested式の接続を確認する。T5–T7の完全なruntime oracleは項目7で検証する。
  - _Boundary: 統合 — FloatCEmitter、CNames、CExpressionEmitter、四則回帰testと当該snapshot_
  - _Depends: 1, 2_
  - _Requirements: 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 3.10, 3.11, 3.12, 3.13, 3.14, 3.15_

- [x] 4. 除算を左から右へ一度ずつ評価しzeroで停止する
  - 関数局所の除算一時変数を整数のものと位置順で合併する。元の式位置に順序付けを置き、左右評価完了後に±zeroを検査し、shared trapへ接続する。
  - 生成Cの局所testとsnapshot、既存runner回帰で、comma lowering・局所temp・zero guard・shared trapの接続を確認する。T5–T7の除算oracleは項目7、T8の独立process/traceによる完全検証は項目8で行う。
  - 整数/cast/float併用でもtrapが1定義であり、float raw四則経路が残らないことを確認する。
  - _Boundary: 統合 — FloatCEmitter、CNames、CExpressionEmitter、既存runtime利用、除算回帰testと当該snapshot_
  - _Depends: 3_
  - _Requirements: 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 3.10, 3.11, 3.12, 3.13, 3.14, 3.15, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.8, 4.9, 4.10, 4.11, 4.12_

- [x] 5. 式の形と文脈に基づいて必要な括弧だけを生成する
  - 設計の小さい描画結果と有限な優先順位・結合・warning規則へ全再帰描画を移す。旧fallbackを残さず、initializerは専用生成に保持する。
  - 全現AST演算子の親子・左右とcall/assign/condition/member/index/initializerを検証する。comma引数保護、unary token分離、トップ比較条件の外括弧1組、値と副作用保存を確認する（T9）。
  - _Boundary: CExpressionEmitter、括弧回帰testとsnapshot_
  - _Depends: 4_
  - _Requirements: 5.1, 5.2, 5.3, 5.4_

- [x] 6. Unit typedefを削除して既存の型と名前予約を保持する
  - typedefからUnitだけを削除し、組込み予約と実際に生成する型名の分類を分離する。void変換、field Unit受理、他のinclude/typedefとscope別受理を維持する。
  - manifestと予約分類の双方向test、Unit return/省略return/call、既存名前testとsnapshotで結果を確認する（T10）。
  - _Boundary: PreludeManifest、CNames整合test、codegen testとsnapshot_
  - _Depends: 5_
  - _Requirements: 6.1, 6.2, 6.3, 6.4_

- [x] 7. 丸めと特殊値をruntime入力で検出する認定fixtureを用意する
  - 既存のcompiler/C23/FMA設備を確認し、生成Cyan関数を測定する共通fixtureと入力注入harness、固定bits/分類/sign/bool oracleを用意する。形式条件も個別に観測する。
  - T5はconstantとruntimeを両方、T6/T7はoptimizerが見通せないprocess入力で実行し、subnormal入力・結果・half-minimumを分ける。
  - volatile保存だけを除いたFMA陰性対照が失敗することを確認できるrunnable testを置く。通常構成と校正構成を分離する。
  - _Boundary: TargetQualificationの数値fixture、harness、oracleとtest専用calibration_
  - _Depends: 2, 3, 4, 5, 6_
  - _Requirements: 1.3, 1.8, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 3.10, 3.11, 3.12, 3.13, 3.14, 3.15_

- [x] 8. 除算順序と停止を独立processで観測する認定fixtureを用意する
  - 共通fixture/harnessを再利用し、生成Cの到達traceで左1回→右1回→検査を確認する。test trapとproduction trapを別々に実行し、停止以降の不実行をstdout bufferの消失から推定しない。
  - T8のnested停止・短絡・loop・分母±zero・丸めzero・分子特殊値・profile・停止入口の置換不能をtest ID別の固定oracleで判定する。
  - _Boundary: TargetQualificationの停止fixture、trace/独立process oracle_
  - _Depends: 4, 7_
  - _Requirements: 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.8, 4.9, 4.10, 4.11, 4.12_

- [x] 9. 全16構成を検証して完全な候補recordを作るrunnerを実装する
  - 既存command captureを再利用し、gcc/clang×C99/C11/C17/C23×O0/O2と別FMA校正を実行する。compiler不在/失敗/timeout/欠損は成功にしない。
  - 設計のidentity/compiler/build/runtime/evidence/resultを保存し、全hash、順序付き全引数、影響環境、期待/実測/終了/log/再現commandを記録する。qualified/unverified/nonconformingを区別する。
  - 新run-idの候補だけへ書き込み、失敗時にも根拠を残し既存recordを保存することを自動testで確認する。
  - _Boundary: TargetQualificationのrunnerとrecord生成test_
  - _Depends: 7, 8_
  - _Requirements: 1.3, 1.4, 1.8_

- [x] 10. 掲載済みrecordを検査して標準検証へ接続する
  - release検査は掲載directoryを列挙し、完全16組・重複構成・必須field・source/生成物hashを検査する。15組/欠損/失敗/timeout/空結果/部分書込み/重複/古いsourceの陰性testを通す（T1/T2）。
  - 認定runnerを標準検証へ接続し、既存snapshot/arithmetic/gcc/clang E2Eを維持する。全16構成・校正は候補recordをtarget/test-logsへ作る検証に限定し、標準検証・CLI smokeの現行コードの結果を確認する（T11）。掲載recordの作成やrelease判断を完了条件に含めない。
  - 必須環境や証拠が足りなければfeature GOを出さない。全体独立レビューと認定証拠掲載判断は実装task外の最終工程で行う。
  - _Boundary: 統合 — TargetQualification release検査、標準test runnerと検査test_
  - _Depends: 1, 2, 3, 4, 5, 6, 7, 8, 9_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 3.10, 3.11, 3.12, 3.13, 3.14, 3.15, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.8, 4.9, 4.10, 4.11, 4.12, 5.1, 5.2, 5.3, 5.4, 6.1, 6.2, 6.3, 6.4

## Implementation Notes
- designは7a8a8efの版をユーザーが承認。tasks生成と実装は同じ指示による明示許可として記録する。
- 既存Windowsのcompiler/C23/FMA設備はdesign probeで確認済み。新SDKやcrateを導入しない。
- 独立Claude Code作業はinteger-shift-semanticsのspec草案のみ。共有src/tests/steering/Git index/commit/MCP再索引は編集しない。
- 既存の全配列代入は型検査を通り不適法なC brace代入を生成する。Task 5では専用initializer経路へ接続し受理と出力を保持した。配列値の受理境界の修復は本spec外。
- FMA校正は承認probeと同じくraw runtimeの融合を必須とする。originalはconstant/runtime両方の丸め結果を検査し、raw constantの正zeroも補助観測として記録する。
