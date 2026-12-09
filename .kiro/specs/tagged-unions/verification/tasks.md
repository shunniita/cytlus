# タスク分割の独立レビュー

2026-11-12 JST。開始版`181ed2300ccbe9a55ca8376746f7c06ac101f282`、branch `feat/tagged-unions`。要件hash `6680bbcaca6fe9857b127297625079e993275c90c615cc4481820b5f88eac643`、設計hash `0c4029b568aa41aba50eb09ef757e3bd59c6e26e096f58707d15ffe8eb679a6d`に対応する。

## 初回と修正

親が作成した草案をfresh-context native reviewerが読み取りで審査し、**NEEDS_FIXES**とした。初回のUTF-8 LF SHA-256は`30eedcf1c2a3f02ea861af56deb2070e08a99f15ec9e67b1087f5211cf5a1ba3`。

1. **P2: 段階検証の矛盾。** 4.2の公開compile受理が、6.2まで残す中間拒否と両立しなかった。4.1〜5.3は担当passの直接検証とし、有効matchの公開compile受理は6.2の完了条件へ集約した。最終受理テストの期待値は維持する。
2. **P2: matrix準備の未割当。** runner・fixture・C driver・oracleの準備が実行matrixの隠れた前提になっていた。7.1へ作成・一構成・負対照を割り当て、7.2を全構成の実行、7.3を利用文書とし、最終8の依存先も更新した。

## 最終判定

同じreviewerが修正後に一回の再審査を行い、**PASS**。上記2件は解消、新しい阻害事項なし。再審査はcontextを再利用した。変更した設計の参照先だけの確認も同じreviewerが別途行っている。

- 最終UTF-8 LF SHA-256: `dc56f703b48f46d68ae18c6e55d8cbf65039184e3e4c07fc0f707919aa2f3ef3`。
- 機械検査: 58/58基準、未知ID 0、不足ID 0、8大項目・16小項目・18実行単位。全実行単位の完了条件・Boundary・依存の先行性を確認。共通ファイルを変更するため全単位を直列とした。
- `target/tagged-unions/design/check-tasks.cjs`はexit 0。reviewerの原文・hash読込もexit 0。
- 実装・compilerテスト・実生成C matrixはこの審査に含めない。設計時の手書きC実験は実装の受入証拠ではない。

STATUS: VERIFIED
GATE: TASKS_PASS

`spec.json`の`approved=true`と`ready_for_implementation=true`は[委任](../workflow-delegation.md)に基づく実装工程への仮許可。`human_reviewed=false`、正式承認・merge・release保留を維持する。
