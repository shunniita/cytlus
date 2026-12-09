# 設計の独立レビュー

2026-11-12 JST。開始版`181ed2300ccbe9a55ca8376746f7c06ac101f282`、branch `feat/tagged-unions`。要件hash `6680bbcaca6fe9857b127297625079e993275c90c615cc4481820b5f88eac643`を照合した。

## 対象と方法

`kiro-spec-design`と設計gateに従い、親が型・構文・C表現を調査、native expertが所有・参照・defer・評価計画を調査した。親が統合した草案を、調査担当とは別のfresh-context native reviewerが読み取りで審査した。外部サービスへの資料送信は行っていない。

## 判定

初回の独立レビューは**PASS**。必須修正なし。contextual構文の判定、全payloadの包含順、match内部と外側callの参照検査の区別、aggregate/Unit結果、宣言Spanによるbinder名、文/deferをまたぐstorage寿命を確認した。

deferは現在、一度描画したC行を各出口へ複製する。reviewerは`src/codegen.rs:743`を確認し、新matchを複製するたびにPlanLedgerへ再登録する必要はなく、設計と両立すると判断した。

- 機械検査: 58/58基準、未知ID 0、不足ID 0、13 componentのfile対応、BoundaryとFile Structureの必須節を確認。Node実体による`target/tagged-unions/design/check-design.cjs`はexit 0。
- source照合: graphのcheckout/HEAD/coverageを確認し、metadata_changedの範囲は実ソースで補完。独立reviewerも必要なsourceを確認した。
- C表現の実験: 手書きCを32構成でcompile/runし、全exit 0。詳細と初回の環境失敗は[research.md](../research.md)に記録した。実生成Cの受入検証ではない。
- 初回PASSのUTF-8 LF SHA-256: `27d101b575b3867b6b04081c7411054b60f76fb9fb7315d55de2c498f4f3a530`。

## 参照先の訂正

保存後の親のfile存在確認で、Modified Filesの`tests/diagnostics/`と`tests/harness/`が実在しないと分かった。実在する`tests/diagnostics.rs`、`tests/type_diagnostics.rs`、`tests/test_output_contract.ps1`へ一行を訂正した。責務と契約は変更していない。

元の設計reviewerはagent thread limitにより再開できなかったため、タスク計画を確認した別のnative reviewerがcontextを再利用して差分・file存在・hashを照合した。訂正の判定は**PASS**。`git diff --no-index`はexit 1（一行の変更）、`Get-Item`とhash確認はexit 0。

最終UTF-8 LF SHA-256は`0c4029b568aa41aba50eb09ef757e3bd59c6e26e096f58707d15ffe8eb679a6d`。この版を設計とmetadataへ保存した。初回の全面審査と、後の参照先だけの再審査を合わせた判定である。

STATUS: VERIFIED
GATE: DESIGN_PASS

`approved=true`は委任に基づく次工程への仮許可だけを表す。`human_reviewed=false`、正式承認・merge・release保留を維持する。実装、全回帰、実生成C、FEATURE_GOは未完了である。
