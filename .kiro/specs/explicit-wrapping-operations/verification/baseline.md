# 変更前の検証基準（タスク1）

## 比較元

- コード: `src/`、`tests/`、`Cargo.toml`、`Cargo.lock` が `main` の `b40c1ff` と同一の版。実測したコミットは `ewo/design` の `7b8d50a`（`b40c1ff` との差分は `.kiro/specs/explicit-wrapping-operations/` の文書だけ）。
- 同一であることは `git diff --quiet b40c1ff HEAD -- src tests Cargo.toml Cargo.lock` の終了コード0で確かめた。
- 後続タスクの差分は、この版の `src/` と `tests/` に対する行単位の差分で検出する。

## 標準検証セット

- コマンド: `pwsh -NoProfile -File tests/run_compact.ps1`（直列実行）
- 実行: 2026-10-08 15:50Z〜16:04Z（UTC）
- 終了コード: 0
- ログ: `target/test-logs/20261008T155034245Z-68cdc221fcf54b57bb6030316ed3e445`（ローカルのみ。`target/` はリポジトリに含まれない）

| 段 | 結果 | 件数 | 所要時間 |
|---|---|---|---|
| rust | ok | passed 882、failed 0、ignored 0 | 7.9s |
| snapshot | ok | 91／91 | 2.9s |
| arith | ok | 3416／3416 | 65.5s |
| gcc-e2e | ok | 91／91 | 24.5s |
| clang-e2e | ok | 91／91 | 20.1s |
| gcc-e2e-o2 | ok | 91／91 | 24.7s |
| clang-e2e-o2 | ok | 91／91 | 21.4s |
| gcc-e2e-c23 | ok | 1／1 | 0.9s |
| clang-e2e-c23 | ok | 1／1 | 0.8s |
| contract | ok | 1／1 | 8.1s |
| order-contract | ok | 140／140 | 5.3s |
| order | ok | 4／4 | 113.7s |
| float | ok | 18／18 | 372.7s |
| float-release | ok | 43／43 | 180.1s |

arith の3416件は、92 helper・854行を C11 × gcc／clang × O0／O2 の4構成で実行した件数である。

## 実行環境

- OS: Windows 11 Home 10.0.26200
- gcc 16.2.0（MSYS2 Rev3）、clang 22.1.8（MSYS2）
- cargo 1.98.1、rustc 1.98.1
- PowerShell 7.6.6

## 後続タスクで許す既存テストの変更

設計が指定したものに限る。具体的には、arith harnessの92→136 helper化に必要な演算の配列・分岐・件数・名称・説明の更新と、4.2が一時的に固定した「`wrapping_neg` は未定義の関数」とするassertionの4.4での置き換えである。既存の入力・assertion・期待値の削除や緩和は認めない。
