# Requirements Document

## Introduction

Cyanの検証をAIエージェントから実行すると、成功した各テストの行が会話コンテキストを大量に消費する。一方、失敗時にはRust、Cyanトランスパイラ、gcc、clang、実行プログラムの診断が根本原因の特定に必要である。本機能は、成功時の観測を短い構造化サマリーへ圧縮し、失敗時の診断を失わず提示する共通のテスト入口を提供する。

## Boundary Context

- **In scope**: Rustテスト、snapshot、gcc E2E、clang E2Eの一括実行、成功出力の圧縮、失敗出力の保持と再表示、ログ参照、既存ランナー内部の診断保持
- **Out of scope**: コンパイラ本体の挙動変更、テストケースや期待値の変更、CIジョブ構成の統合、テストの並列実行、ログの恒久保存・外部送信
- **Adjacent expectations**: 既存のテストコマンド、SKIPを失敗とする規則、snapshot更新モード、完了判定に必要なfresh evidenceは維持する

## Requirements

### Requirement 1: 成功時のコンパクトな検証結果

**Objective:** As an AIエージェント, I want 成功した検証の結果だけを短く受け取りたい, so that 診断能力を保ったまま会話コンテキストの消費を抑えられる

#### Acceptance Criteria

1. When 標準検証セットを実行した各ステップが成功した, the Compact Test Runner shall ステップ名、成功件数、失敗件数、SKIP件数、終了コード、所要時間のうち取得可能な情報を1ステップ1行で表示する
2. While ステップが成功している, the Compact Test Runner shall 個々のテスト成功行と通常のビルド進捗を呼出元へ表示しない
3. When 標準検証セット全体が成功した, the Compact Test Runner shall 全結果とログ保存先を合計10行以内で表示する
4. The Compact Test Runner shall Rustテスト、snapshot、gcc E2E、clang E2Eを一つの入口から順に実行する

### Requirement 2: 失敗時の診断保持

**Objective:** As a developer, I want 失敗したコマンドの元出力を確認したい, so that 圧縮によって根本原因の証拠を失わずに調査できる

#### Acceptance Criteria

1. If 検証ステップが非0で終了した, the Compact Test Runner shall そのステップで取得した標準出力と標準エラーの内容を意図的に省略せず呼出元へ再表示する
2. If 検証ステップが失敗した, the Compact Test Runner shall ステップ名、終了コード、完全な保存ログの場所を表示する
3. While 一部のステップが失敗している, the Compact Test Runner shall 成功した他ステップについてはコンパクトな1行サマリーだけを表示する
4. If Rustのビルド、CyanからCへの変換、Cコンパイル、または生成プログラムの実行が失敗した, the corresponding test runner shall その失敗を起こした内部コマンドの診断を保持して表示する
5. The Compact Test Runner shall 成功・失敗にかかわらず各ステップの完全な取得出力を追跡対象外の生成物領域へ保存する

### Requirement 3: 検証ゲートの意味保存

**Objective:** As a reviewer, I want 出力を圧縮しても既存の合否判定が変わらないことを確認したい, so that 短い表示を誤った成功証拠として扱わずに済む

#### Acceptance Criteria

1. When 子ステップが終了した, the Compact Test Runner shall 表示文字列ではなく子プロセスの終了コードをそのステップの合否根拠とする
2. If いずれかのステップが失敗またはSKIPを報告した, the Compact Test Runner shall 全体を非0で終了する
3. When 全ステップが成功した, the Compact Test Runner shall 全体を0で終了する
4. The Compact Test Runner shall Rustテストを全targetかつ失敗後も残りを実行する既存の検証範囲で実行する
5. The Compact Test Runner shall snapshotおよびgcc・clang E2Eの既存ケース集合とSKIP判定を変更しない

### Requirement 4: 既存利用経路との互換性

**Objective:** As a maintainer, I want コンパクト入口を追加しても既存ランナーを直接利用できる状態を保ちたい, so that 人間向け実行とCIの運用を壊さず段階的に利用できる

#### Acceptance Criteria

1. When snapshotまたはE2Eランナーを直接実行した, the corresponding test runner shall 従来のケース別成功表示と最終集計を維持する
2. When snapshot更新モードを直接実行した, the snapshot test runner shall コンパクト入口の追加前と同じ更新処理を行う
3. The Compact Test Runner shall 新しい外部パッケージやサービスを要求しない
4. The Compact Test Runner shall 既存CIが直接呼び出す個別コマンドを引き続き利用可能にする

### Requirement 5: 圧縮契約の回帰検証

**Objective:** As a maintainer, I want 成功と失敗の両経路を自動検証したい, so that 将来の変更で静かにログが欠落したり冗長出力へ戻ったりすることを防げる

#### Acceptance Criteria

1. When 成功する模擬コマンドを実行した, the output contract tests shall 元出力が保存ログに存在し、呼出元にはコンパクトな結果だけが現れることを確認する
2. When 標準出力と標準エラーを出して失敗する模擬コマンドを実行した, the output contract tests shall 両方の識別可能な内容、元の終了コード、ログ場所が失敗結果へ現れることを確認する
3. When 現在の標準検証セットをコンパクト入口から実行した, the integration verification shall Rust、snapshot、gcc E2E、clang E2Eの件数とSKIPなしを確認する
4. If ログ出力先が存在しない, the Compact Test Runner shall 実行前に生成物領域内へ作成するか、作成不能を診断して非0で終了する
