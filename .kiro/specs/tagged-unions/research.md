# Research & Design Decisions: tagged-unions

## Summary

- 2026-11-12 JST。開始版`181ed2300ccbe9a55ca8376746f7c06ac101f282`、`feat/tagged-unions`。要件hashは`6680bbcaca6fe9857b127297625079e993275c90c615cc4481820b5f88eac643`と一致した。
- Discovery Scope: 既存コンパイラの拡張。`kiro-spec-design`のintegration-focused discoveryを適用し、型・構文・C境界を親、所有・参照・defer・評価計画を別のnative expertが読み取り調査した。新規libraryは不要。
- `codebase-memory`のVerify手順を使用。graphはproject/root/branch/HEADが一致、世代`2026-11-10T22:17:50Z`。根拠pathのcoverageはno_recorded_issueだがmetadata_changedだったため、該当sourceを直接読んで補完した。graphの無欠落・全caller網羅は主張しない。
- 設計gateに通る前の草案は`target/tagged-unions/design/design-draft.md`。独立レビューPASS後の設計と対象hashは[審査記録](verification/design.md)に記録した。この調査記録単独では正式承認や実装完了を意味しない。

## Research Log

### 型と包含の既存境界

| Source | 確認した契約 | 設計への反映 |
|---|---|---|
| `src/types.rs:462`, `src/types.rs:493` | ResolvedTypeはStruct/Array、出力順はTypeDefinition | EnumId/Enumを追加し、既存StructIdは保持 |
| `src/semantic.rs:54`, `src/semantic.rs:966`, `src/semantic.rs:1816` | RawGlobalIndexとStructResolver、Rejected/Missing、型位置の制約 | named-typeの共通検索へ拡張し、constructorをlocal名から解決しない |
| `src/struct_graph.rs:28`, `src/struct_graph.rs:47` | 循環検査と配列wrapperを挿入する定義順 | 全variantのpayloadを含め、struct/enumの共通包含グラフへ拡張 |
| `src/modules.rs:336`, `src/reachability.rs:125` | ModuleId付与、使用型閉包 | enumと全payload、全arm使用を接続 |
| `src/semantic.rs:1541`, `src/semantic.rs:1584` | repr(C) fieldとextern/export型の許可集合 | enum含有を明示拒否し、一件の違反に重複診断を出さない |

`resolve_type`のboth方向trace（depth 1）は6 callersと9 callees、ページ残りなし。呼び出しにはscopeの解析・global解決・戻り型・castがあり、struct-only resolverの変更を型注釈だけに限定できない。heuristicの低信頼edgeは根拠に使わず実ソースを読んだ。

### 構文の衝突と回復

`src/parser.rs:663`の条件mode、`:950`のIdent prefix、`:1219`の副作用のないlexer clone先読みを確認した。`src/lexer.rs:242`は現在単独colon、`src/token.rs:54`以降はtoken定義。構文はcontextual matchとし、if/whileの関数呼び出し後の空blockを保持する。for条件はsemicolonが境界になる。

先読みは対応括弧とarm headerだけを読み、診断を保存しない。実解析時にだけ字句診断を登録する。全tokenの事前読み込みやparser全体の置換は必要ない。`enum`を同期点へ追加し、既存の式末尾/文block末尾のtoken位置契約を維持する。

### 所有・参照・deferの接続

別担当は`src/semantic/moves/flow.rs:52`のFlowExit join、`:630`のblock scope除去、`:654`のif分岐、`:578`のdefer使用収集、`:612`のunwind、`:727`のloopを確認した。arm binderの追加前の長さを保存しないと、check_blockだけではbinderが外へ残る。

`src/semantic/references.rs:172`は完全式内のmutating callと使用場所をまとめて比較する。新節点を単に再帰走査へ足すと、観察済みsubjectに対するarm内更新を拒否する。match内部のsubject/armのphaseを区別しつつ、外側callの別引数には全armの使用を合算する。

`src/semantic/returns.rs:19`のreturn充足は所有の到達性と別に保つ。defer内の新しいbinderは外側captureに含めず、全armが使う外側値は保護する。

### 評価計画・C名・結果値

`src/codegen/sequencing.rs:309`の場所生成、`:190`と`:388`のaggregate backing/projection、`src/codegen.rs:197`の配列wrapper、`:211`のreadonly pointer、`:776`のreturn評価→deferを再利用する。

`src/cnames.rs:555`の通常local名は綴り単位、`:789`以降のtemp slotは完全式ごとに再利用される。pattern束縛は宣言Span別の名前と、arm block/deferを通して生きる固有storageを必要とする。`references.rs:61`/`:78`の宣言identityを下流へ渡し、`codegen.rs:1077`のIdentifier描画で参照する。式armを独立した完全式として再採番しない。

`PlanLedger`は描画済みplanのsite/kindを追跡するため、新節点の計画も登録する。deferの再描画と未使用関数の除外がある既存契約を維持する。

### 標準C表現の小実験

[WG14 N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf)の6.5.15、6.5.16.1、6.5.17、6.7.8を確認した。同じ構造体型を条件演算の結果とし、commaでcaptureを先行できる。unionの指定memberだけを初期化し、配列は既存wrapperを使う。

`target/tagged-unions/design/lowering.c`は手書きの実験であり、Cytlusからの実生成Cではない。array wrapperの条件結果、選択armだけの副作用、観察payload取得後の元値更新、void結果、nullary初期化を終了コードで検査した。source SHA-256は`348df1a89709aa15c483afc2d083fdc448906062fafe6f338172c4733a798cf23`。

`powershell -NoProfile -ExecutionPolicy Bypass -File target/tagged-unions/design/check-lowering.ps1`をプロセス内のPATH先頭に`C:\msys64\ucrt64\bin`を置いて実行し、exit 0、gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/`-ffreestanding`の32/32がcompile/run exit 0だった。`-Wall -Wextra -Werror -pedantic-errors`を使用した。

初回はGCCの16構成がcompile exit 1・stderrなし、Clangは16/16だった。PATHを明示後に同じsourceで全構成が通過した。初回のJSONは`lowering-results-initial.json`、最終command/hash/exitは`lowering-results.json`、各stdout/stderrは同directoryへ保存した。最初の直接ps1起動は実行ポリシーで拒否されたため、設定を永続変更せずchild processの指定で実行した。

この実験のfreestanding laneは`-ffreestanding`でのhost上実行であり、Cytlusのfreestanding prelude・custom trap・停止契約の検証ではない。featureの正式matrixはそれらを別に検証する。

## Architecture Pattern Evaluation

| 選択肢 | 利点 | 限界 | 判断 |
|---|---|---|---|
| 既存型・site表・完成計画を拡張 | module/所有/生成の境界を保てる | ASTの既存走査への接続が必要 | 採用 |
| matchを一般的なblock値式IRへ変換 | 広い制御フローを扱える | 未要求のblock値式と新IRが増える | 不採用 |
| matchをすべて先行C文へhoist | 文の描画だけで書ける | 短絡・loop条件・非選択armを壊す | 不採用 |
| helper関数・heapでvariantを表現 | 実装を独立させやすい | captureと所有契約を変え、実行時依存が増える | 不採用 |

## Design Decisions

### 型の包含だけを一般化する

structとenumが値として互いを含めるので、同じ包含グラフと完全型順を必要とする。NamedTypeIdはこの実際の共通性に限定する。generics、任意型class、別のglobal registryは作らない。非enumの安定順を実装前baselineで固定する。

### 標準Cと既存wrapperを採る

条件演算とcomma、struct/union代入で式matchを表せるため、外部libraryもGNU拡張も採らない。配列は既存wrapperへ乗せる。Cの一時aggregateの寿命をまたぐprojectionは既存backing storageへ格納してから行う。

### pattern storageの寿命を明示する

通常の完全式tempの再利用規則へpattern binderを入れると、文armの後続文で値を破壊する。宣言Span別の固有storageを既存temp割当へ追加し、roleで区別する。汎用allocatorや新しいscope再構築は不要。

### 参照検査はphase境界だけ拡張する

観察後の更新と外側call引数の重なりは異なる契約である。match内部の順次/排他phaseだけを参照検査へ伝え、既存callの保護期間は短縮しない。全armの和集合を使う外側検査を残す。

## Risks & Mitigations

- 新ASTの走査漏れ: 型・参照・move・defer収集・戻り値・評価候補・AST位置検索・名前収集・保持をタスクで列挙し、最終compile入口から検証する。
- 構文先読みの誤認: 通常match関数とbool式matchを同じ条件位置へ置いたfixture、空block、入れ子と不正patternを固定する。
- C名/slotの衝突: 同名pattern、外側同名local、複数match、defer、再帰呼出しを実行する。
- 未使用宣言の検査漏れ/型欠落: 非root enumの保持・除外・全payload完全型をmodule fixtureで検査する。
- 環境: 現shellで`pwsh`はPATHから見つからず、過去のmove-types検証にある7.6.9の実体も存在しなかった。sandbox外の読み取り確認で現在の実体は`C:/Program Files/WindowsApps/Microsoft.PowerShell_7.7.0.0_x64__8wekyb3d8bbwe/pwsh.exe`と判明し、version表示はexit 0、7.7.0だった。sandbox内ではこの実体へのアクセスが拒否されるため、runner実行は既存の実行承認機構を使う。Nodeはmise shimの起動に失敗したが、既存の`AppData/Local/mise/installs/node/24.21.0/node.exe`で文書検査を実行できた。C実験ではGCC実行にUCRT64 binのPATHが必要だった。ユーザー共通設定は変更していない。

## References

- [実装前調査](discovery-review.md)と[要件レビュー](verification/requirements.md)。以前の証拠の位置は開始版sourceで再確認した。
- [構造steering](../../steering/structure.md)、[技術steering](../../steering/tech.md)、[設計skill](../../../.agents/skills/kiro-spec-design/SKILL.md)。既存の依存なし・完成計画境界と設計gateを使用した。

## 文書と実装の差

調査時点で、`struct_graph.rs`のmodule説明はstruct専用、APIもstruct専用である。本featureでは名前を含む全体のrenameを先行せず、包含の責務を拡張して該当説明を更新する。`:19`の「Task 4.12まで接続しない」というコメントは`semantic.rs:708`の実際の接続と一致しないため、同fileを変更する実装単位で修正する。

`product.md`のPhase 3表記、`roadmap.md`のOverviewが型解析導入前を説明すること、`structure.md`のbrowser/localStorage制約は現在のCLIコンパイラ実装と対応していない。後二者のうちroadmapは同文書内に歴史的説明と明記されている。設計は現在のsourceと最新feature契約を使い、製品全体の方針更新はこの設計工程へ混ぜない。
