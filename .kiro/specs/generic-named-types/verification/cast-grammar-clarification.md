# 既存cast文法の境界を明確にする

Task 2.1の別担当レビューで、`x as Plain < y`を型引数と誤認し、非genericの旧診断を変える回帰を発見した。primitive castだけを例外にする途中修正では、named/unknown/str/Unit/参照のcastが残った。

## 確認した矛盾と仮決定

既存`src/semantic/typing.rs:786-796`が受理する変換は整数型間だけ。generic型の利用位置を列挙する要件2.6はcast拡張を含めない。一方で2.1の一般的な「型の位置」と設計のcast seed収集は、変換先へ型引数を追加するようにも読めた。要件7.4の旧診断維持と合わせ、既存のcast文法を維持する境界を明記した。

- requirementsのBoundary/2.1、designのNonGoals/GenericTypeSyntax/seed説明、Task 2.1を限定修正した。castの参照・配列の再帰先まで型引数を読まない。seed収集は既存文法で書ける変換先の解決・誤り検査として残す。
- 閉じまでの先読みだけでは`x as Plain < y > (z)`も曖昧で、旧診断の維持を保証できない。変換先用の追加構文も今回導入しない。
- 要件8群42基準、16実行単位とgeneric型の必須利用位置は不変。元々受理対象でないgeneric型への変換を、部分parserの成功条件へ紛れ込ませない。
- 工程進行は継続委任に基づく仮決定で、正式human承認は保留する。

## 限定レビュー

`/root/generic_design_integration`が、変更条項・既存typing/parser・依存記述・件数・最終hashを直接確認しGO。必須修正なし。設計調査の保持contextによる読み取り専用の限定確認で、fresh contextでもTask 2.1の最終実装GOでもない。

| artifact | UTF-8 LF SHA-256 |
|---|---|
| requirements | `da749b781eb2529531136eeef29412167cefec2782c096da1e1d74862881f8c7` |
| design | `75efb619d8987a9430d343ea53fd3d34f74e6492f6044be795e7f48dad1e686c` |
| tasks（checkboxを未完了へ正規化） | `21eed27d71f333a3dccd1333e4851c6a97fc7f825e3175be23f75f52576598c4` |

初回全体審査は[要件](requirements.md)・[設計](design.md)・[tasks](tasks.md)、直前の位置情報説明修正は[source-position-clarification.md](source-position-clarification.md)。以前の承認を変更条項へ流用せず、今回の限定GOを記録した。

## 再現証拠

`target/generic-named-types/task-2.1/cast-diagnostic-probes/`に旧隔離compilerと未修正版の対照7組を保存。全て同じ絶対入力pathでexit 1・非C出力を確認した。named/unknown/str/Unit/&/&&は各旧診断から`expected >`へ、配列再帰は`expected ;`から`expected >`へ変わっていた。

`red-named-cast-diagnostics.command.json`は実装修復前の契約テストexit 101。旧診断の文面とSpanを固定した。修復後の対照・最終レビューは[Task 2.1](task-2.1.md)へ記録する。

修正前の標準検証は途中で意図的に停止した。`compact.command.json`のexit 4294967295と`target/test-logs/20261116T163824862Z-9f9d39fe875c4621b6d76df62a060c42/`を保持し、全段成功とは扱わない。
