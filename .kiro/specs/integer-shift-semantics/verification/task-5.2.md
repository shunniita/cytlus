# タスク5.2: 指定8構成の検証証拠

対象は `2874bfdf61b5a8f1b2fe122136c14a9fc5a7180d`。
[ブランチCI 35353798581](https://github.com/shunniita/newlang_to_C/actions/runs/35353798581) は2026-09-18に成功した。
Ubuntu 24.04.5、GCC 14.2.0、Clang 18.1.3、Rust 1.98.1をjobログで確認した。

## 実行結果

| C処理系 | 規格 | 最適化 | 算術harness | 全E2E（うちshift） |
|---|---|---|---:|---:|
| GCC 14 | C11 | O0 | 220/220 | 73/73（9） |
| GCC 14 | C11 | O2 | 220/220 | 73/73（9） |
| GCC 14 | C23 | O0 | 220/220 | 73/73（9） |
| GCC 14 | C23 | O2 | 220/220 | 73/73（9） |
| Clang 18 | C11 | O0 | 220/220 | 73/73（9） |
| Clang 18 | C11 | O2 | 220/220 | 73/73（9） |
| Clang 18 | C23 | O0 | 220/220 | 73/73（9） |
| Clang 18 | C23 | O2 | 220/220 | 73/73（9） |

必須8構成に失敗・SKIPなし。65・66はexit 0、67〜73はexit 134で停止し、timeoutなし。
Rust 631件、snapshot 73件、出力契約1件も成功。build/fmt/clippyとC23必須プローブも成功した。
Linuxでは出力契約のWindows専用NonexistentDriveケースは対象外。これは8構成の省略ではなく、Windows標準検証で確認済み。

## 保存した証拠と終了コード

- [CI完全jobログ](ci-35353798581.txt): 実行コマンド、ツールチェーン版、全テスト結果、E2Eごとの終了コード。
- [機械可読記録](task-5.2.json): run/job/stepの結論、各構成の結果、ログSHA-256、artifact情報、5.1の標準検証manifestと24本の完全stepログ。
- 元artifactはrun画面の `test-logs`（ID `10549999742`）。展開済み7,288ファイルを `target/integer-shift-implementation/task-5.2-evidence/test-logs/` に保存し、同ディレクトリの上に `artifact-files-sha256.tsv` を置いた。GitHub上の保存期限は2026-12-17。jobログと本JSONはリポジトリに残す。
- 各runnerのexit 0は、失敗時に非0を返すrunnerの実装とCI step成功から確認した。harness全1,760行のexit 0はrunnerの全件成功条件から導いた値で、個別exit-codeファイルを取得したという意味ではない。全220行×8構成のstdout/stderrが存在し、空であることも照合した。

## Cの意味と回帰基準

16本体の完全一致テストと禁止範囲テストはこのCIのRust群で成功した。
期待文字列の正本は承認済み設計の代表Cと幅・符号の置換規則であり、実装からのsnapshot更新ではない。
左shiftは有効量を確認した後のu64演算と幅への切り詰めを使う。signedへの復元は範囲内変換だけを使う。
負数の右shiftは `-(-(lhs + 1) >> rhs) - 1` とし、shiftされる値を非負に保ち、MINの直接反転を避ける。
GCC/Clangの値一致だけを、負値への直接右shiftが移植可能である根拠にはしていない。

5.1の比較元 `e978b1a` から旧64入力・64期待C、旧44ヘルパ本体・136harness行を維持する。
独立統合レビューでも旧入力・型付けassertionの削除なし、44→60の必要な件数等以外の弱体化なしを確認した。
標準検証の対象 `e67c006` と今回CIの対象の間に `src/`、`tests/`、`.github/`、Cargo定義の差分はない。
ローカルGCC 16/Clang 22の結果は標準回帰の証拠であり、今回のGCC 14/Clang 18 CIの代替にしていない。

## 手順上の限界

[証拠補修](evidence-repair.md)に記録した元TDD証跡の不足は残る。事後negative controlを当時のRED→GREENと呼び替えない。
本タスクは指定環境での検証証拠を揃えるもので、機能全体のGOは別の統合検証で判定する。

## 独立レビュー・完了確認

- VERDICT: APPROVED
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク5.2の指定実装・環境に対応する8構成の証拠が揃った。
- EVIDENCE: 独立レビュアーが7,288ファイル、inventory、CI jobログ、JSON収録24ローカルログのハッシュを照合し、不一致0。8構成の全行とE2E、終了値、承認版・実装同一性も確認した。親が同じ実行ログで完了条件を確認した。
- GAPS: 5.2固有の必須gapなし。
- NOTES: 元TDDの履歴上の不足は上記のとおり残す。検証証拠ディレクトリだけをLF固定し、checkout後もjobログのSHA-256を維持する。
