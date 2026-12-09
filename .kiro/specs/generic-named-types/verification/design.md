# 名前付き型のgenerics設計審査

2026-11-17 JST。要件hash`3239b07e12273c63d51c79c0e54fb0a36c37a6538a5138b7c496d6db2a075578`に対する設計を審査した。

## 審査対象と判定

- 審査時HEAD: `5ae7083b2c1a552721e70843152f658f1acee344`。
- 対象: `target/generic-named-types/design-draft.md`。232行。
- 設計SHA-256: `c0b7285715452800836e828f493cc3ef14b1880c1e441cb1633cc02762e7da67`。
- 判定: GO。must-fixなし、修復passなし。同じbytesを`design.md`へコピーし、親もhashを照合した。

親が`kiro-spec-design`のreview gateで42基準の明示対応、境界・依存・再検証条件、具体的なfile配置、placeholder不在を機械確認した。別担当`/root/generic_design_integration`が草案と要件・調査を読み取り審査した。設計本文の著者はhostで、担当は本文とコードを編集していない。

## 確認した契約

型引数の収集、具体schemaの構築、制約の検査、凍結、本体を一度だけ解析する順序を確認した。patternの宣言ID照合、field/payloadのSpan表からの分離、宣言/具体型IDとorigin、具体化別のmove有効性、phantom引数の公開型検査とC storage保持の分離、間接的なABI拒否も確認した。

growth辺と強連結成分の判定は、分解や条件付き置換のない型式の契約と整合する。定数への収束、same-key phantom、仮引数の入替えを許し、無限growthと値包含循環を別の検査へ残す。parserの文脈限定token分割、pending優先、字句診断一回、先読みと回復の契約も確認した。

## 補助モデルの実行

親は`C:/msys64/ucrt64/bin/python.exe target/generic-named-types/growth_probe.py`を実行し、exit 0。graph判定と具体的な型集合の列挙を別の処理で照合した。有限の入れ子2、定数収束3、same-key phantom2、入替え4、定数reset3、exact循環1、未使用growthを含む正常例1のkey数が固定期待と一致した。直接・相互・入替えgrowthの3例は列挙の48件の観測上限を超え、graphもgrowthを検出した。全10組が一致し、stdoutは`target/generic-named-types/growth-probe.stdout.log`へ保存した。

列挙の観測上限は設計検証モデルだけの終了条件であり、製品の型展開上限には採用しない。この実行は例の照合で、全型式の数学的証明でも実コンパイラの受入証拠でもない。製品での有限/無限/包含循環の対は実装タスクで別に検証する。

## 制約と次工程

新しいnative threadを作れないhost上限のため、担当は既存の設計調査contextを再利用した。freshな独立レビューとは報告しない。技術的な別担当確認として扱う。担当は実装テスト・ccccを実行していない。設計段階ではcompiler sourceを変更していない。

設計の工程進行許可は[委任](../workflow-delegation.md)による仮決定として対象hashへ記録する。正式human承認・実装適合性・feature GO・merge・releaseは未判定。次はタスクの作成と実行順序の審査。
