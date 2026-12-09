# 設計レビュー

- 対象: `move-types` design gate。正式承認は保留。
- reviewer: native `reviewer`（要件レビューと同じagentを再利用）。実装者による自己レビューではないが、前段の文脈を共有している。
- 要件: `9524502a603ae4250416cd5946d0ebc439f62b96de733731e05ef27ac0f51375`
- 初回設計: `d37f50658e1e0babb158a7355494dbc974958c8f31e0c6295fa93994c4e5646e`
- 最終設計: `48384728b26d220ea8e51f7fd67ae0f09b3422f7dcbea21193bf842bdcfe695b`
- hashはUTF-8 LF contentのSHA-256。

## 初回: NEEDS_FIXES

1. P2: defer captureに、古い値を読まない全体代入左辺が含まれる。抽出にも使用モードを適用し、field更新と区別する。
2. P2: 関数内の診断だけでは、その外で宣言された無効なstruct型への依存を識別できない。所有検査の入力適格性と回復境界を具体化する。

## 修正1回目: PASS

両件を修正した。全体代入だけのdeferは旧値を保護せず、右辺の使用やfield更新は保護する。所有検査では関数内診断、依存型の完全性、必要な解決記録を確認し、不完全な関数の一時結果だけを破棄する。

reviewerは前2件の解消と新規必須所見なしを報告した。44 ACの対応漏れ0、要件hash不変を`python3 -`（exit 0）で確認した。親agentは文書・hash・local linkのself-check（exit 0）を実施した。

STATUS: VERIFIED
GATE: DESIGN_PASS

これは設計文書のgateだけを示す。実装検証・FEATURE_GO・人間の正式承認・merge・releaseは含まない。
