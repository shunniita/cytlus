# タスク計画の審査

2026-11-17 JST。要件42基準、設計hash`c0b7285715452800836e828f493cc3ef14b1880c1e441cb1633cc02762e7da67`に対応する9大項目・16実行単位を審査した。実装は直列で、並列markerと省略可能な検証taskはない。

## 初回と修正

初回draft hashは`9df7820bfa2bcd931944da4d6b2c0a0e9b4550acc1e479692f60748740fa2dba`。別担当の補助確認はNEEDS_FIXESで、具体型集合の凍結より後にmove分類と置換配列制約の実装が置かれていた点を指摘した。`Holder<[MoveToken; 1]>`の禁止とinstance別有効性が凍結前に完成しない反例が根拠である。

一回の修正で4.2をmove・resolved配列・instance有効性・値包含循環の検査と凍結へ変更し、4.3を凍結済みschemaとglobal/公開型/ABIの統合として追加した。5.2は消費・参照・観察・deferへ絞った。要件・設計の変更は不要だった。

## 最終判定

- VERDICT: PASS。
- 現行tasksのLF SHA-256: `796839699fe6c92ff7dee3efb9a7dcb730fd793af2e16b1cbd6d2b1ed3296d0f`。
- 全42基準の対応、16単位の境界と観測可能な完了条件、工程の順序、依存、検証準備と最終統合を確認した。
- 審査後の同じbytesを`tasks.md`へコピーし、親がhashを照合した。

## Review modeと制約

`kiro-spec-tasks`のtask-plan gateとStep 3.5を適用した。fresh threadを作れないhost上限のため、sanity review modeは`inline`。親が数値ID・42基準対応・境界・完了条件・順序を確認した上で、保持されている別担当`/root/generic_design_integration`にも読み取り補助確認を依頼した。別担当は初回の問題と一回の修正を確認してPASSとした。研究contextを再利用しており、fresh independentとは報告しない。

最初の機械確認ではPowerShellのstdin encodingで日本語の検索文字列が変わり、完了条件の検出が失敗した。文字列をUnicode escapeにして再実行し、文書を弱めずに16単位の確認を通した。これは製品テストの失敗ではない。

taskの完了や実装適合性を確認した記録ではない。[委任](../workflow-delegation.md)による仮の実装進行許可を現行hashへ記録し、正式human承認・feature GO・公開は保留する。
