# GitHub関連作業の結果（2026-10-12 JST）

この記録は今回の作業全体の追跡であり、他PRの静的確認を本機能のFEATURE_GO証拠へ混ぜない。

## 確認した公開状態

作業開始時にGitHub画面でopen issue 0件、open PR #31〜#35、#32/#34/#35はdraft、#36はmainへmerge済みと確認した。表示上の各open PRの2/2 checksは当時のheadに対する結果であり、今回作成したコミットのCIではない。終了時の再確認はブラウザー接続が利用できず、最新の公開状態は再取得できなかった。GitHub CLI認証も401のため使えなかった。今回のpush、PR編集、レビュー投稿、mergeは未実施。

## 各PRの対応

| 対象 | 今回の対応 | 残る判断 |
|---|---|---|
| #31 仕様・承認根拠 | 旧ハッシュの指摘が既に修正済みであることを再確認。追加変更なし | 人間レビュー・merge |
| #32 未使用警告の抑制削除 | `b40c1ff..3d5a697` のsrc/cnames.rsの3行削除を独立静的レビューしGO。下記build/Rust検証も成功 | 人間レビュー・draftの扱い・merge |
| #33 配列引数の検証状態 | 推定UTCのvalidated_atをvalidated_onとAsia/Tokyoへ修正。ローカル `4624599bd4920b36f1ff5ee1b6287b11dd580ca4`、独立レビューGO、JSON/diff確認成功 | 同remote branchへの公開、人間レビュー・merge |
| #34 折り返し演算の設計 | neg診断の旧指摘は解消済み。実装枝のtasks再確認PASS、古いNEEDS_FIXESは履歴として保持。更新コメント下書きを作成 | コメント公開、人間レビュー・merge |
| #35 折り返し演算の実装 | 全タスク完了、独立FEATURE_GO、標準14段・16構成成功、本文下書き更新 | 実装枝の公開・本文更新、公開後CI、人間レビュー・merge |
| #36 CI証拠アーカイブ | mainをe40efc2でローカル統合。WSL Ubuntuで17テスト成功、Windowsのsymlink権限不足を記録 | Windows環境の権限変更は今回行わない |

## PR #32の追加検証

- 対象head: `3d5a6971839c3471e33d48d6a74908affcc9778f`。`git archive` を `target/pr32-check` へ展開した隔離コピーで実行。変更なし。
- `cargo clippy --offline --locked --all-targets -- -D warnings`: 終了コード0。`target/pr32-clippy.log`。
- `cargo test --offline --locked --all-targets`: 882件成功、failed/ignored 0、終了コード0。`target/pr32-rust.log`。終了コードJSONは `target/pr32-checks.json`。
- CARGO_TARGET_DIRはリポジトリのtargetを共有し、依存を再取得していない。実行担当はrootのみ。
- cccc 1.8.0、`--no-cache --table` とJSONでb40c1ffとheadの同ファイルを比較。各1ファイル200関数、parse error 0、終了コード0。認知合計168/最大29、循環合計330/最大18で前後同値。`target/pr32-complexity-{before,after}.{log,json}`。
- 削除は警告抑制だけで実行の意味を変えない。PR #32 headの生成C標準14段は今回実行しておらず、上記結果と分ける。

## 公開待ちの具体的な成果物

- 送信先: `https://github.com/shunniita/newlang_to_C.git`。
- 実装枝: `ewo/impl` の今回のローカルコミット群。コミットしたコード・fixture・仕様・検証記録のみ。targetの生ログや一時コピーはpushしない。
- #33修正: ローカル `fix/pr33-validation-date` の `4624599` を、既存 `chore/spec-validation-records` へ通常pushする。force pushは不要。
- 更新文: `target/pr32-review-update.md`（検証追記コメント）、`target/pr33-body.md`（本文）、`target/pr34-review-update.md`（レビュー経過コメント）、`target/pr35-body.md`（本文）。draft/merge状態の変更は含めない。

自動承認審査は、ローカル成果物の外部送信について具体的なデータと送信先の明示承認がないとしてpushを拒否した。GitHubへの送信は未実施のまま、確認できるローカル成果物を残す。Geminiへの文書送信も同種の審査で拒否され、追加レビューは未実行。必須のnative独立レビューは実施済み。

## 後へ送る範囲

人間の成果物レビュー、公開後CI、merge/release、および仕様のOut of scope（wrapping shift・checked・saturating・profile）を今回のローカル検証GOに含めない。新しい不具合を既知の後回し事項へ読み替えたものではなく、今回の必須修正はすべて解消した。
