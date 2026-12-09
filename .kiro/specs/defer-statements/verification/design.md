# Design review

| Pass | Verdict | 主な指摘 | 対応 |
|---|---|---|---|
| 1（担当agent、review gate） | PASS | 全要件IDの対応、境界の節、ファイル構成、部品とファイルの対応 | — |
| 2（Codex、読み取り専用） | NEEDS_FIXES（P1 1件、P2 4件） | P1: 同じ式を複数の脱出点へ描画すると`PlanLedger`が2回目の描画で止まる。P2: 到達しないdeferの計画が未描画で`assert_kept_rendered`が止まる。reachabilityの`body_expressions`は`cnames.rs`ではなく`evaluation.rs`の独立した走査。`return`の配列literalを初期化子へ変えるとtempが未使用になる。値のない`return;`は構文にない、`Unit`の関数の`defer { return 1; }`で診断が2件になる | deferした処理を1回だけ行へ描画して貼る方式へ変更。blockの終わりへは常に貼る。走査点を4つに分けて明記。戻り値の一時領域を値の描画で初期化。deferした処理の中では`check_returned_value`を呼ばない |
| 3（Codex、読み取り専用） | NEEDS_FIXES（P1 1件） | `CExprContext::Value`はコンマ式を括弧で囲まないので、`i32 cytlus_return = temp = x, add(temp, 1);`のような不正な宣言になる。前回の4点は解消 | `CExprContext::AssignmentValue`で描画する |

この過程で、requirementsに要件1.9（deferした処理が参照する名前の後からの宣言を誤りにする）を足した。shadowingを名前を変えずにCへ写す既存の方針では、複製先で別の束縛を指すため。
