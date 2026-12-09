# 実装前調査: tagged-unions

2026-11-11 JST、対象版`bc19e044c0b5420e667f67bce08f2341111d820c`。親がbriefを整理し、既存native childへ読み取りのみの調査を委譲した。contextは再利用している。これは次の機能の切り方と判断事項を調べた記録であり、要件・設計・実装の承認ではない。コンパイラ編集、テスト再実行、外部公開は行っていない。

## 候補の評価

単相tagged unionとmatchを先に実装する候補Aが自然との回答を得た。組込Option/Resultを先にしても、内部にはtag・payload・分岐検査が必要であり、汎用化には型引数か組込専用の特例が加わる。genericsまで一括導入する案は、現在の目的に対して広すぎる。親はこの判断をbriefの候補比較へ反映した。

## 実ソースで確認した判断箇所

| 箇所 | 現状と次の判断 |
|---|---|
| `src/types.rs:462`、`:493`、`src/semantic.rs:1816` | 型定義と名前解決はstruct・arrayを中心に構成される。variantを持つ名前付き型、module公開範囲、構築の型検査をつなぐ必要がある |
| `src/struct_graph.rs:28` | 包含グラフと生成順はstruct向け。structとunionが互いを含む場合も、全payloadの値包含で循環とC完全型の順を決める。空variantがあっても再帰payloadのサイズ問題は消えない |
| `src/semantic/typing.rs:1488` | 値位置のifを明示的に拒否する。値を返すmatchを採るなら、arm結果型、returnだけのarm、結果格納、評価順まで新しい契約が要る |
| `src/semantic/moves/flow.rs:769`、`src/semantic/moves.rs:31` | 所有状態はroot単位で、fieldからの部分moveは禁止。対象全体の消費、判別だけの観察、payload束縛の所有と全variantを含むmove分類を定める必要がある |
| `src/semantic.rs:1823` | 参照型は関数仮引数だけ。payloadの借用束縛を加えるなら、local参照、arm外への流出、元unionの再代入、defer captureとの境界を決める。初版で必要かを要件で判断する |
| `src/semantic/returns.rs:15`、`src/semantic/evaluation.rs:320` | armを所有状態の合流、完全式、戻り値充足、defer frame、評価計画の各走査へ接続する。全armがreturnする場合と、一度だけの対象評価を明示的に検査する |
| `src/codegen.rs:230`、`:602` | 型とstructの出力入口がある。標準Cのtag/payload表現、payloadなしvariant、内部名衝突、保持していないpayloadを読まない保証を設計する。C ABI公開と整数castは別の判断 |

構文、網羅性、重複arm、wildcard、payload形状、消費と借用、式/文、module可視性、配列・再帰・C境界の初版範囲を次の要件で決める。一般的なpattern、guard、`?`、genericsをこの単位に含める必要は、今回の調査では確認できなかった。

## グラフと確認範囲

projectは`C-Users-local-user-Documents-GitFiles-newlang_to_C`でrootを照合した。親は世代`2026-11-10T21:40:55Z`の型・AST・評価計画のsymbol、exact snippet、both方向traceを確認。子は世代`2026-11-10T21:43:41Z`を確認し、使用pathのcoverageを調べた。いずれもmetadata_changedの範囲は実ソースを読んで補った。file heuristicだけのtraceもあり、caller全体を網羅したとは主張しない。

型の追加による全変更箇所、構文案の受理/拒否、C表現の実行は、まだ検証していない。これらは要件・設計・実装で段階的に確認する。外部packageの追加は提案していない。
