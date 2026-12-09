# 位置情報の既存経路に合わせた限定修正

Task 2.1の着手前に、設計と既存コードの食い違いを修正した。要件・意味・作業範囲は変更しない。

- 発見: `src/modules.rs:285-288`は`SourceMap::push`のbaseを`Lexer::with_base`へ渡す。`src/lexer.rs:46-52`も直接確認し、tokenは解析時点から絶対Spanを持つ。AST結合後の再帰Span移動は存在しない。
- 修正: designのFile Structure PlanとGenericTypeSyntax節、Task 2.1の位置情報の説明を、既存のsource base保持と分割tokenの絶対Span維持へ合わせた。追加の位置移動処理を要求しない。
- 審査: `/root/generic_design_integration`による保持contextの読み取り専用限定確認でGO、必須修正なし。対象ソース・差分・hash・`git diff --check`を確認しexit 0。正式human承認とはしない。
- designの旧hash: `c0b7285715452800836e828f493cc3ef14b1880c1e441cb1633cc02762e7da67`。現hash: `7292165bb4ee392559dc58f269f4185cc60e1784bca929eacfe6019355b157e8`。
- tasksは位置説明修正時のcheckbox正規化hash`96830d0dab0a2e92342b035e4d77eda800c19d50f5a6fde8dbe15e399262665c`を別担当が照合した。その後、冒頭の設計hash参照だけを現行へ更新した最終hashは`8c7ddd8b7788d68ff8aa94153b1e97a491c95926e0ce80fb32e532f146193f18`。参照更新後の差分とhashをhostが機械確認した。

全体審査は[設計](design.md)と[task計画](tasks.md)の初回記録に、今回の機構説明の修正確認を重ねる。旧版への承認を新しい要件へ流用していない。Task 1の開始版・実行証拠は製品ソース不変のため有効。
