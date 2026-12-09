# Task 2.2 利用手順の文書化

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 7.1–7.4に対応する利用手順と実行例を追加した。
- EVIDENCE: `docs/LANGUAGE_SPEC.md`「関数引数の参照」、README 2本、product・tech・roadmapを同期した。HEAD `e18c83a4b8b45dc7beb121fe4b423ee95cca1797`上の差分は`target/references-validation-20261110-r2/tested.diff`に保存した。独立したCodex reviewerが6文書を要件と照合し、必須修正なしと判定した。
- EVIDENCE: `C:/msys64/ucrt64/bin/python.exe target/references-validation-20261110-r2/docs.py` exit 0。本文から抽出した受理例1つをgcc/clangのC11・`-Wall -Wextra -Werror`でbuildし、両方ともexit 0・stdout/stderr空。拒否例2つは各1診断・C不出力。全command・stdout/stderr・終了コードは同directoryの`docs/results.json`と各ログに保存した。
- GAPS: 外部C境界の参照・NULLの扱いは未決定として記載し、実装済みの機能とは説明していない。人間承認は保留。
- NOTES: 値仮引数の束縛が不変である規則と、`&mut T`の参照先を更新できる規則を区別した。参照を使う例の実行に加え、排他性の拒否位置も確認した。
