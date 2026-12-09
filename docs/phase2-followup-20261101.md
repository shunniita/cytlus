# Phase 2の仕上げと再開点

確認日: 2026-11-01 JST。開始HEAD: `3b66bab74f2f05e7ff161177c7aa2e8594e03fca`。
作業branch: `fix/phase2-review-followup`。

## 記録とGitHubの状態

18件の`spec.json`はすべて`validated`で、tasks.mdに未チェック項目はなかった。
これは記録の集計であり、全仕様の動作を今回再測定したものではない。

| 対象 | 今回確認した状態 |
|---|---|
| [PR #40](https://github.com/shunniita/newlang_to_C/pull/40) 文字列リテラル | OPEN、HEAD `3b66bab`、MERGEABLE、CI 6件SUCCESS |
| [PR #37](https://github.com/shunniita/newlang_to_C/pull/37) archive作成失敗の回帰テスト | OPEN、HEAD `d954570`、MERGEABLE、CI 6件SUCCESS |
| [PR #38](https://github.com/shunniita/newlang_to_C/pull/38) restore失敗の回帰テスト | OPEN、HEAD `831be13`、MERGEABLE、CI 6件SUCCESS |
| main | remote HEAD `8416200`。PR #39（for文）はmerge済み |

PR #40のCI runは`40774678916`と`40774667182`。各runの`test`と、
Ubuntu・Windowsの`evidence-contract`が成功していた。PR #37・#38はテスト追加のみで、
今回その内容の再審査・取り込みはしていない。PR #38のmerge可否は最初UNKNOWNだったが、
証拠保存のための再照会ではMERGEABLEを確認した。応答は`target/status-20261101/pr{37,38,40}.json`、
remote HEADは同directoryの`remote-heads.txt`に保存している。

## 修正した文書の食い違い

- `docs/LANGUAGE_SPEC.md`の文一覧に`for`がなかったため、既存の構文と各節の省略を追記した。
- tech.mdはcast構文と範囲外変換を未定義としていた。実装済みの整数間`as`変換、定数の診断、
  実行時の範囲検査に合わせた。roadmapの未決定事項からも同じ古い記述を除いた。
- 文字列の検証記録と`spec.json`は未push・未公開としていた。remote HEADとPR #40の状態を反映した。

`TokenType::Char`は定義されているがlexerは生成しない。文字リテラルは文字列仕様の対象外なので、
これは今回変更していない。過去の検証や委任の記録は当時の状態として読む。

## 検証

文字列の[既存検証](../.kiro/specs/string-literals/implementation-validation.md)は`7eb3ca8`を対象とし、
Rust969件、snapshot105件、標準14段、文字列E2E80実行、評価順序16構成が成功している。
`7eb3ca8`から開始HEADまでは文書・メタデータのみの変更だった。
今回のnative独立レビュー（`gpt-6.1-sol`）は全26受入基準と関連実装を照合し、APPROVEDとした。
追加の2例をgcc/clang×C99/C11/C17/C23×O0/O2で、計測Cと未改変の生成Cの両方で実行し、
64実行すべて成功した。値の例は終了コード0、範囲外の例は計測用trapの終了コード77、
未改変Cでは実際のabortによる異常終了を確認した。
structと文字列配列の構築・値コピー・再代入、関数戻り値のchain、helper名との衝突、
左から各1回の評価、停止後の右側オペランドの抑止を検査している。
評価順序のtraceは生成Cへmarkerとtrap出口を注入して観測し、未改変Cは値と異常終了を直接検査した。
入力・未改変C・計測C・再現script・全laneのstdout/stderr・終了コード・hashは
ignoredな`target/independent-string-review/`にある。`reproduce.ps1`の終了コードは0、
`summary.json`は64件・失敗0、独立レビュー本文は`review.md`に保存した。

変更Rust15ファイルの`cccc --no-cache --table`とJSON集計はexit 0、解析1471関数・解析エラー0。
主な認知的/循環的複雑度は`read_string`が14/17、`access`が10/13、
`render_rooted_projection`が5/6だった。複雑度の数値だけを理由とする分割は行っていない。

文書の`git diff --check`はexit 0。`target/status-20261101/verify.py`もexit 0で、
18仕様の状態、未チェック項目0、文字列の承認情報の保持、成果物hash3件、コンパイラhash、
実行対象ファイルの同一性、標準14段の完全ログ対、ローカル参照先36件を確認した。
追加64実行とPR3件の保存データも照合している。
作業の判断記録はignoredな`target/status-20261101/decisions.tsv`にある。

## 残る作業

PR #40、#37、#38のmergeとrelease認定は保留。今回の依頼による正式承認状態の変更は行わない。
for文・文字列の`human_reviewed: false`は、利用者の逐語レビュー未実施を表している。

次の言語機能は[product.mdのPhase 3](../.kiro/steering/product.md#-next--次のステップ)にあるC相互運用。
`extern "C"`、export・C互換レイアウト、import、hosted/freestanding profileは、まだspecがない。
最初にCから呼ぶ経路とCを呼ぶ経路、ABIに渡せる型、外部名と既存の名前安全化の境界を分けて起票する。
`str`やaggregateをC ABIへ公開する場合の表現・所有権・pointerの安全性は未設計である。

配列長のtarget上限とLinuxのfloat認定はroadmapのDeferred Decisionsに残る。
後者について、Ubuntu CIの成功はWindows専用のfloat・float-release 2段の成功を意味しない。
