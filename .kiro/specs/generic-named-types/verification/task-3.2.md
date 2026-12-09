# Task 3.2: 有限の具体化と無限展開の区別

## Scopeと原本

- 開始HEAD: `5d8c21d9b14b7c94edfc9f35cd3b5103cc2b2932`、branch `feat/generic-named-types`、事前clean。
- 固有原本: `target/generic-named-types/task-3.2/start/`のtracked.zip、HEAD/status/staged/unstaged原ログ、開始Rust/Cargoのraw hash。開始raw byteはTask 3.1のtested-inputs.zipからも復元できる。
- Rust対象は`src/semantic/generic_types.rs`、追加`src/semantic/generic_types/growth.rs`、`tests/generic_types_contract.rs`の3ファイル。Cargo、旧fixture/期待C、要件・設計・tasks条項は不変。正式human承認は保留。

## 停止判定と要求境界

宣言と仮引数位置をnodeにし、field/payloadの全Applyを入れ子も含めて列挙する。使用先の各実引数に現れる元仮引数から辺を張り、実引数rootから仮引数までにArrayまたは別Applyがあればgrowthを付ける。使用先head自身はgrowthに数えず、定数引数から依存辺を作らない。

反復処理によるKosaraju法で強連結成分を求め、内部growth辺を含む成分の宣言への具体化要求だけを拒否する。node数に応じたheap上のVecを使い、SCC走査をcall stackの再帰や任意深さ制限へ依存させない。既存StructGraphは値包含DFSと安定出力順を扱うので、その意味と診断を流用しない。

TypeDeclarationsのcheck_expansion_requestを用意し、現在は保存済みclosed_usesから内側の型引数を先に検査する。独立した引数を続けて検査し、不正な引数があれば外側の派生診断を抑止する。各Apply自身のSpanへ診断する。未使用のgrowth template全体を一律拒否しない。

任意引数の展開や具体schemaをここで複製して作らない。signature/本体を含む全使用の収集と、この要求検査の具体builderへの接続はTask 4.1。同じ具体keyの予約と再訪も4.1、実field/payloadの値包含循環は4.2で扱う。公開generic成功と機能全体の完了は未達で、Task 6.2までのguard/成功期待のignored testを維持する。

## 実行証拠

以下のlabelは`target/generic-named-types/task-3.2/`配下。各command.jsonにargv/cwd/時刻/timeout/exit/stream hash、対応stdout/stderrに完全raw logを保存した。Windows/toolchainと旧固定corpusはTask 1と同じ。

| label | 結果 |
|---|---|
| red-growth | exit 101。閉じたGrow要求に旧pending guardしか出ない実際の未実装を確認 |
| green-growth | exit 0、内部6成功（Task 3.1の3件と新3件） |
| green-contracts | exit 0、17成功/1 ignored。閉じたstruct/enum/phantom型引数のgrowth拒否3入力を含む |
| clippy | exit 101。独立oracleテストのrange loopを指摘。iterator+enumerateへ変え、期待と判定式は維持。元ログを保持 |
| clippy-fixed | `cargo clippy --locked --offline --all-targets -- -D warnings`、exit 0 |
| rust-all | `cargo test --locked --offline --all-targets`、exit 0、30群1,489成功/1 ignored |
| build / fmt-check | cargo buildとcargo fmt --check、各exit 0 |
| cccc-json / cccc-table | 変更3ファイル、65関数、parse error 0、各exit 0 |
| compatibility | exit 0、開始版との既存636観測がraw byte/exit一致 |

要求の内部tableは12例。有限Holder、定数収束、同key phantom、入替え、定数reset、直接/相互/入替えgrowth、値包含循環との区別、未使用growth、growth経路の定数reset、enum/struct相互を検査した。設計前の補助モデル10対のscript hashもresearch記録と一致したが、この原モデルを製品の成功証拠には数えない。

SCCは3頂点の全512有向グラフで、独立したFloyd-Warshallの相互到達性と全node対が一致した。1万頂点の循環も反復処理で成功。固定深さの上限を製品へ導入していない。

request-probesの8入力は新CLIを実際に起動し、各10秒の外部timeout内にexit 1・空Cで終了した。直接/相互/入替え/enumはgrowth診断各1、独立2引数は2、内側失敗の外側抑止は1。未使用growthと有限swapはgrowth診断0で、現段階のpending guardによる拒否だった。後者を公開generic成功へ数えない。

ccccは同じ1.8.0・設定探索・`--no-cache`。前後表はcccc-comparison.json。collectは認知34→35/循環17→18、bindは37/21を維持。追加のgrowth buildは14/9、SCCは31/14、Apply列挙は5/5、仮引数辺の収集は5/6。名称や数値だけのために関数を分割していない。

最終source/tests/Cargo 523入力はtested-inputs.jsonに固定した。変更境界に対応する全Rust・静的確認と旧版比較を実行し、Task 2.1の標準14段は当該版の証拠として保持する。最終feature標準suiteと32構成はTask 9まで未達。

同じ523入力のraw byteをtested-inputs.zipへ保存して全entryを再照合した。zip SHA-256は`5646162ea21737157f261431d157fe1ff8f3f4d572c7506193c5fc4ae8fb6c9c`。開始72入力もTask 3.1のraw archiveと一致した。互換原ログは`target/generic-named-types/task-1/compare-20261116T180103583810Z/`、comparison.json SHA-256は`d5b27bdd144aad274821ca038a6812632ddd36c8977ea5e1ab29301bd0823201`。636観測の全列、互換と本task/対照の合計1,158 commandの全stream hash、固定入力/原本・cccc本体・比較compilerを再照合して不一致なし。evidence-check.jsonに記録した。

graphはroot一致ready、generation `2026-11-16T17:52:44Z`。関連3pathのcoverageはno_recorded_issueでもmetadata_changedなので実sourceを根拠とした。SCC名の索引検索はsrc範囲で0件/has_more false。rgと直接読込でStructGraphの実装を確認し、新growthファイルは直接読んだ。索引完全性は主張しない。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 3.2
- MECHANICAL_RESULTS:
  - Tests: PASS。保存済み全Rust 1,489成功/1 ignored、内部6成功、契約17成功、CLI 8対照、636観測を再利用し直接照合。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。clippy-fixed/build/fmt-check、cccc 3ファイル/65関数/parse error 0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 必須修正なし。有限phantom・入替え・定数reset、独立引数の継続、内側失敗時の外側派生抑止を確認。
- REMEDIATION: なし。
- SUMMARY: Task 3.2の範囲を満たす。別担当も523入力hash、task内20 commandの全stream、636観測の全record一致を直接確認した。
- NOTES: `/root/generic_design_integration`による保持contextのread-only review。freshではなく、編集・重い再実行・MCP再照会をしていない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: generic-named-types Task 3.2の仮引数growth/SCC判定と要求拒否境界。
- EVIDENCE: 上記の実RED、12要求例、512グラフ、1万頂点、公開契約とCLI対照、全Rust、静的確認、523入力。
- GAPS: 具体builder・全使用収集・公開受理とfeature検証は後続taskであり、本taskの完了に含めない。
- NOTES: 仕様hash/原本/523入力/完全ログと別担当APPROVEDを確認した。次はTask 4.1。正式human承認・feature GO・公開は未判定。
