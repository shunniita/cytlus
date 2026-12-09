# Research & Design Decisions

## Summary

- **Feature**: `move-types`
- **Discovery Scope**: 既存の意味解析への拡張。調査開始版は`79d745a`。要件・設計の正式承認は保留。
- 型付けの走査へ移動状態を直接追加すると、現在のforとdeferの解析順序を実行順と取り違える。型解決済みの宣言と束縛の対応を再利用する後段の検査を採用する。
- 属性・型の分類、利用可能性と制御フロー、deferの保護を分けて検証する。実行時の所有状態や外部crateは不要。
- 使用したスキルは`ponytail`、`orchestrator`、`codebase-memory`、`kiro-spec-requirements`、`kiro-spec-design`、`agy:reviewer`、`agy:jobs`。既存の仕組みを調べ、要件・設計を独立レビューしてから次工程へ進む。Geminiの文章レビューは補助とし、技術契約はnative reviewerで確認した。

## Research Log

### コード探索の根拠

codebase-memory-mcpのprojectは`C-Users-local-user-Documents-GitFiles-newlang_to_C`、rootはこのcheckout。`list_projects`と`index_status`でreadyを確認した。最初の索引世代は`2026-11-10T12:52:23Z`、後続のcoverage応答は`2026-11-10T16:33:32Z`だった。対象Rustのcoverageに記録された欠落はないが、freshnessは`metadata_changed`だったため、以下の実ソースを直接読んだ。索引が完全であるという主張には使わない。

- `src/parser.rs:313`の`parse_attributed_item`と`:405`の`parse_attribute`: 属性の列、重複、対象、`pub`との順序を共通に扱う。`#[move]`もここへ追加でき、lexerの予約語は不要。
- `src/ast.rs:42`の`StructDef`: `repr_c`と`public`は属性のspanを持つ。move属性も同じ形を候補とする。
- `src/semantic.rs:673`の`analyze_semantics`: 全体宣言の解決、本体の型付け、参照の完全式検査が終わってから、診断がなければモデルと評価計画を作る。
- `src/semantic.rs:1902`の`DeclarationTypes`: 宣言spanから型を引ける。`src/semantic/references.rs:32`の`ReferenceTable`は使用spanと宣言spanの対応をすでに持ち、`:78`の`place_path`はfield・添字を含むrootを返す。別の名前解決器を作る必要はない。
- `src/semantic.rs:2315`の`analyze_defer`: defer本体は登録箇所で型付けする。移動は脱出時に起きるため、この処理で所有状態を消費してはいけない。
- `src/semantic.rs:2458`のfor解析: 型付けは条件、更新、本体の順に走査する。所有検査は初期化、条件、本体、更新という実行順が必要。
- `src/semantic/returns.rs`: 戻り値充足の既存判定はloopをreturn経路とみなさない。所有検査の到達性を導入しても、既存の戻り値充足の受理条件は変えない。
- `src/codegen.rs:846`の`generate_statement`: 通常の式文とfor更新式をそのままCの式文にする。move型の値を捨てる式文は厳密警告下の`unused-value`も検証対象にし、既存の非move出力を変えない。
- `src/modules.rs:375`: 解析済みのstructをmodule ID付きで統合する。属性を持つAST自体を移すので、独立した型構文やmoduleの名前規則は追加しない。

graphの`analyze_bodies`のinbound/outboundも確認した。呼び出し側は`analyze_semantics`とtest helper、呼び出し先には`analyze_statements`と`ScopeStack`がある。設計時には新しいpassの入口を既存の意味解析に限定する。

### 既存記録との区別

参照機能の最新完了記録を独立reviewerが現物と照合し、493入力・再利用216入力のhashに不一致なし、保存された必須検証の成功を確認した。親agentはPR #60のremote HEADが開始版と一致し、CI6件SUCCESS、OPEN/CLEANを確認した。既存テストの再実行ではない。

`ownership-review.md`の「参照がない」「値はすべてコピー」という現在地の節は参照導入前の調査記録で、末尾の実装順序には参照機能の完了が記載されている。本specでは実装済みの第二級参照を前提とする。

`tech.md`のmodule項目には「タスク1.1–3.3完了、feature検証待ち」「到達可能性は対象外」という古い状態が残っていた。現行の`module-imports`/`module-reachability`の検証記録に合わせて修正する。

## Architecture Pattern Evaluation

| 候補 | 利点 | 不採用または追加検証が必要な点 |
|---|---|---|
| 既存ScopeStackに移動状態を追加 | 名前と型の情報が近い | 型付け順と実行順が異なり、loopの再解析で型付けの副作用を繰り返す |
| 型付け後にASTと解決済み表を検査 | 既存の型付けとC生成を保ち、実行順だけを扱える | 束縛ID・部分値・defer内部localを既存表から正確に読む必要がある |
| 汎用CFG/SSAの導入 | 将来の最適化にも使える | 今回の構造化された制御フローには広すぎる。break/continueも未実装 |

## Design Decisions

構造化ASTを型付け後に検査する方式を採用した。既存の型表・束縛表・呼び出し表を再利用し、CFG/SSA、runtime flag、外部crateは追加しない。SpanにはOrd/Hashがないため、小さい状態表は既存の宣言表と同じVecで保持する。codegenへはdiscard位置だけを渡し、`src/validated.rs`に読取入口を置く。純粋なmove値の式文も`(void)`で捨て、厳密なC警告を通す。

設計レビューで、全体代入左辺はdeferのcaptureから除く必要が明確になった。field更新と右辺の使用はcaptureへ含める。また、無効型への依存と解決表の欠落を関数の適格性へ集約し、既存診断から派生した所有エラーやpanicを防ぐ。完全な独立関数の検査は続行する。詳細と対象hashは[設計レビュー](verification/design.md)に保存した。

要件の独立レビューでは、deferの登録時の保護を外側束縛だけに限定した。defer内部localは実行時に初期化・消費を検査する。全体再初期化は許す一方、fieldへの代入の右辺でrootを移動してから書く形は拒否する。

型全体の移動に限定し、move型fieldの置き換えも初版では拒否する。これは部分move禁止から必然の制約ではなく、利用者未承認の範囲の仮決定。必要になれば、移動しない上書きと参照先の制約を別途見直す。

## Risks & Mitigations

- loopを1回だけ調べると次の反復の使用を見落とす。固定点または同等の保守的な反復解析を設計し、再初期化とreturnを含む反例で検証する。
- deferの内部localを外側captureとして保護すると正常な後始末を拒否する。宣言spanを使い、登録時と実行時を分ける。
- 型付けや名前解決の失敗から所有の派生診断を作らない。既存の診断回復を維持し、正常な独立関数の検査と両立させる。
- 所有の検査は解放保証ではない。文書・例・仮決定の一覧で、この限界を明示する。
