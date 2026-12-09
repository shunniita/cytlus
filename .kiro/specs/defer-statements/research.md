# Research Log: defer-statements

## Summary

- 分類: 既存の文と生成器への拡張（light discovery）。規則の比較は`.kiro/steering/ownership-review.md`（Go・Zig・Austral・Swiftの一次資料の確認を含む）で済ませたので、ここでは繰り返さない。
- 決定: 生成時に脱出点へ複製する。実行時のflagと`goto`は使わない。

## Investigations

### 脱出の経路

- `Statement`は`Let`・`Return`・`While`・`For`・`Expression`だけで、`break`・`continue`・`goto`はない（`src/ast.rs`、`docs/LANGUAGE_SPEC.md`のforループ）。blockの中の文は順に実行され、順でない脱出は`return`と停止だけ。したがって、ある`return`の位置で到達しているdeferは、囲む各blockの中でその`return`より前にあるdeferと一致する。
- 帰結: deferの到達を実行時に記録する必要がない。脱出点ごとに、字句の位置で決まる列を複製すればよい。

### 名前の写像

- 局所変数は名前を変えずにCへ出る（`cnames.rs`の`NamePosition::BlockScope`。予約名との衝突だけ改名）。内側のscopeのshadowingはCのblock scopeへそのまま写る（roadmapのName Resolution Policy）。
- 試験: `fn g(v: i32) -> i32`のある関数の中で`let g: i32 = 5;`と書くと、生成Cは`const i32 g = 5;`で関数`g`を隠す。
- 帰結: deferした処理を後の位置へ複製すると、その間に宣言された同名の束縛を指してしまう。改名（alpha-renaming）は生成Cの読みやすさの方針（Name Resolution Policy）が退けているので、要件1.9で後からの宣言を誤りにする。対象は、deferした処理が外の束縛として参照する局所変数・仮引数と、呼び出す関数の名前。

### 評価計画

- 一時変数は関数の先頭で宣言して使う直前にコンマ式で代入する（`src/semantic/evaluation.rs`、`src/codegen/sequencing.rs`）。
- `PlanLedger`は各計画がちょうど1回描画されたことを検査し、2回目の描画も未描画も止まる（release buildでも有効）。Codexの設計レビューが、初版の「同じ式を複数の位置へ描画する」案がこれでpanicすることを指摘した。
- 帰結: deferした処理はdefer文の位置で1回だけ行へ描画し、その行を各脱出点へ貼る。blockの終わりへは常に貼るので、到達しないdeferも1回は貼られ、tempが未使用にならない。

### ループの変換

- `while`は`while (1) { if (!(cond)) { break; } body }`（`codegen.rs`の`emit_loop_start`）。Cの`break`は本体より前なので、その反復で到達したdeferはない。forは本体を`{ }`で包んでから更新を出すので、本体の終わりの複製は更新より前になる。

## Design Decisions

| 決定 | 代わりの案 | 理由 |
|---|---|---|
| 1回描画した行を脱出点へ貼る | 脱出点ごとに描画し直す（台帳がpanic）、`goto`による共通の後始末と実行時のflag | 脱出点が静的に決まり、flagもlabelも要らない。`-Wunused-label`の心配もない。`break`・`continue`が入ったら見直す（Revalidation Triggers） |
| `return`の値は`CExprContext::AssignmentValue`の値の描画で一時領域を初期化する | `let`と同じ`generate_initializer`、`CExprContext::Value` | 配列literalの`return`は値用storageを持ち、初期化子へ変えるとそのtempが未使用になる。`Value`はコンマ式を括弧で囲まないので、宣言の初期化子では不正なCになる（Codexの設計レビュー1回目と2回目） |
| 後からの宣言を誤りにする（要件1.9） | 改名、pointerでの捕捉 | 既存の名前の方針に合う。捕捉は全参照の描画を変える |
| `return`は戻り値を一時領域に置く | 戻り値の式をdeferの後で評価 | 要件2.3・2.4（Goと同じく戻り値を先に決める） |
| 中の`return`・`defer`を意味解析で診断 | parserで拒否 | 入れ子の位置によらず1件に保てる |

## Risks

- deferの複製でコードが大きくなる。`return`の多い関数で多くのdeferを書くと、各`return`に全部が複製される。
- 要件1.9は、deferより後に外の名前と同じ名前の局所変数を宣言する、正当なコードも拒否する。診断の文言で理由を伝える。
