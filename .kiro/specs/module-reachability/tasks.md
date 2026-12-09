# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。gccを使う検証はBashツールから`pwsh`で起動する。

- [x] 1. 記録と保持の集合
- [x] 1.1 関数ごとの使用型を記録する
  - designのUsedTypesのとおり、`analyze_bodies`が関数ごとの集合を持ち、`BodyOutputs`と各`TypingContext`へ可変参照を渡す。`type_expression`の`Known(ty)`、仮引数・戻り値・`let`の確定型を加え、関数の終わりに名前のspanをkeyに保存する。`ValidatedProgram::used_types_of`を加える。
  - structリテラル・配列リテラル・文字列リテラル・型注釈のない束縛・関数の戻り値だけに現れるstructが記録されること、関数をまたいで混ざらないことをunit testで確かめる（REDを保存）。
  - 既存の全test・snapshotが変わらない。
  - _Boundary: UsedTypes_
  - _Requirements: 2.2, 3.6, 3.8_

- [x] 1.2 保持の集合を計算する
  - 新規`src/reachability.rs`に`KeepSet`（`All`・`Selected`）を置く。起点（rootの関数定義・全moduleの`#[export]`）、本体の全式の走査による呼び出しの辺（`wrapping_plan_at`がSomeのcallは除外、ほかは解決IDを必須）、externの`canonical_function`、rootの全extern、使用型の閉包（配列の要素とstructのfield）、`uses_str`、保持する関数の範囲を求める。`import`がなければ`All`。
  - in-memoryの`ModuleSource`で、到達できない自己・相互再帰、呼ばれない非rootの`#[export]`、`if`の実行されない枝・短絡の右辺・loop本体の中の呼び出し、後の宣言だけが呼ばれる統合extern、rootのexternのsignatureだけが使うstruct、入れ子の配列・`str`のfield・型注釈のない束縛、宣言のないmoduleのimportを確かめる（REDを保存）。
  - _Boundary: Reachability_
  - _Depends: 1.1_
  - _Requirements: 1.1–1.6, 2.1–2.3, 3.6–3.9_

- [x] 2. 比較基準と出力の選択
- [x] 2.1 比較基準の記録を作る
  - `9077957`の`cytlusc`（worktreeでbuild）で、既存の全module case（`tests/modules/cases/*/main.cyt`）とtestの入力のCをhostedとfreestandingで生成し、入力・profile・基準revisionと組にして`tests/reachability/baseline/`へ置く。既存の受理・拒否の入力を列挙したmanifestと、基準の受理結果・診断の列を記録する。作成手順をscriptにし、本機能の`KeepSet`を使わない。
  - 記録が基準のbinaryの出力とbyte単位で一致し、scriptを再実行しても変わらないことを確かめる。
  - _Boundary: BaselineFixtures_
  - _Requirements: 4.1–4.7, 7.2–7.6_

- [x] 2.2 宣言・型定義・節の見出しを選んで出力する
  - designのSelectiveCodegenのうち、関数のprototypeと本体、externのprototype、struct・配列wrapper（`type_definitions()`のfilter）、struct節とprototype節の見出し、evaluation planの描画済み検査の限定を、`CodeGenerator`が受け取る`KeepSet`に従う形で実装する。`compile_program`は2.3まで`KeepSet::All`を渡す（helperを選ぶ前に本体だけを除くと、文字列helperなど非inlineの`static`関数が`-Werror=unused-function`に触れるため）。
  - testでは`KeepSet::compute`の結果を直接渡し、2.1の基準で残る単位のbyte一致と相対順序、除いた関数・struct・extern・wrapperが生成Cにないこと、除いた関数の未描画のplanを許し保持する関数の未描画・二重描画は検出することを確かめる。`import`なしのsnapshot 120件の不変も確かめる（REDを保存）。
  - _Boundary: SelectiveCodegen, ContractTests_
  - _Depends: 1.2, 2.1_
  - _Requirements: 1.1–1.6, 2.1–2.3, 3.6, 3.7, 3.10, 4.4–4.8_

- [x] 2.3 helper・停止の入口・`str`の型定義を選んで出力する
  - 「planの選択 → 停止の要否 → 選択したhelperの描画」の順で、checked・cast・float・bitwise・wrapping・文字列のhelper、停止の入口（freestandingのhandler宣言を含む）、`str`の型定義を選ぶ。`compile_program`が`import`のある入力に`KeepSet::compute`を渡すよう切り替え、出力の除外をここで有効にする。
  - 到達できない関数にだけある各helper（文字列の比較・添字を含む）と停止が生成Cにないこと、生成Cが`-Werror=unused-function`でcompileできること、保持する関数の分は残ること、基準との単位の一致、hostedとfreestandingで同じ選択になることを確かめる（REDを保存）。
  - _Boundary: SelectiveCodegen, ContractTests_
  - _Depends: 2.2_
  - _Requirements: 3.1–3.5, 3.8–3.10, 4.4–4.9_

- [x] 3. 検証・文書
- [x] 3.1 受理・診断・出力の不変を検証する
  - 新規`tests/reachability.rs`で、2.1のmanifestの全入力について受理・診断の列・拒否時のC不出力を基準と照合し、保持しない宣言の型の誤り・使わないmoduleの読み込みの誤り・保持しない宣言どうしの固定名の衝突を加える。全module caseの生成Cを基準と単位で比べる。
  - _Boundary: ContractTests_
  - _Depends: 2.3_
  - _Requirements: 4.1–4.7, 7.1–7.6_

- [x] 3.2 実行とlinkの検証を追加する
  - module matrixへ、使わない関数・struct・未実装のextern・helperを持つcaseと、moduleの`#[export]`を別TUのCから呼ぶcaseを加え、16構成で`-Werror`を付けてbuild・実行しflat版と比べる。基準の生成Cと本機能の生成Cを同じ構成・外部実装で実行して比べるlaneを加える。freestandingで、到達できない関数にだけ検査があるcaseがhandlerなしでlinkでき、保持する関数の検査が失敗するcaseがhandlerを呼ぶことを確かめる。記録は`target/test-logs/<runner>/<run-id>/`に残す。
  - _Boundary: ReachMatrix_
  - _Depends: 2.3_
  - _Requirements: 5.1–5.6, 7.7–7.11_

- [x] 3.3 利用手順を文書化する
  - `docs/LANGUAGE_SPEC.md`のmoduleの節へ出力の規則（6.1–6.8）と対象外（6.9）を加え、「未使用でも含まれる」とした旧記述を置き換える。例を実際に実行する。README 2本とsteeringを同期する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 2.3_
  - _Requirements: 6.1–6.9_

- [x] 3.4 全体回帰と統合検証を完了する（統合task）
  - 標準検証の14段、module・freestanding・repr(C)のmatrix、3.2の新しいlane、fmt・clippy・変更Rustファイルのccccを1担当が直列実行し、全ACの対応付けと統合レビューを行い、`implementation-validation.md`を作る。
  - _Boundary: Reachability, UsedTypes, SelectiveCodegen, BaselineFixtures, ContractTests, ReachMatrix, UsageAndEvidence_
  - _Depends: 1.1, 1.2, 2.1, 2.2, 2.3, 3.1, 3.2, 3.3_
  - _Requirements: 7.12–7.14_

## Implementation Notes

- 2.1は2.2より前に置き、比較基準を本機能のcodegenの変更前に固定する。
- 2.2の時点では`compile_program`は`KeepSet::All`のままで、出力は変わらない。除外は2.3でhelperの選択と同時に有効にする。
- 3.2は通常のmatrix・基準との比較・freestandingの3系統を含む。担当は1つでよいが、系統ごとに完了を確かめる。
