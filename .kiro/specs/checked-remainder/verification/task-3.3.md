# 3.3 既存機能の回帰と独立統合レビュー

標準検証を実行した版は `1d226a4c0ceeca589d2ab3eb07c0811a1d4e9283`。統合レビュー対象は `bdae64f` と[受入表](../acceptance-tests.md)および本記録。標準検証の対象版から `Cargo.toml`、`Cargo.lock`、`src/`、`tests/`、`tools/` に差分がないことを確認した。

| 検証 | 結果 |
|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | Windows標準14段終了0。Rust 1,577件、snapshot 122件、整数演算9,564件、float 18件、float-release 47件。 |
| 専用生成C | 32構成・544観測。構成ごとにi8/u8各65,536組を照合。剰余だけの32構成は停止入口なし。公開名で64ビット1,424件も8構成で照合。 |
| 既存機能の関連回帰 | 標準型160、加算480、減算と符号反転768、乗算512、除算544、モジュール198、ジェネリック832、タグ付きunion 1,408観測。非ジェネリック互換比較636観測、文書2組、fmt、clippyも終了0。 |
| 開始版との照合 | `e586154` に対し、標準型・加算・減算と符号反転・乗算・除算の両profile生成C10本がバイト一致。通常・折り返し剰余を含む従来入力44観測の生成C・診断・終了値も一致。 |
| 6演算の併用 | 単一の入力で加算・減算・符号反転・乗算・除算・剰余を順に使い、それぞれの失敗も照合した。C99の8構成で終了42、停止入口なし。 |
| CIの設定と保存 | 全32構成の実行を接続し、6変異を拒否。ログ1,850ファイルを圧縮・復元し、全件のSHA-256が一致。 |

標準検証の原本は `target/test-logs/20261120T214053253Z-7d8209277d8e4cafa2eef4c7b2e1514b/`。コマンド、終了値、対象版、入力とコンパイラのハッシュ、関連回帰と比較結果は `target/checked-remainder/integration/`。13要件、承認済み3文書と原本を `audit.json` で照合した。[専用検証](task-2.2.md)・[CIの設定と証拠](task-3.2.md)

GitHub Actionsのブランチ実行と実機bare-metalは未確認。リモート照会の原本は `target/checked-remainder/integration/{remote-readback.stdout,remote-checked-runs.stdout}`。正式承認と公開は保留している。全タスクの記録後に `kiro-validate-impl` で機能全体を判定する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.3
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段、関連回帰13項目、専用544観測、追加1,424件、旧生成Cの比較が成功した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。承認済み3文書、コンパイラの実体、生成入力の同一性、13要件と参照先を照合した。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。標準型、同梱版の直接import、内部Divの呼び出しと通常の名前割当てを使用する。
  - RED phase: VERIFIED。未定義診断、固定値・副作用の対照入力、CI変異の記録を参照。
- FINDINGS: 修正必須の指摘なし。独立Codexレビューで原本を確認した。6演算の併用と各失敗条件もC99の8構成で確認した。
- REMEDIATION: なし。
- SUMMARY: 統合レビューが完了した。機能全体の判定に進む。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段、専用32構成544観測、停止入口なし32構成、64ビット追加1,424件の8構成、関連回帰13項目が成功した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Smoke boot: PASS。6演算を使う単一入力を、停止入口なしで両profileの8構成で実行した。
- INTEGRATION:
  - Cross-task contracts: 同梱版の識別、標準型、型推論・評価順、内部Divと通常の名前割当て、CI保存が整合。
  - Shared state consistency: コンパイルごとのモジュールへ必要なDivとRemを登録する。
  - Boundary audit: CLEAN。通常の呼び出し計画とC生成を使う。
- COVERAGE:
  - Requirements mapped: 13/13
  - Coverage gaps: なし。
- DESIGN:
  - Architecture drift: なし。
  - Dependency direction: 同梱版の確認、型検査、通常の関数呼び出しへ進む。Remは同じモジュールのDivを使用する。
  - File Structure Plan vs actual: 一致。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。全7タスクを完了した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: `checked-remainder` のローカル機能検証に合格した。
- EVIDENCE: 全タスク、承認済み文書、13要件と実行原本を独立に照合した。コンパイラと入力の同一性、既存生成Cのバイト一致も確認した。
- GAPS: GitHub Actionsと実機bare-metalは未確認。正式承認と公開は保留。
- NOTES: 独立統合レビューの対象版と一致する範囲で技術的GOを記録した。
