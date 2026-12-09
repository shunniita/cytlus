# 工程進行の委任と仮決定

2026-11-09 JST。利用者は`/goal`で「現状を確認して、次の仕事にとりかかってください。承認はいつもの仮承認で後回しで。とにかく前に進めてください。」と指示し、続けて「codexとgeminiも使ってね」と伝えた。

`defer-statements`のローカルFEATURE_GOの後、担当agentは所有権・参照・deferの審議メモ（`.kiro/steering/ownership-review.md`、仮決定）の実装の順序の2番目として本specを選んだ。`OWN-REF`だけを実装する。この選定と仮案は利用者の個別指示ではない。

各工程の`approved=true`は委任の下での工程進行の許可を表す。`human_reviewed=false`を保つ。本specは、外部Cとの境界（`extern "C"`・`#[export]`）に参照を許すかどうか、Cから`NULL`が渡された場合の扱いを、仮決定で埋めず利用者の判断待ちとして残す。初版はCytlus同士の呼び出しに限る。`OWN-REF`自体も利用者の承認を受けていないので、実装へ進む前に利用者の確認を受けることが望ましい。仕様の正式承認、PR merge、releaseへは委任を広げない。

このbranchは`feat/defer-statements`（`feat/array-bounds-checks`、PR #52の上）の上に積む。
