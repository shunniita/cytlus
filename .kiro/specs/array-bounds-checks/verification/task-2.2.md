# Task 2.2 評価計画・完全性の検査・描画を一括で接続するの完了検証

- STATUS: VERIFIED（`8e29ce3`）
- CLAIM: `Runtime`の範囲の検査を評価計画の停止しうる演算として扱い（読み出しの段の選択、`AssignmentPlace`と`ArrayAssignPlan.anchors`、完全性の検査）、検査済みの捕捉は再検査しない。2か所の描画点でcastなしに`cytlus_index_i64`・`cytlus_index_u64`を通す。保持するsiteに応じてhelperと停止の入口を出す。
- EVIDENCE: `cargo test` 1,225件成功、fmt・clippy exit 0、cccc exit 0（`generate` 20/20→22/23、`access` 10/13→16/19、`validate_completeness` 12/11→13/13）。snapshotの更新は12件（+127／−62行、`string_values`を含む）、ほかの108件は不変（`target/abc-task22/snapshot-diff.txt`）。生成Cの例: `&cube.cytlus_items[cytlus_index_i64(boom(), 2u)]`の後に`&(*t).cytlus_items[cytlus_index_i64(spin(), 2u)]`、外側の検査が内側の添字の評価より先。
- NOTES（担当agent）: 実装はCodex。当初の調査は非定数の添字を含むsnapshotを11件としたが、`string_values`も該当したので更新した。`eo_aggregate_order`・`eo_place_order`・`eo_read_order`の生成Cは`-Wall -Wextra -Werror -c`で未使用の引数の警告が出るが、変更前のCでも同じで、本taskの変更ではない。
- 全体の検証（`8e29ce3`、`target/abc-task22/host/`）: 標準検証の`rust`〜`order`の12段は成功（rust 1,225、snapshot 120、arith 9,564、E2E 4構成各120、C23 各1、contract 1、order-contract 140、order 4）。`float`は`exit code: -1`（timeout）、`float-release`は子の実行のtimeoutで失敗したが、同じrevisionで単独に再実行すると`float` 18/18（5分37秒）・`float-release` 47/47で成功した（`target/abc-task31/float-rerun/`）。並行jobとの競合による時間切れで、本taskの変更による失敗ではない。評価順序の16構成のmatrix 16/16、module・reachabilityのfreestanding（32）・freestanding（構文960、実行64）のlaneは成功。
