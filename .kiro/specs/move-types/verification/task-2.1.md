# Task 2.1: 直線処理の所有状態

## 対象と結果

開始版はcleanな`3972d3a5e9f052d9c18ef6367a488771f9bf3721`。[タスク2.1](../tasks.md)のMoveFlow・MoveDeclarations、要件2.1〜2.7・3.1〜3.4・4.7・6.5の担当範囲を検証した。正式承認は保留している。

型検査の後で、宣言spanを使って束縛の利用可能性を追跡する。初期化・代入右辺・値引数・return・field初期値・式文でmove値を消費し、可変local全体への代入では右辺の評価後に利用可能へ戻す。copy fieldの読書きを許し、移動後使用、部分move、move field置換、右辺や添字の評価でrootが消費された後のアクセスを拒否する。既存の可変性診断は維持する。

所有検査は既存の名前・型・呼び出し先・参照の解決表を読み、新しい名前scopeや型推論を作らない。解決情報が不完全ならその関数の所有診断を破棄し、独立した正常な関数の検査を続ける。`src/semantic.rs`で型検査と参照検査の後、診断の集約前に接続した。

**このタスクは直線関数の中間実装である。** if・短絡・while・for・deferを含む関数は所有検査の結果だけを関数単位で除外する。分岐を逐次実行とみなす代替処理は置かない。既存言語は内scopeでだけshadowingを許すため、要件4.7は型付け済みの実fixtureの内blockを直接検査し、宣言spanの区別と外側の状態保持・内側の除去を確認した。分岐全体の所有検査はtask 2.3、deferはtask 3で統合する。

| file | 検証時の実bytesのSHA-256 |
|---|---|
| `src/semantic.rs` | `f5e915fc97409164df26199b13ace5b5beac4fcffb0bf006d703db15b3580393` |
| `src/semantic/moves.rs` | `56a9c5798acdd5b2aa2b3622509c59dcb4e4520588f6c6bda72c442e1ec6875a` |
| `src/semantic/moves/flow.rs` | `fad7e5be57680c95fa0aa66cfe50161978a2bbbbd18999047c6b8ead3c33229c` |
| `tests/move_types.rs` | `a053cf44eedc0fff504844cab054f2ffae411088cdfc6e030d7bc3315b3b679c` |

新規flow.rsを含む`target/move-types/task-2.1/task-only.patch`のSHA-256は`f53cd8e58c08dc479f13c7d69aa787afa2d19e896194556787c7f879b13cdf7c`。全Rust検証の入力manifestは`224dc4041b4fb647e3f8c29c756fd117d3ac5b1c6e086e0e75d717adcc6bbd23`。

## 実行証拠

完全ログ・command・入力hash・終了コードは`target/move-types/task-2.1/`に保存した。Rust/Cargo 1.99.1、cccc 1.8.0。既存のGCC/Clang環境を使い、検証プロセスだけでPATH先頭に`C:/msys64/ucrt64/bin`を置いた。

| check | 結果 | 記録 |
|---|---|---|
| 校正後RED: `cargo test --test move_types` | exit 101、25成功/5失敗。所有拒否が未実装 | `red-corrected/` |
| 最終契約: 同上 | exit 0、33成功 | `targeted-final/` |
| flow unit | exit 0、2成功。型付け済みshadowingと解決記録欠落時の回復 | `flow-unit-fixed/` |
| `cargo test --all-targets` | exit 0、27群・1,323成功、失敗/無視0 | `all-targets/` |
| `cargo fmt --check` | exit 0 | `fmt/` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `clippy-first/` |
| `git diff --check`と新規file確認 | exit 0、末尾空白・競合markerなし | `diff-check/`, `summary-final/` |
| cccc `--no-cache --table`とJSON | 全exit 0、解析エラー0 | `cccc-before-*`, `cccc-after-*`, `cccc-new-*` |
| 開始版binaryとの生成C比較 | 122例×両profileの244比較、終了コード・stdout・stderrの不一致0 | `generation-comparison.json`, `generation/` |
| 親agentの証拠照合 | exit 0、514入力の不一致0、patch逆適用検査成功 | `parent-evidence-audit.json` |
| 独立reviewerのCLI反例 | 6件成功。受理2件exit 0、拒否4件exit 1・各1診断・C不出力 | `reviewer/probes.json` |

最初のREDには正常fixtureでPairをHandle用関数へ渡す型誤りが含まれた。そのfixtureを修正し、実装前にREDを再実行した。期待する所有規則は弱めていない。flow unitの最初のコンパイル失敗はテストhelperの借用期間を修正した。途中版のログは保存し、最終版と一致する上表だけを完了の根拠とした。`git diff --no-index --check NUL flow.rs`のexit 1は新規fileの差分を示し、空白エラーはなかった。

ccccは同じ3つの既存file・設定・版で458→472関数、解析エラー0を確認した。新規flow.rsは変更前に存在せず、変更後32関数・解析エラー0。最終4fileは計504関数で、`check_expression`の認知的/循環的複雑度は23/21。ASTの式を振り分ける責務を確認し、指標だけのための分割は行っていない。

親は最終11チェックの全入力manifestと現在の514ファイル、比較binary・全入力・全stdout/stderrのhashを照合した。比較の開始版binaryはtask 1.2の最終binaryとも一致する。完了記録の更新は文書のみで、検証対象のコード・テストは変更していない。

## 独立レビュー

fresh native reviewerが固定差分・要件・設計・対象ログを読み、入れ子projection、一時値、添字内消費、copy field、return後の反例6件を追加確認した。括弧はASTへ残らず、副作用を持つ式の取りこぼしはなかった。必須修正なし。原記録は`target/move-types/task-2.1/reviewer/review.md`。

## Review Verdict
- VERDICT: APPROVED
- TASK: 2.1
- MECHANICAL_RESULTS:
  - Tests: PASS（最終ログを再利用、独立CLI反例6件を追加）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 必須修正なし。
- REMEDIATION: なし。
- SUMMARY: task 2.1の直線処理と回復の中間境界内で独立レビューに合格した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: move-types task 2.1のみ。shadowingは型付け済み内blockでの検証。
- EVIDENCE: 上表の実行結果、514入力と生成C比較の実データ照合、4ファイルのhash、task差分、fresh native独立レビュー。
- GAPS: 参照越しの所有流出・置換と同call競合はtask 2.2、制御合流は2.3、deferは3、discardのC表現と全回復/module統合は4。標準14段とmove実行matrix、feature統合レビューは後続。
- NOTES: FEATURE_GOではない。正式承認・公開・merge・releaseは保留。次はtask 2.2。
