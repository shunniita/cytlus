# Task 1.2: move型の分類とC境界

## 対象と結果

開始版はcleanな`b15614f8b10b0ed366da2e1f4f9bc3e02841ae26`。[タスク1.2](../tasks.md)のMoveDeclarations、要件1.1・1.2・1.3・1.5・1.6・6.3・6.4・6.5を検証した。工程進行は委任下の仮決定で、正式承認は保留している。

明示moveを含有するstructへ宣言順・moduleに依存せず伝播させる。local・field・引数・戻り値・参照先・castの配列型を検査し、入れ子では最内側の禁止配列を診断する。repr(C)とextern/exportのmove値は専用診断で拒否する。配列禁止から派生する一般ABI診断を抑え、別箇所の独立した違反は保持する。無効・欠落・循環する型と、その型へ依存するstructは所有検査に使える型から除外する。

対象は`src/semantic/moves.rs`、`src/semantic.rs`、`src/semantic/typing.rs`、`tests/move_types.rs`。所有状態の検査とC生成の変更は含まない。

| file | 検証時の実bytesのSHA-256 |
|---|---|
| `src/semantic.rs` | `543cbf4bb2d6b82ebb5e96836f04c83a4a7514ccfbe2b7b9bee60a19f4098f4e` |
| `src/semantic/typing.rs` | `ba3b096335d7c03010dc1740cab92940891c42394dcb6a302863295cb056ed67` |
| `src/semantic/moves.rs` | `8906b15659770f6bea2d8a5572162b573e51710abd86c50455a937d2ee347cde` |
| `tests/move_types.rs` | `ea12dace0b38aaded94727c6f328d7abd763c1737e3689690cda7adb21d7d0c3` |

新規ファイルを含む`target/move-types/task-1.2/task-only.patch`のSHA-256は`4a6c65c2242b7c3e3b0206e7ec92bd4538ee4cc456560e9d8e55d5ee542475e5`。全Rust検証の入力manifestは`e75f66fc9b4a2103cba1536340ad5869d36328bf282df3008a3603f9b8cb373f`。

## 実行証拠

完全ログ・command・入力hash・終了コードは`target/move-types/task-1.2/`に保存した。Rust/Cargo 1.99.1、PowerShell 5.1.26100.9711、GCC 16.2.0、Clang 23.1.3、cccc 1.8.0。検証プロセスだけでPATH先頭に`C:/msys64/ucrt64/bin`を置いた。

| check | 結果 | 記録 |
|---|---|---|
| 校正後RED: `cargo test --test move_types` | exit 101、16成功/7失敗 | `red-calibrated/` |
| 境界追加RED: 同上 | exit 101、22成功/2失敗 | `boundary-red/` |
| 最終 `cargo test --all-targets` | exit 0、27群・1,312成功、失敗/無視0。move_typesは24成功 | `all-targets/` |
| `cargo fmt --check` | exit 0 | `fmt-check/` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `clippy/` |
| `git diff --check` | exit 0 | `diff-check/` |
| cccc `--no-cache --table`とJSON | 前後ともexit 0、解析エラー0 | `complexity-baseline-*`, `complexity-after-*` |
| 開始版binaryとの生成C比較 | 122例×両profileの244比較、終了コード・stdout・stderrの不一致0 | `generation-comparison.json`, `generation/` |
| 親agentによる証拠照合 | exit 0、512入力の不一致0、patch逆適用検査成功 | `parent-evidence-audit.json` |
| 独立reviewerの追加反例 | 5件成功、各CLI exit 1、期待診断数一致、C不出力 | `reviewer/counterexamples.json` |

`boundary-green/`は途中版であり、最終版の根拠には使わない。現在の4ファイルと一致する`all-targets/`内の24テストを使う。親は最終検証群のmanifest、比較に使ったbinary・入力・全stdout/stderrのhashを照合した。完了記録の追記は文書だけで、上記のコード・テストを変更していない。

ccccは同じ1.8.0・設定で比較した。開始版に存在する3ファイルは829関数、追加したmoves.rsを含む最終4ファイルは860関数。新規ファイルの変更前値は存在しない。`validate_repr_c_structs`の認知的/循環的複雑度は17/11→19/13、`type_cast`は4/5→5/6。新規`MoveKinds::of`は9/6、`refresh_validity`は9/7。数値だけを下げる分割は行っていない。

## 独立レビュー

実装に参加していないfresh native reviewerが、上記baseline・task差分・要件・設計・実ログを読み、追加のCLI反例と複雑度確認を行った。配列literalは宣言型由来の期待型を必要とするため、注釈なしの推論による禁止配列の迂回はない。call結果・field経由、重複field、repr(C)の独立違反も確認した。必須修正・任意改善の指摘はなかった。

## Review Verdict
- VERDICT: APPROVED
- TASK: 1.2 / MoveDeclarations
- MECHANICAL_RESULTS:
  - Tests: PASS（最終ログを再利用、独立反例5件を追加）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 必須修正・任意改善の指摘なし。
- REMEDIATION: なし。
- SUMMARY: task 1.2の型分類と宣言制限は独立レビューに合格した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: move-types task 1.2のみ
- EVIDENCE: 上表の実行結果、512入力と生成C比較の実データ照合、4ファイルのhash、task差分、fresh native独立レビュー。
- GAPS: 所有フロー、標準14段と16構成のmove実行matrix、feature全体の独立統合レビューは後続タスク。
- NOTES: FEATURE_GOではない。正式承認・公開・merge・releaseは保留。次はtask 2.1で値の移動・再初期化・部分値の使用を検査する。
