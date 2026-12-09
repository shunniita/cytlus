# Task 4補修: move自己代入の標準C出力

## 対象と設計補足

開始版は`ff7c31ae0d5989fd100208aabbc428d384a6e7aa`。task 5.1の実行matrixで、有効な`y = y`の生成CがClang 23.1.3の`-Wself-assign`により失敗した。[task 4](task-4.md)のC統合へ戻り、要件2.4、2.5、2.6、3.1、3.4、3.6、6.1、6.4、6.5に対応する限定修正を行った。別taskの`tests/moves/`8ファイルは全hashと内容を保持した。

既存の構文上の入力確認で、左右がIdentifier、宣言rootが同じ、型がmoveという代入位置を収集する。return後やdefer内も含む。不完全な関数ではdiscard位置とともに収集結果を取り消す。SemanticModelとValidatedProgramの内部照会を通し、codegenで右辺を`((void)0, RHS)`に包んで既存の代入処理へ渡す。RHS評価とstoreは一度ずつ保持し、所有状態遷移・参照の制限・defer保護は変更しない。

固定版design.mdの概念図にある`MoveCheck { discarded_values }`へ、同じ寿命と破棄契約のprivateな`self_assignments: Vec<Span>`を追加した。これは厳格C警告下でも既存の自己代入契約を実現するための設計補足である。この補足を今回のレビュー対象とし、以前の設計承認を新しい記述へ流用していない。元の設計文書と承認hashは保存する。公開API、依存、所有状態のruntime flag、heap、自動解放は追加しない。

## 対象版と証拠

完全ログは`target/move-types/self-assignment-fix/`。patchのSHA-256は`f06919a2372e746d002a3c915df6c859efd2639fd001eabe0ec26c4c29048e6c`。527入力のmanifestは`83167f3bab013f8bf6799d5c1ac5d3ff811f799620800d6ca961dcbdfe84035e`。実行binaryは`10b0360423ccb53f48bf7d69672ea321740e82afd4099b56a8fd3b4d860b7fb0`。

| file | 検証時の実bytesのSHA-256 |
|---|---|
| `src/codegen/sequencing.rs` | `424f2516b34492e63b05799855809b601f4015b90a089f710190f08fe1ec88f0` |
| `src/semantic.rs` | `0a424e0f945196b050e6c14e3799487eb4de4b8938404aa0ba8ba9e577159b99` |
| `src/semantic/moves.rs` | `c9166934d7f335b426e55609d3230a128fa7679648a46b73ac2cd659a56fc336` |
| `src/semantic/moves/flow.rs` | `d15fa29537887de4553b953ad228a89ddda0911078cecf6bdb4c7a79264cf5ee` |
| `src/validated.rs` | `03f99aa4377c65b48f140d72e93ca125eae57484917606121308bb9c402f239e` |
| `tests/move_types.rs` | `e01754906c360b18ee64286424c10875e5d51825ab2c4ce00edfd998aa9e4855` |

| check | 結果 | 記録 |
|---|---|---|
| production前の回帰RED | cargo exit101、Clang exit1、`-Wself-assign` | `red-self-assignment-clang/` |
| `cargo test --test move_types` | exit0、74成功 | `contract/` |
| `cargo test --all-targets` | exit0、27群1,375成功、失敗/無視0、flow unit 13成功 | `all-targets/` |
| fmt / clippy / build / diff-check | 全exit0 | 各command名のdirectory |
| 通常生成C | 122例×両profile244比較、defer2比較、copy自己代入2比較で終了値/stdout/stderr不一致0 | `*-generation-comparison.json`, `generation-comparison.json`と対応する完全ログ |
| 新runtime回帰 | Clang C99 O0、両profileで3入力の値と6イベントが一致 | `runtime-final/`, `runtime-manifest.json` |
| move matrix | exit0、16構成×両profile×28ケース、896 actual runs成功 | `target/test-logs/moves/20261110T202026219Z-9384/` |
| 負対照 | exit0、値だけ・traceだけの変異を両方検出 | `target/test-logs/moves/negative-20261110T202127756905Z/` |
| 親の証拠照合 | exit0、527入力、8除外file、patch逆適用、248比較、896実行と902観測を実ログで照合 | `parent-audit.py`, `parent-audit.json` |
| 親の追加CLI | 16/16成功。受理3・拒否5入力を両profileで確認 | `parent-probes.py`, `parent-probes/` |

REDのtest sourceは後から採取したが当時の入力hashと一致する。production5fileはimmutable HEADから後で再構成し、当時のhashと一致する。事前の物理backupとは区別して記録した。最初のfixtureは既存defer-shadow制限に触れたため登録順を合法化してから本来のREDを保存した。親の追加CLIでは参照自己代入が左辺置換と右辺移動の二違反になることを確認し、最初の一律一診断という監査側の仮定を訂正した。

Rust/Cargo 1.99.1、GCC 16.2、Clang 23.1.3、cccc 1.8.0を使用。ccccの同7file前後は789→797関数、parse error 0→0、認知合計954→969、循環合計1592→1610、最大50/43不変。`check_expression_inputs`は27/19→30/22、`render_assignment`は0/1→1/2。table/JSONのcommandとexit0を保存した。

## Review Verdict
- VERDICT: APPROVED
- TASK: 4-self-assignment-fix
- MECHANICAL_RESULTS:
  - Tests: PASS。上記の完全ログを再利用し、親が入力と実出力を直接確認。追加CLIのみ新規実行。
  - TBD/TODO grep: CLEAN。6変更fileのTODO/TBD/FIXME検索は一致なし。
  - Secrets grep: CLEAN。6変更fileの鍵形式候補検索は一致なし。
  - Static checks: PASS。fmt/clippy、cccc、diff-checkと最終入力が一致。
  - Boundary: WITHIN。task 4のC統合と必要な回帰だけ。
  - Boundary audit: CLEAN。通常copyのC出力を保持し、別taskの8fileを除外。
  - RED phase: VERIFIED。実生成Cの厳格Clang失敗をproduction前に確認。
- FINDINGS: 必須修正なし。通常copy自己代入の既存Clang警告は要件6.4により対象外。
- REMEDIATION: なし。
- SUMMARY: 有効なmove自己代入を標準Cで受理し、既存の所有診断・非move出力を保持した。

新規native reviewerと既存reviewerの再起動はhostのagent thread limitにより利用できなかった。kiro-implのmanual fallbackに基づき、実装者とは別actorである親が直接レビューしたが、fresh contextではない。debug担当を実装へ再利用したことも含め、この制約を残す。graph世代`2026-11-10T20:17:39Z`の7pathはmetadata_changedのため実sourceで補完した。heuristicなcaller記録を網羅的証拠としない。

`agy:reviewer`によるGemini 3.8 Flash Mediumの補助レビュー（job `review-mwb54lzv-0a7ab39c`）は`approve`。critical/high/medium/lowの指摘なし。`.exe`名とtask名を含む出力先へのnitは実害がなく既存配置に沿うため採用しない。新規テストを実行していないという制約を含む原文を`target/move-types/self-assignment-fix/agy-review.md`に保存した。この補助意見をnative品質判定の代行とは扱わない。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: FIX
- CLAIM: 有効なmove自己代入のClang失敗を修正し、関連回帰を通過した。
- EVIDENCE: 上記の対象patch・実行binary・527入力・完全ログ・親レビュー・追加CLI。
- GAPS: fresh nativeレビューは未実施。標準14段、全44AC対応、feature独立統合レビューはtask5.2/6に残る。
- NOTES: task5.1のfixture自体の完了は別に判定する。正式承認・FEATURE_GO・merge・releaseは保留する。
