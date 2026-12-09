# Task 3.2 実行とlinkの検証を追加するの完了検証

- STATUS: VERIFIED
- CLAIM: module matrixへ`unused_library_code`（使わない関数・struct・実装のないextern・helperを持つ）と`export_called_from_c_only`（Cytlusから呼ばれない非rootの`#[export]`を別TUのCから呼ぶ）を加え、build flagに`-Wall -Wextra -Werror`を足した。`run_matrix.ps1 -BaselineCompiler`で、基準と本機能の生成Cを同じ構成・外部実装（基準だけが要るexternは`baseline_stubs.c`）でbuildして比べるlaneを加えた。`tests/reachability/run_freestanding.ps1`で、到達できない関数にだけ検査がある入力がhandlerなしでlinkできること、保持する関数の検査の失敗がhandlerを呼ぶことを16構成で確かめる。
- EVIDENCE（担当agentの実行）: `pwsh -NoProfile -File tests/modules/run_matrix.ps1` exit 0（`target/test-logs/modules/20261106T174537565Z-52004`）、`-BaselineCompiler target/baseline-9077957/target/debug/cytlusc.exe` exit 0（`target/test-logs/reach-baseline/20261106T174659874Z-27868`）、`tests/reachability/run_freestanding.ps1` exit 0・32件（`target/test-logs/reach-freestanding/20261106T174824335Z-15312`）。ログは`target/reach-task32/`。
- NOTES（担当agent）: scriptとcaseはCodexが書き、Codexの環境に`pwsh`がないため担当agentが実行した。`tests/freestanding/run_matrix.ps1`の「handlerなし」というコメントは実際にはhandlerを渡している（既存の食い違い、本taskでは変えていない）。
