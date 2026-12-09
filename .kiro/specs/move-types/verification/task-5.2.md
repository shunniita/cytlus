# Task 5.2: move型の利用例と受入基準

## 対象と成果

開始版は`7ff7380d8e230aaca98f9eaeebab24c843ab930d`、開始時はclean。MoveValidationの要件1.3、2.6、7.1、7.2、7.3を対象に、言語仕様へmove型の説明と12個の独立した例を追加した。README両言語、product、techを現在の実装に合わせ、[44 ACの対応表](../acceptance-coverage.md)を作成した。新しい`tests/moves/docs.py`は既存の参照例runnerの形を使い、標準ライブラリだけで文書から抽出して検証する。

受理例は明示/暗黙move、copy、値渡し/return、再初期化/自己代入、借用、分岐、loop、deferの値と順序を検査する。拒否例は属性、含有move、移動後return、不変性、参照越しmove、分岐、loop、defer保護を扱う。自動解放/漏れ検査なし、copy handleと外部Cの保証限界、配列・部分move・field/参照全体の置換・C境界の制限を明記した。

コンパイラ、既存テスト、matrix8ファイル、固定要件/設計、過去の調査と承認hashは変更していない。roadmap、tasks、specと本記録は親が完了判定に合わせて更新する。全体GOを表すAC 7.5と、開始版との全回帰比較を含むAC 6.4は未完了のままtask 6へ対応付けた。

## 検証と対象版

完全なcommand、終了コード、stdout/stderr、入力hashと環境は`target/move-types/task-5.2/`。開始時の1,139入力hashと対象6文書のbytesは`baseline.json`と`baseline-files/`、レビュー対象7ファイルのhashは`review-input-hashes.json`。そのpatchは`task-only-review.patch`、SHA-256は`e757f0ff0454dbef3e48462e7f86698de65820fcebe92ea5bc3f885d0b51ec28`。`git -c core.autocrlf=false apply --reverse --check`はexit0。

| check | 結果と完全ログ |
|---|---|
| `python tests/moves/docs.py` | exit0。4受理例×両profile×GCC/Clangで16実行、8拒否例×両profileで16検査。拒否はexit1・診断1件・message・行/列・空stdout。`target/test-logs/move-docs/20261110T205025186034Z/` |
| `python tests/references/docs.py` | exit0。既存受理例をGCC/Clangで2実行、2拒否例。`target/test-logs/reference-docs/20261110T205605261729Z/` |
| 文書runnerの負対照 | `negative-docs.py` exit0。一時文書の期待値だけを変更した例と、拒否例を合法に変えた例を、意図したassertで各exit1として検出。`negative-docs/results.json`、内側commandの全出力を保存。追跡文書は変更しない |
| 全44 AC・リンク・同一性 | `check-evidence.py` exit0。44 ID一意、67の契約source位置を実関数と成功ログへ照合。コンパイラ/既存テスト等502入力は開始版と同一。実行後の文章修正でもmove12例と参照3例のsourceは実行ログと一致 |
| `cccc 1.8.0 --no-cache --table tests/moves/docs.py`とJSON | 両exit0、1file・1function・parseerror0。`run`認知2/循環2、file全体31/21。新規fileの前値はN/A。`complexity-table/`、`complexity-json/` |
| 日本語 | natural-japanese quick。変更前28段落/行と変更後51段落/箇条書きを確認し、offline lint成功。後のinfo2件は用語統一と例への案内に必要な反復なので保持。`language-before-review.md`、`language-after-review.md` |
| 差分 | `git diff --check` exit0、新規fileの空白とPythonのTODO/TBD/FIXME・秘密鍵形式候補を確認して該当なし。`diff-check/`、`review-endpoint.json` |

使用binaryはSHA-256 `10b0360423ccb53f48bf7d69672ea321740e82afd4099b56a8fd3b4d860b7fb0`。GCC 16.2、Clang 23.1.3、Windows。例のCはC11・Wall/Wextra/Werror/pedantic-errorsでcompileする。freestanding生成Cはffreestanding/fno-builtinの別objectにして既存handlerとlinkする。プロセスのPATHだけに`C:/msys64/ucrt64/bin`を先頭追加し、Python出力をUTF-8にした。

契約74件を含むRust全体1,375件とmove matrix896実行は[補修](self-assignment-fix.md)・[task 5.1](task-5.1.md)の完全ログを再利用した。task 5.2で重い全回帰を繰り返していない。新しいdocs.pyはmatrix runnerの実行入力ではなく、既存8ファイル・compiler binaryを変更しない。関連ログの実行結果、command、入力hashを照合した。

検証補助の初回失敗も保存した。最初のbefore-lintはcp932出力で失敗しUTF-8で再実行、after-lintは外側Pythonの解決に失敗して抽出fileがなく、実体指定で再実行した。最初の空白監査は既存文書全体の末尾空白まで対象にしたため失敗し、追跡差分はgit、新規fileは全行という正しい範囲へ修正した。いずれも文書例やコンパイラの失敗ではない。

## 文書とコードの不一致の修正

1. move型を計画段階、意味論を未定義としていたREADME/steeringを、実装済み・全体検証と正式承認は保留へ更新した。
2. moveとdeferの規則を未定・対象外としていた説明を、登録時保護・逆順消費・実行時の値へ更新した。
3. 参照先全体を常にコピー/置換できる説明に、move型全体の取得/置換禁止とcopy field更新の例外を加えた。
4. 値引数と同じcallの参照が常に重なってよい説明をcopy型に限定し、move消費との競合拒否を記載した。
5. 一律にborrow checkerなしとしていたtechの説明を、一般の寿命推論/注釈なし、引数には重複/消費競合検査ありへ変更した。
6. export節の通常関数出力の説明に、root/export/到達可能な宣言の保持規則を反映した。
7. 到達可能性解析を将来機能としていた言語仕様を実装済みへ直し、未実装のpointer境界/profileフラグと分けた。

固定設計図とprivateな自己代入位置記録の差は、既存の[設計補足](self-assignment-fix.md)で扱っている。元の設計hashを書き換えていない。今回の対象範囲に未解決の文書/コード不一致はない。

## Status Report
- STATUS: READY_FOR_REVIEW
- TASK: 5.2
- SUMMARY: 利用文書、実行可能な12例、最小runner、全44 AC対応と必須直接検証を揃えた。
- RED_PHASE_OUTPUT: N/A。production挙動を変更しない文書/検証追加。runnerは値・受理状態の負対照で検査した。
- LIMITATIONS: fresh native担当の起動がhostのagent thread limitで失敗した。親が実装とレビューを行うmanual fallbackであり独立レビューではない。

## Review Verdict
- VERDICT: APPROVED
- TASK: 5.2
- MECHANICAL_RESULTS:
  - Tests: PASS。文書例・負対照は今回実行。静的契約とmatrixは同一入力の完全ログを再利用。
  - TBD/TODO grep: CLEAN。新Pythonに未完了候補なし。
  - Secrets grep: CLEAN。新Pythonに秘密鍵形式候補なし。
  - Static checks: PASS。44 AC、source位置、リンク、hash、cccc、差分、日本語を確認。
  - Boundary: WITHIN。利用文書・対応表・例の検証だけ。
  - Boundary audit: CLEAN。compiler、既存テスト、依存、共有support、固定承認対象を維持。
  - RED phase: N/A。上記の直接検証を使用。
- FINDINGS: 必須指摘は修正済み。参照field更新の目的語を明記し、defer逆順・shadowing・move値仮引数を補足した。
- REMEDIATION: なし。
- SUMMARY: task 5.2の文書・例・対応付けの契約を満たす。feature全体の独立レビューはtask 6に残す。

kiro-reviewとkiro-verify-completionのmanual fallbackを適用し、親が差分と実ログを確認した。新規native担当の起動失敗により、freshでも独立でもない。graph世代`2026-11-10T20:50:29Z`ではmetadata_changed/not_tracked/partialを含んだため、契約sourceとrunnerを直接読んで補完した。索引を網羅的な証拠としていない。

`agy:reviewer`のGemini補助レビューはjob `review-mwb61ezh-faccf526`、原文は`target/move-types/task-5.2/agy-review.md`。verdictはCOMMENT、必須1件と任意4件を反映した。record.c依存の再掲案は例直前に記載済みで重複するため採用しなかった。文章の意味と要件を親が再確認した。Geminiはテストを実行せず、対応表をレビュー対象に含めていない。親が同時に新設した対応表に対する作業ツリー変更警告は、Geminiの編集ではないことを作成記録と照合した。この補助意見をnative品質判定の代行とは扱わない。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: task 5.2の利用文書、掲載例の実行、44 AC対応を完了した。
- EVIDENCE: 開始版、レビューpatchと入力hash、上記実行・負対照・対応/リンク照合・親のmanualレビュー。
- GAPS: fresh native独立レビューは未実施。標準14段・開始版との全E2E比較・関連回帰・独立統合レビューはtask 6で実施する。
- NOTES: 正式承認、FEATURE_GO、merge、releaseは保留。次はtask 6。
