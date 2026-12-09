# C11/C23 CI更新の検証記録

## 対象と許可

ユーザーの「CI設定を修正しておいてください。ついでに文書もそれに合わせておいて」に基づく更新。
CI更新と文書整合への指示を、shiftの実装開始、設計全体の再承認、タスク承認へ拡張しない。
旧承認原本は変更していない。

## 変更

- Ubuntu 24.04に固定し、同梱GCC 14 / Clang 18をジョブ専用PATHで明示する。
- `-std=c23`の受理と`__STDC_VERSION__ > 201710L`を必須にする。未対応をSKIPしない。
- 全E2Eと算術harnessをC11/C23 × gcc/clang × O0/O2の8構成で検証する。
- 算術runnerのStd引数の既定はC11。規格版を実際のコンパイル引数とバイナリ・ログ名へ渡す。
- C99/C17の予約名検証を維持し、C23の予約名検証は全件レーンに含める。
- `target/test-logs/`を失敗時もartifactへ保存する。
- README、steering、設計・調査・タスク案・承認範囲の記録を合わせる。

## 実測

手元のWindows、PowerShell 7.6.6、GCC 16.2.0、Clang 22.1.8で検証した。

| 検証 | 結果 |
|---|---|
| 算術harness C11/C23・8構成 | 136行 × 8 = 1,088 PASS、FAIL 0、SKIP 0、終了コード0 |
| C23全E2E gcc/clang × O0/O2 | 各64件、計256 PASS、FAIL 0、SKIP 0、終了コード0 |
| 最終CIのC23プローブ | gcc/clangともC23を受理し、同じソースをC11/C17で拒否 |
| workflowのYAML、Bash、PowerShellとrunnerの構文 | 成功 |
| 既存テスト出力契約 | 1 PASS、終了コード0 |

算術の完全ログは `target/test-logs/arith/20260916T221343173Z-22252/`。
E2Eのログ・終了コードと最終プローブ・構文検査結果は `target/ci-c23-validation/`。
CIと手元のコンパイラ版・OSは異なる。GitHub ActionsでGCC 14 / Clang 18を使った実行は未確認であり、push後のCI結果で確認する。
shiftは未実装なので、現在の44ヘルパ・64ケースの成功をshift実装の成功とは扱わない。
Rust実装・既存fixture・期待Cは変更せず、標準検証全体の重複実行は行っていない。

## 独立レビュー

interrogateの同じrubricと品質観点で3モデルが読み取り専用レビューを実施した。

| モデル | 初回 | 修正後 |
|---|---|---|
| gpt-5.6-sol | 指摘なし | 指摘なし |
| gpt-5.6-terra | GCC 14のマクロ値に最終規格値を要求する誤り | 指摘なし |
| gpt-5.6-luna | 同上 | 指摘なし |

GCC 14公式文書を照合し、202311L以上という誤った条件を、C17以前を拒否する条件へ修正した。
CI実機での成功をこの静的レビューの結果に含めない。

## CI更新時点の対象ハッシュ

CI更新時点のUTF-8実ファイルのSHA-256。後日の設計・タスク承認には流用しない。現在の承認対象はspec.jsonとapproval/revision.mdを参照する。

| 対象 | SHA-256 |
|---|---|
| `.github/workflows/ci.yml` | `00e27fd0448276dfe8dc1afd8c403a2651c63552db874b9d5f1f45b6bace5f6f` |
| `tests/arith/run_arith.ps1` | `e85c5e15c76160dee51b6c4fc29cd41bc6083826121441e9be8fb64f44da22af` |
| `.kiro/specs/integer-shift-semantics/design.md` | `17b11aaac372e3bc0881de73c752b94a2d8d36eb0462375ece20ae88fb881728` |
| `.kiro/specs/integer-shift-semantics/tasks.md` | `32e5c8429133291d8e6207cc683d0bfe5450a761bde3256986ecb8bf9cdfb5cf` |
