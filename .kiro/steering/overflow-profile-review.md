# Bare整数演算のoverflow規則 再審議メモ

## 状態

- 判断状態: **承認済み**
- 承認: 2026-09-10、`SG-OVERFLOW`はB
- 現行の正本: `tech.md` と `roadmap.md` の常時trap + 明示的wrap
- この文書の効力: 比較と承認理由の記録。実装完了を意味しない

## 承認した方針

**B: bareな整数演算は常にtrapし、wrapは明示的な操作として提供する。**

これは仕様上の方針転換である。一方、profile選択が未実装の現コンパイラはbare演算を常にtrapするため、実装の変更は最小で済む。Bなら同じ式の結果が将来もprofileに依存せず、release wrapのloweringとprofile別テスト行列も不要になる。

前回Bを棄却した理由は、checked helperの分岐がreleaseにも残り、原則2「Zero-cost Abstractions」と噛み合わないことだった。Bでは、意図してwrapするhot pathに明示的な`wrapping_*`を使う。ゼロコストの経路を必要な場所で選べるため、bare演算の安全性をprofileごとに変える必要はない。helperの命令数削減は別の実装判断であり、言語の意味を決める理由にはしない。

## 比較

| 観点 | A: debug=trap / release=wrap | B: 常時trap + 明示的wrap |
|---|---|---|
| 現実装との差 | release loweringとprofile選択が必要 | bare演算は現実装を維持できる |
| 安全性 | debugではtrap、releaseでは値をwrapする | bare演算は常にtrapし、wrapは明示した式だけ |
| 意味の一貫性 | profileで変わる | profileに依存しない |
| wrapの可視性 | bare演算に暗黙 | 呼び出し箇所に明示 |
| 生成コード量 | checked helperに加えてportableなrelease loweringとprofile別経路が要る | bare演算はchecked helperを維持し、明示的wrapを使う箇所だけloweringを足す |
| 実測性能 | releaseのbare演算はwrap経路を使える | bare演算は検査コストを払い、必要なhot pathだけ明示的wrapへ逃がす |
| 追加設計 | profile、portable wrap、検証行列 | 明示的wrapの表面構文と契約 |

## 確認できた事実

- 現CLIにprofile選択経路はなく、checked整数演算はdebug相当のtrapとして動く。
- 現在の言語表面には`wrapping_*`または`saturating_*`操作がない。名前を予約する方針はあるが、APIの形は未決定である。
- C11 N1570と公開draft N3220の6.3.1.3 paragraph 3は同じ文言で、符号なし値を対応する符号付き型へ変換して表現不能な場合、結果は処理系定義または処理系定義のsignalである。単純なcastだけではportableなwrapにならない。C23 issue 1063も同じ規定を問題として扱っている。
- portableなwrapを選ぶ場合は条件付き写像などを設計できるが、Aのrelease loweringに追加コードと検証が要る。

一次資料: [C11 draft N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)、[draft N3220](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3220.pdf)、[C23 issue 1063](https://www.open-std.org/jtc1/sc22/wg14/issues/c23/issue1063.html)

## 未確認・別判断

- 外部レビューは、現行helperのaddをgcc 18命令・clang 25命令、mulをgcc 37命令・clang 41命令、builtin版をadd/mulともgcc 6命令・clang 8命令、gccのwrapを2命令と報告した。再現コマンドと生成物が未添付なので、これらの数値は未再現であり、推奨の根拠には使わない。
- compiler builtinによるhelper短縮は意味論の選択とは独立であり、Bの承認条件にしない。
- `wrapping_*`という名前、関数・演算子・組み込みのどれにするか、符号・幅ごとの型規則は後続requirementsで決める。

## A/Bと独立した欠陥

`tech.md`は`wrapping_*` / `checked_*` / `saturating_*`を予約名と定めるが、`src/creserved.rs`のmanifestは3接頭辞を持たない。現在はユーザーが`fn wrapping_add(...)`を宣言できる。これは`SG-OVERFLOW`を待たずに直せる既存規則の実装漏れとして、`roadmap.md`のDirect Implementation Candidatesへ記録した。

## 選択ゲート

- `SG-OVERFLOW`: **承認済み**。Bへ変更する。
- `SG-WRAPPING-SURFACE`: **未承認**。明示的wrap操作の構文、型規則、定数評価、runtime評価をrequirementsで承認する。
- `SG-PERF`: **未実施**。`SG-OVERFLOW`の前提にはしない。helper実装や性能目標を決めるときに、同一環境でchecked経路と明示的wrap経路を再計測する。

## 承認の反映範囲

今回の承認処理では、`tech.md`と`roadmap.md`の正本、およびSuperseded Ownershipを更新した。明示的wrap操作の新spec、requirements、コードは作成していない。
