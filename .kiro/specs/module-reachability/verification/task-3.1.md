# Task 3.1 受理・診断・出力の不変を検証するの完了検証

- STATUS: VERIFIED
- CLAIM: 新規`tests/reachability.rs`が、比較基準のmanifest全26件（13入力×2 profile、受理20・拒否6）について、受理・拒否の一致、診断の文字列の完全一致、拒否時のC不出力を確かめる。受理した入力では、基準と本機能の生成Cから宣言・定義・helperの単位を別々に切り出し、単位のbyte一致・相対順序・空の節の見出しがないことを確かめる。期待値に`KeepSet`を使わない。manifestはstdだけの小さなJSON readerで読む。
- EVIDENCE: `cargo test` 1,193件成功（`--test reachability` 9件）、fmt・clippy exit 0、cccc exit 0。期待値を3種類一時的に変えると、いずれもexit 101で失敗した（`target/reach-task31/std-only/verification.md`）。
- NOTES（担当agent）: 最初の実装は`serde_json`をdev-dependencyに加えたため、steeringの「外部crateを追加しない」に従って取り除かせ、stdだけで読む形にした。manifestは既存の全module caseと本specの追加入力を含むが、E2Eとsnapshotの単一ファイルの入力は列挙していない（単一ファイルの不変は既存のsnapshot 120件で確かめる）。
