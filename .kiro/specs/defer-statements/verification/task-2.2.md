# Task 2.2 利用手順を文書化するの完了検証

- STATUS: VERIFIED
- CLAIM: `docs/LANGUAGE_SPEC.md`の制御フローに「### defer文」（構文、予約語、実行の時点と順序、`return`との順序、ループ、実行時の評価、制限、停止と非復帰、生成C、対象外、例3つ）を加え、文の一覧と今後の予定を更新した。README 2本の状態の表に`defer`文の行（feature検証は未完了、正式承認は保留）を足し、所有権の行からdeferを外した。steeringは`roadmap.md`にentry、`tech.md`に「defer と所有権の競合」への1行と「Defer Matrix」の節、`product.md`のPhase 4に1行を足した。
- 要件の対応: 5.1（構文、中に書けない`return`・`defer`）、5.2（blockを抜けるときに逆順、`return`では戻り値が先、実行時の評価）、5.3（停止と外部Cの非復帰で実行しない）、5.4（予約語）、5.5（`errdefer`・関数単位・moveとの規則・`break`/`continue`を対象外として書く）。
- EVIDENCE: Geminiが文書の例を`target/debug/cytlusc.exe`とgcc C11で実行した（`target/defer-task22/examples.log`）。例1の出力は`4 3 5 2 1 10`（`if`の枝を抜けるときに3、`return`では戻り値10を確定させてから`x = 99`・2・1）、例2は`0 10 1 11 3 2 1`（forの反復ごと、関数の終わりで逆順）。誤りの例5件はどれもexit 1で、文言は実装と一致。担当agentが差分を読み、規則が要件と実装に合うことを確かめた。
- NOTES（担当agent）: 下書きはGemini（`implement-mw87ljg5-58531690`）。担当agentが、生成Cの説明に「最後の文が`return`のブロックを除く」を足し、`tech.md`のDefer Matrixの説明から、matrixで扱わない「後からの宣言禁止」を外した。
