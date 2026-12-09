# 調査と仮決定

## 既存経路の実測

基点は`74b00e699bdd1234a3ff4026925d0dacf9156c4e`。通常の整数・bool・Unit関数とextern callを含むCyanから生成したCを、別TUのC mainから呼んだ。
gcc/clang×C99/C11/C17/C23×O0/O2の16構成でbuild/link/run成功。C→Cyan→Cの往復も含む。
同じ有効な入力の関数に`#[export]`だけを付けると、現行compilerはCを出力せず拒否した。
原本C、C caller、binary hash、完全command・stdout/stderr・終了値は`target/c-export-discovery/record.json`。
これは実現性と未対応構文の証拠であり、exportの実装済み証拠ではない。

## 公開する契約

既存generatorは通常のprototypeと関数定義を出力しており、属性は一般的な可視性機能として導入しない。
追加する価値はC向けsignatureの制限と固定symbolの保証である。未指定関数の一律static化・隠蔽や、合成mainの削除用modeは追加しない。

[WG14 N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)の6.2.2p5は、storage-class指定のない関数のlinkageをextern指定と同様に扱う。
5.1.2.2.1p1はhostedのmainにint戻り値と所定の引数形、または同等・処理系定義の形を定める。
初版はCアプリケーション側が入口を持つscalar APIへ絞り、公開mainは拒否する。これは仕様範囲の仮決定であり、Cがmainを一律禁止するという主張ではない。
5.2.4.1の外部識別子の有意31文字と、既存externの同一target ABI・互換prototypeの前提を引き継ぐ。

## source根拠と索引の制約

projectは`C-Users-local-user-Documents-GitFiles-newlang_to_C`。root一致、ready、generation `2026-11-01T13:00:12Z`を確認した。
codegen内generate関連の限定検索は8件・has_more=false。generateは327–466行、generate_functionは556–580行。
compile→generateのinboundは確認できたがoutboundが0件のため、calleeの網羅性の根拠には使わない。
ast/codegen/semantic/main/libのcoverageはmetadata_changedだったため、実ソースの該当範囲を直接読んで補った。
属性外のexportはkeyword lookupで通常のIdentとなる。新しい公開指定によって既存の識別子利用を予約語化しない。

## 設計の追加調査

対象HEADは`a514fc2d9243e70d93c9ba5617e3fbc7f4776da6`。独立のnative expertが接続点を読み取り調査し、担当agentが全要件と合わせて設計を統合した。
追加調査の索引世代は`2026-11-01T13:15:05Z`、full/complete。関連検索のページ送り・trace・coverageを確認し、metadata_changedの対象は実ソースで補った。

- `FunctionDef`の構築はparserだけだった。通常関数列に属性Spanを加え、別のexport関数列やdummy bodyを作らない。
- `parse_program`と`synchronize`に加え、未閉鎖本体の`parse_block`も後続の属性付き宣言への回復を担う。既存の前進保証と二重診断抑止を保つ。
- `collect_globals`、外部名検証、型確定後の外部型検証が接続点。本体検査は通常関数のまま残す。mutの拒否はparserだけではなく、既存semanticの`collect_params`が行う。
- `CNames::build`はexternがある場合だけ31文字上限を使う。exportだけの入力にも同じ固定名規則を適用する。
- E2E runnerは同名C sidecarを別source引数として既に使う。runner変更は不要。snapshotは同じCyan corpusを使うため新規fixtureの期待Cも追加する。
- 既存`tests/diagnostics.rs`の未知文字2件testは`#`を含む。新tokenを字句エラーとして要求し続けず、引き続き未知の2文字へ入力を変え、属性の構文診断を別testで確認する。件数や診断集約を弱めない。

## 設計の統合判断

### Generalization

extern宣言とexport定義は方向が違うが、固定symbolとscalar signatureの条件は同じである。既存の名前・型検証を共用し、通常関数のbody・call型検査は共用のまま保つ。汎用foreign interfaceや属性frameworkへ広げない。

### Build vs. Adopt

lexer/parser/ASTの小さな拡張以外は、既存のsignature、CNames、標準Cの外部linkage、E2E sidecar、CapturedCommandを採用する。追加crate・wrapper・header生成・library modeは不要。採用する既存経路は実現性probeの全16構成でも確認できた。

### Simplification

追加データは通常FunctionDefの`Option<Span>`に限定する。FunctionId順を変えず、公開用のbodyや呼出しlookupを作らない。generatorは現在のprototypeと定義を使い、属性の参照が不要なら変更しない。CNamesの固定名有無の条件を広げる。通常E2Eは既存runnerを使う。

設計の独立レビューでは、非復帰probeを通常corpusから分ける具体pathと実行入口が不足していた。通常E2Eはtimeoutを失敗として扱うため、その条件を弱めず、`tests/c_export/`へ非復帰入力・C sidecar・CapturedCommandを使う専用の補助probeを置く。起動前timeoutとの混同を防ぐ入口markerと、有限復帰する対照も要求する。任意のfixture commandを実行する汎用runnerへは広げない。

## 利用した手順

`kiro-spec-design`のlight discovery、design synthesis、review gateと既存Ponytailの最小変更方針を使った。設計の統合判断は主担当のcontextで行い、接続点の読み取り調査のみ委譲した。新依存はなく、追加のlibrary調査は不要だった。
