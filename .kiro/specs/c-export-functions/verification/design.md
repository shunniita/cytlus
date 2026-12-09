# 設計ゲート

対象要件は`requirements.md`、SHA-256 `971d2dbd8be11f078bd29e7f4b2429f1511d86e5eb44bdb7756093d02a2c045b`。
設計は`design.md`、SHA-256 `ae2cf460ee8545b15b7bf06190dbd5a37ac3ed8ca889fa2efac2dcf25b18c054`。

主担当は既存実装へのlight discovery、全要件の統合、最小化を行った。native expertの読み取り調査は接続点の確認に限定し、設計の統合判断は主担当で行った。
機械検査は40/40のAC対応、境界4節、具体的なファイル構成を確認してexit 0。記録は`target/c-export-design/mechanical-gate.json`。

独立native reviewerの初回判定はNEEDS_FIXES。非復帰probeを通常E2Eから分ける方針に対し、具体pathと実行入口が不足していた。
`tests/c_export/`へ入力・C sidecar・専用probeを割り当て、全16構成のtimeout・入口marker・後続不達と有限復帰する対照を具体化した。
再レビューは上記設計hashに対してPASS、必須指摘0件。要件への差し戻しは不要だった。

これは設計の品質ゲートであり、実装済み・テスト成功の証拠ではない。設計の生成時はapproved=falseとし、その後のタスク作成への進行は`workflow-delegation.md`に基づく主担当の仮決定として記録する。正式な利用者承認は未実施で、human_reviewed=falseを保つ。
