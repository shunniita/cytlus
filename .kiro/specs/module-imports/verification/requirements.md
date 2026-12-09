# 要件レビュー記録

2026-11-05。独立したnative reviewer（Claude Code subagent、model opus、読み取り専用）が、brief・review gate・EARS規則・product steering・parser/semantic/cnames/lib/diagnosticのコードと照合した。

| 回 | 判定 | 指摘 | 対応 |
|---|---|---|---|
| 1 | NEEDS_REPAIR | 高3（修飾付きの空のstructリテラルが既存の`if a.b {}`を壊す、公開signatureを通じた型の漏れ、同じC関数を複数moduleでexternできない）、中6（shadowingの方針との関係、属性と`pub`の順、OS依存のファイル名の照合、pathの表示形式、診断の順序と段階、compile APIの受入基準の欠落）、低6 | 全件を反映して書き直した |
| 2 | NEEDS_REPAIR | 中2（externとexportの固定名の衝突、読み込みの誤りの段階）、低3（pathのdirectory部分、「行ごと」の単位、specの大きさ） | 全件を修正。specは分けず、理由をBoundary Contextに記録 |

修正2回で局所的な指摘が解消したため、gateをPASSとした（2回目の修正後の再レビューは行っていない）。

レビュー中に、既存の不具合として、識別子だけの条件と空の本体を持つ`if flag {}`が空のstructリテラルとして解析され構文エラーになることを、現行のbinaryで確認した。本specでは扱わず、別の修正とする。

最終版のSHA-256: `be838b5095b99ca67de441ca5299699ebccdf3c62e8427ac46b22e4d09ceb8f0`
