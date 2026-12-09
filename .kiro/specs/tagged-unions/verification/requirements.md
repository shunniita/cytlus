# 要件の独立レビュー

2026-11-11 JST。開始版`d67faf471d5110444703f5a76ce106ac60a355de`、branch `feat/tagged-unions`。正式な利用者承認は保留する。

## 対象と方法

親agentが作成した草案を、別のnative Codex担当が読み取り専用で審査した。新規agentの起動はhostのthread上限で利用できなかったため、事前調査を担当した既存contextを再利用した。草案の執筆者とは別だが、fresh contextによるレビューではない。

`kiro-spec-requirements`のEARS規則とrequirements-review-gateを適用した。初回・修正後とも10要件・58受入基準の連番、EARSの固定句、成果物hashを確認した。親側ではリンク・末尾空白・実装構造用語の混入も検査し、canonical文書を変える前の追跡対象1,149ファイルが開始版から不変であることを確認した。これは文書の審査であり、提案構文の実行結果ではない。

調査では現在のcheckoutと索引世代を確認し、根拠pathのcoverageを確認した。metadataの古さを示す範囲は実sourceを読んで補った。既存のUnit位置の制限は`src/semantic/typing.rs:1959–1963`、戻り値充足は`src/semantic/returns.rs:9–35`を根拠にした。詳しい実装への影響は設計工程で調べる。

## 仮決定

| 論点 | 決定と理由 |
|---|---|
| variant | 引数なしと複数の位置付きpayloadを扱う。補足値を持たせるためだけのstructを要求しない |
| 構築 | 引数なしも`Type::Variant()`。module修飾は既存の`module.Type`を維持する |
| matchの結果 | 式armで値を返し、block armで文を実行する。仮の初期値を持つ外側localを要求せず、一般のblock値式は追加しない |
| 観察 | 参照仮引数または`&place`からtagとcopy payloadを読む。move payloadの借用束縛と一般の寿命規則は追加しない |
| 所有 | copy型はコピーし、move型はenum全体を消費して選択payloadを取得する。既存structの部分moveは禁止のままにする |
| 互換性 | `match`はcontextualに扱い、既存の関数・型・module名を保持する。既にC予約名である`enum`を宣言keywordにする |

これらは[工程進行の委任](../workflow-delegation.md)に基づくagentの仮決定である。過去のmove仕様の「属性はstructだけ」「部分move禁止」と、参照仕様の「参照式はcall引数だけ」に対し、本featureが加える例外を[要件のBoundary Context](../requirements.md#boundary-context)に明記した。過去の承認済み文書は変更しない。

## 初回指摘と修正

初回は**REPAIR**、P1が1件・P2が3件。対象のUTF-8 LF SHA-256は`ff23c67f630a100323c301f739381f7224d88680fa1bc77a4ab035ae552eca1e`。

| 指摘 | 修正 | 再審査 |
|---|---|---|
| P1: `match (対象) {`だけでは既存のif/while条件の関数呼び出しと衝突する | 9.5に既存のif/while/for条件・空blockの受理、新しいbool式matchの受理、空armの拒否を明記 | RESOLVED |
| P2: arm外の同名使用を一律拒否するとshadowingと矛盾する | 4.3–4.4で通常の名前解決へ戻し、外側の同名束縛を使えるようにした | RESOLVED |
| P2: Unit結果を通常の値位置でも受理する読みがある | 5.1・5.3で式文と外側のUnit式matchのarmだけに限定 | RESOLVED |
| P2: 所有の到達性と戻り値充足を同一視している | 5.6で既存のreturn充足を維持し、6.6の所有状態の合流と分けた | RESOLVED |

上のshadowing、Unit、戻り値充足は草案と既存実装の食い違いとして修正した。contextual matchの問題は新構文と既存構文の衝突として扱った。

## Geminiの補助レビュー

`agy:reviewer`でGemini `gemini-3.8-flash-medium`へ日本語の読解レビューを依頼した。jobは`review-mwb8rcc4-91c1a62f`、終了コード0、判定は**COMMENT**。原文は`target/tagged-unions/requirements/gemini-review.md`に保存した。

初回の送信は自動承認レビューが個別のpayload承認不足として拒否した。利用者へ草案・brief・工程委任記録・リポジトリ名・対象revisionと送信先を示し、「この草案と関連記録をGeminiへ送ってよい」という許可を受けてから再実行した。

「unit variant」を「引数なしvariant」に統一し、`&mut`式を直接対象にする場合と`&mut T`仮引数を指定する場合を区別した。block armの後もcommaが必要で、最後だけ省略できることも明記した。Geminiは実装sourceや実行テストを確認しておらず、native品質審査の代用ではない。

## 最終判定

nativeの4指摘と補助の3指摘を一回の修正passで反映し、再審査は**PASS**。先の4件はすべてRESOLVED、追加の必須指摘なし。10要件・58基準を維持し、意味の変更がないことを含めて補助の文言修正も確認した。

最終UTF-8 LF SHA-256は`6680bbcaca6fe9857b127297625079e993275c90c615cc4481820b5f88eac643`。この版を`requirements.md`へ保存し、`spec.json`の工程進行の対象にする。原本、初回・最終機械検査、nativeの初回・最終判定は`target/tagged-unions/requirements/`に保存した。

保存後の記録監査で、上の表と再開メモの「所有matchはenum全体を消費する」という要約を、copy型はコピーするという正本の規則に合わせて限定した。要件本文と対象hashは変更していない。

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 要件の品質gateを通過し、委任に基づいて設計工程へ進める。
- EVIDENCE: 初回REPAIR、修正pass 1の後にnative PASS、Gemini補助COMMENTの反映、10要件・58基準、成果物hashの一致。
- GAPS: 設計・タスク・実装・提案構文の実行検証は未着手。FEATURE_GOではない。
- NOTES: `approved=true`は工程進行の仮許可。`human_reviewed=false`を維持し、正式承認・merge・releaseと区別する。
