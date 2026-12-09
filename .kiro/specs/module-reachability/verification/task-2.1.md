# Task 2.1 比較基準の記録を作るの完了検証

- STATUS: VERIFIED
- CLAIM: `tests/reachability/make_baseline.ps1`が、`9077957`でbuildした`cytlusc`だけを使い、既存の全module case 9件と追加の入力4件（到達できない関数の型の誤り、使わないmoduleだけが読む欠落module、使わない宣言どうしの固定名の衝突、使わない関数・struct・extern・helperを含む受理のprogram）をhostedと`--freestanding`でcompileし、生成C 26件と`manifest.json`（入力hash・profile・基準revision・終了コード・stdout hash・診断）を`tests/reachability/baseline/`へ書く。改行は`.gitattributes`でLFに固定した。
- EVIDENCE: 基準のbuild exit 0、scriptの2回の実行が各exit 0で27ファイルがbyte一致、全26件が基準のbinaryの出力と一致（`target/reach-task21/verify.ps1` exit 0）。受理20件・拒否6件。記録は`target/reach-task21/completion.md`。
- NOTES（担当agent）: Codexのsandboxでは`.git`へ書けず`git worktree add`が失敗したため、`target/`内のローカル複製から`9077957`をcheckoutしてbuildした。
