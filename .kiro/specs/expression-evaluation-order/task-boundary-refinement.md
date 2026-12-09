# Task 4.2 / 5.1 境界の具体化

2026-10-02、task 4.1の実装中に、独立した読み取り調査でbaseline `fea7478` と設計の接合を確認した。要件・受理範囲は変更しない。工程進行の委任はworkflow-delegation.mdに従い、人間の個別レビュー済みとは記録しない。

## 判定

4.2でOrderedAggregateをcomma値として返すだけでは、既存MemberAccess/IndexAccessが `(構築prefix, p).array[i()]` を作り得る。C99でcomma結果はlvalueではなく、配列memberを次のsequence point後に読む危険がある。scalar fieldの即時読出しがすべてUBという主張ではない。

4.2にliteral rootの最小prefix/tail transportを含め、`(構築prefix, p.array[i()])` を生成する。最大chainにあるReadAccess計画は添字captureが空でもroot backingの接続指示として扱う。一般の添字capture、call-result rootの統合、placeは後続taskのまま。

内部helperは構築prefixと安定したroot identifierを分離し、文字列分解でprefixを回収しない。現在処理中の計画だけを消費し、添字内部の独立計画や同siteの別役割を維持する。

## 独立確認

- baseline `src/codegen.rs` のmember/index描画は子CExprへ直接projectionする
- `src/semantic/evaluation.rs` はOrderedAggregate rootの最大chainに空indicesを含むReadAccessを既に用意している。型計画の変更は不要
- 宣言順と逆のfieldからscalarを読む、配列fieldを呼出し添字で読む、nested chain、添字内の独立計画を4.2の検証に含める
- この調整は承認済みprefix/tail設計を各増分でも守るための実装順の具体化で、新しい言語意味論ではない

根拠: [C99 N1256 §6.5.17p2・脚注97](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf)。調査はactiveな4.1編集を根拠にせず、指定baselineを読み取った。
