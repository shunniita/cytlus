# 工程進行の委任と仮決定

2026-11-05 JST。利用者は`/goal`で「やるべきことを確認した後、完成に向けて前に進めてください。承認が必要なら仮で承認したことにして、承認自体は後回しにしてください。とにかく前にすすんでください」と指示し、作業中に「それじゃあ朝までよろしくね」と続けた。

Phase 3の`extern-c-functions`と`c-export-functions`はPR #41でmerge済みだった。担当agentは`product.md`の次のステップに並ぶ順（`#[repr(C)]`、モジュールシステム、profile）から、両specのDownstreamに挙がる`#[repr(C)]`を次の機能に選んだ。この選定は利用者の個別指示ではない。

初版はbriefの最小範囲を担当agentが仮決定し、要件→設計→タスク→実装の各品質ゲートを通して進める。
各工程の`approved=true`は委任の下での工程進行の許可を表す。`human_reviewed=false`を保ち、対象hash・レビュー・仮決定の理由を残す。

仕様の正式承認、PR merge、releaseへは委任を広げない。
