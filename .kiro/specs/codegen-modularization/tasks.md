# Implementation Plan

- [x] 1. 基準commitと標準検証結果を記録する
  - planning成果物をcommitした後、production codeに未変更であることを確認し、そのHEADを比較対象として固定する。
  - 既存のcompact入口を逐次実行し、Rust test、snapshot、算術harness、gcc/clang E2E、C23名前安全lane、output contractの完全ログを保存する。
  - commit ID、基準検証集合、実行command、log directory、全step成功を検証記録へ残す。
  - production code変更前の再現可能なbaselineが存在し、失敗またはtimeoutが一件もない状態を完了条件とする。
  - _Requirements: 5.1, 5.3, 5.4, 5.5_

- [x] 2. codegenの責務をprivate child moduleへ分ける
- [x] 2.1 unit testをproduction codeと別の変更単位へ移す
  - 既存のinline test本文と期待値を別source fileへ移し、親には条件付きのprivate test module宣言だけを残す。
  - `codegen::tests::emit_arith_harness`の論理path、harness出力、既存のprivate項目を検査する経路を維持する。
  - Rustの全target testと完全修飾した算術harness testを実行し、次の抽出前に成功を確認する。
  - test内容やrunnerを変更せず、production codeとtest本体が別source fileにある状態を完了条件とする。
  - _Requirements: 3.4, 3.5, 4.1, 5.2, 5.4, 5.5_

- [x] 2.2 整数変換helperを独立したprivate境界へ移す
  - 整数変換のrange checkとhelper本文生成を専用source fileへ移し、検査付き演算とhosted停止処理を含めない。
  - 親が生成順序、確定済みhelper名、`CNames`を所有し続け、子は渡されたplanと名称から同じ文字列を返すだけにする。
  - 親から呼ぶ子entryだけを`pub(super)`にし、子から使う親補助はprivateのままにして、新しい公開APIや外部依存を追加しない。
  - Rust testとsnapshot検証を実行し、期待Cを更新せずに全件一致する状態を完了条件とする。
  - _Requirements: 1.1, 1.2, 1.4, 1.5, 1.6, 2.7, 2.9, 3.1, 3.2, 3.3, 3.6, 4.2, 4.5, 5.2, 5.4, 5.5, 5.6, 5.7_

- [x] 2.3 検査付き整数演算helperを独立したprivate境界へ移す
  - 検査付き加減乗除剰余と単項マイナスのhelper本文生成を専用source fileへ移し、castとhosted停止処理を含めない。
  - semanticで確定したplanだけを消費し、左右の単一評価、評価順序、入れ子の短絡、trap到達時点を変えない。
  - 親がhelper名と出力順序を所有し続け、必要な整数型補助だけをprivate module境界越しに利用する。
  - Rust testと算術harnessを実行し、gcc/clangの`-O0`/`-O2`ですべて基準結果と一致する状態を完了条件とする。
  - _Requirements: 1.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.10, 3.2, 3.3, 3.6, 4.3, 4.5, 5.2, 5.4, 5.5, 5.6, 5.7_

- [x] 2.4 hosted停止入口を独立したprivate境界へ移す
  - 現行のtrap entry文字列生成を専用source fileへ移し、依存関数の正本は既存のruntime dependency一覧に保つ。
  - trapの必要性、配置順序、呼出時点、`abort()`による非正常終了を変えない。
  - 将来用backend trait、handler選択、freestanding方針、公開差し替え機構を追加しない。
  - Rust test、snapshot、算術harnessを実行し、trapが必要な場合だけ従来位置に現れ、実行結果が一致する状態を完了条件とする。
  - _Requirements: 1.1, 2.7, 2.8, 3.3, 3.6, 4.4, 4.5, 4.6, 5.2, 5.4, 5.5, 5.6, 5.7_

- [x] 3. 公開境界、生成物、全標準検証を最終確認する
  - `CodeGenerator::new(&ValidatedProgram).generate()`、semanticからの依存方向、単一の名前割当、既存CLI/libraryの呼出方法が不変であることを確認する。
  - source fileごとの責務と可視性を監査し、declarator、expression、statementが追加分割されていないことを確認する。
  - compact入口を逐次実行し、全stepの結果をbaselineと照合して完全ログを検証記録へ残す。
  - snapshot更新、診断差分、標準出力・標準エラー・終了code差分、生成・実行結果差分、新規依存がなく、全標準検証が成功する状態を完了条件とする。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 2.10, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 5.3, 5.4, 5.5, 5.6, 5.7_
