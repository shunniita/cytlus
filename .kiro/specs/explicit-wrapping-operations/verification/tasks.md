# タスクごとの検証記録

## 6.2 標準検証全件（2026-10-12）

- 対象: `7921cf119bc24c110fc97c3b92a73e7a1e43c8c0`。標準検証14段すべて終了コード0、失敗・skip・ignored 0。基準からの件数減少なし。
- `cargo fmt --check` と `cargo clippy --all-targets -- -D warnings` も終了コード0。コマンド、14段の件数、環境、完全28ログの場所は [final-suite-2026-10-12.md](final-suite-2026-10-12.md) に記録。
- 独立レビュー: `review_44`、VERDICT: APPROVED。完全ログの各summaryを独立照合し、静的差分も確認。必須修正なし。RED: N/A（最終検証）。
- 5.2の現行複雑度ログを補完: `target/task52-complexity-current.log` と `.json`。cccc 1.8.0、4ファイル42関数、parse error 0、終了コード0、87のmain認知34／循環35。旧 `task52-complexity.log` は87修正前の参考値であり現行の証拠として使わない。
- 完了確認: STATUS: VERIFIED、CLAIM_TYPE: TASK、CLAIM: 6.2。全実行単位と集約見出しを完了に揃えた。feature最終GOは別判定。

## 6.1 利用者向け文書とsteering（2026-10-12）

- 基準: `e40efc2`。言語仕様、tech、roadmap、arith README、tasks、spec.jsonを同期。コードとfixtureの変更なし。
- 検証: `git diff --check`、spec.json解析、相対リンク23件の存在確認が成功。`cargo test --locked` は742+201=943件、終了コード0（`target/task61-rust.log`）。E2E/snapshot95件、arith136 helper／2391行は5.2・5.3の実測を再利用。
- 独立レビュー: `review_44`、VERDICT: APPROVED。必須修正なし。更新日時のFYIを反映した。RED: N/A（文書）。cccc: N/A（文書）。Geminiの追加レビューは自動承認審査で拒否され未実行。
- 完了確認: STATUS: VERIFIED、CLAIM_TYPE: TASK、CLAIM: 6.1。task6.2とFEATURE_GOは未判定。仮承認は工程進行の委任であり、人間レビュー・公開・release承認とは区別する。

## 5.3 16構成の検証（2026-10-12）

- 対象: `fcb76a3` のコードとfixture。記録編集は対象コードを変えていない。
- `*_wrapping_*` のE2EはC99/C11/C17/C23×gcc/clang×O0/O2全16構成で各4/4、終了コード0。
- arith harnessは同16構成で136 helper・2391行、38256/38256成功、FAIL/SKIP 0、終了コード0。行ごとのstdout/stderrは各38256件、行とコンパイルのstderrは全件空。
- コマンド、構成ごとの件数、環境、完全ログの所在は [matrix-2026-10-12.md](matrix-2026-10-12.md) に記録。
- 独立レビュー: `review_44`、VERDICT: APPROVED。RED: N/A（構成別検証）。完了確認: STATUS: VERIFIED、CLAIM_TYPE: TASK、CLAIM: 5.3（記録を本タスクのコミットに含める）。

## 5.2 E2Eとsnapshot（2026-10-12）

- 基準: `6c2de01`。Cyan87〜90と対応期待Cの8ファイルを追加。既存91期待Cの差分なし。
- RED: N/A。既存実装のfixture追加。
- GREEN: C11のgcc/clang×O0/O2全4構成で95/95、各終了コード0（`target/task52-{gcc,clang}-{O0,O2}.log`）。snapshot95/95、終了コード0（`target/task52-snapshot.log`）。
- 独立レビュー: 要件2.4のi32 MAX加算例の不足を修正した。変更87のみ同4構成で各1/1、終了コード0（`target/task52-fixed87-{gcc,clang}-{O0,O2}.log`）、snapshotも再実行。未変更の残り94件は上の証拠を再利用。再レビュー `review_44` は VERDICT: APPROVED。
- cccc 1.8.0: 期待C4件42関数、parse error 0、終了コード0。87のmain認知34／循環35。Cyanは対応言語でないため未計測。
- 完了確認: STATUS: VERIFIED、CLAIM_TYPE: TASK、CLAIM: 5.2。6演算、signed4幅のMIN処理、丸め、returnの保留確定、実行時ゼロ除数、入れ子の左停止先行を確認。

## 5.1 compile APIの統合テスト（2026-10-12）

- 基準: `96c2180`。追加: `tests/wrapping_checks.rs` の5テスト。既存の統合テストは変更していない。
- RED: N/A。既存実装の統合契約を固定する検証追加。
- GREEN: `cargo test --locked --test wrapping_checks`、5/5、終了コード0（`target/task51-tests.log`）。fmt、Clippy `--all-targets -- -D warnings` も終了コード0（`target/task51-clippy.log`）。
- 独立レビュー: 初回に4定数式のassertがhelper定義だけで通る不足を指摘された。関数本文の呼び出しを確認するよう修正し、名前衝突後のcallee使用も固定した。再レビュー `review_44` は VERDICT: APPROVED、未解決の必須修正なし。
- cccc 1.8.0: 1ファイル8関数、parse error 0、最大認知11／循環6、終了コード0（`target/task51-complexity.log`）。
- 完了確認: STATUS: VERIFIED、CLAIM_TYPE: TASK、CLAIM: 5.1。44組のhelper、診断文面・位置・Err、停止入口、衝突、定数式境界、入れ子commaの生成形を確認。

## 4.4 再開時の完了確認（2026-10-12）

- 対象: `c11815e..6d0ecc5`、`src/semantic/typing.rs`。
- RED: 今回、`git archive c11815e` の本体に現行のtestsモジュールだけを移植して再構成した。`cargo test --locked --lib semantic::typing::tests::wrapping_neg` は終了コード101、7件すべて失敗（未定義の関数）。`target/reproduce_task44_red.py`、`target/task44-red.log`。実装当時のRED実行記録ではない。
- GREEN: `cargo test --locked --lib semantic::typing` は161件、`cargo test --locked` は938件（lib742、統合196）成功、終了コード0。ログは `target/task44-typing.log` と `target/task44-full.log`。fmtとClippy（`--all-targets -- -D warnings`）も終了コード0。
- 独立レビュー: `review_44`、VERDICT: APPROVED。即時・比較・加算の3経路で設計の5診断例、符号付き4型、入れ子、計画・候補の件数、Poisonedとarityを確認。必須修正なし。
- 複雑度: cccc 1.8.0、1ファイル366関数、parse error 0、終了コード0。`finalize` 認知60／循環32、`type_wrapping_call` 17／17、`type_wrapping_neg` 4／5。
- 完了確認: STATUS: VERIFIED、CLAIM_TYPE: TASK、CLAIM: 4.4。feature全体の検証は後続タスクで行う。

各タスクは、kiro-implementer（実装）→ kiro-reviewer（独立レビュー）→ 制御側の完了確認（kiro-verify-completion）の順に進めた。実行環境は [baseline.md](baseline.md) と同じ。

## 2.1 計画型と44 helperの生成を追加し、本文を固定する

- 基準: `60c1a13`。変更: `src/types.rs`、`src/cnames.rs`、`src/codegen.rs`、`src/codegen/wrapping.rs`（新規）、`src/codegen/tests.rs`。
- RED: テストだけを置いた状態で `cargo test --locked --lib wrapping` が E0432（`WrappingHelperNames`、`WrappingOp`、`WrappingPlan`）と E0433（`wrapping`）でコンパイルに失敗し、終了コード101。レビュアーも基準の本体と新しいテストの組で再現した。
- GREEN: `cargo test --locked` は終了コード0（lib 693、統合テスト196、計889。基準の882に新しい7件が加わった）。`cargo fmt --check` は終了コード0。`pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1` は91／91。`cargo clippy --all-targets` は終了コード0で、警告は未使用の `WrappingHelperNames` と `wrapping_helper` の2件だけ（4.4までに解消する予定の既知の状態）。
- レビュー: APPROVED。レビュアーは生成した44 helperを、gcc／clang × C99／C11／C17／C23 × O0／O2 の16構成、`-Wall -Wextra -Werror -pedantic-errors` と停止型のUBSanでコンパイルし、`__int128` の参照値と44,298,353件を照合して不一致0件だった。u64を `uint16_t` に置き換えて `int` へ拡張させた類似の構成でも8／16bitの加減乗算と符号反転は正しく、`0u +`／`1u *`／`0u -` を外すと4構成とも符号付きオーバーフローで停止した。
- 完了確認: 制御側で `cargo test --locked`（終了コード0、889件）と `cargo fmt --check`（終了コード0）を再実行した。
- 補足: 符号なしのadd・sub・mulは `bits` を介さずに式を直接返す（設計の固定形どおり）。構造検査の `[signed-cast]` は明示的なcastだけを見るが、暗黙の変換は44本の完全一致テストが検出する。

## 2.2 arith harnessへ44 helperの値と停止の検査を加える

- 基準: `3f34e2c`。変更: `src/codegen/tests.rs`、`tests/arith/run_arith.ps1`（件数のコメント）、`.kiro/steering/tech.md`（arith harnessの節だけ）。
- 実装の途中でAPIのレート制限（HTTP 429）により実装担当が止まり、同じ担当に作業ツリーをそのまま引き継いで再開させた。
- RED: 件数のassertを136へ改めた時点で `cargo test --locked --lib codegen::tests::emit_arith_harness -- --exact` が `left: 92, right: 136` で失敗（終了コード101）。レビュアーは実際の失敗出力を見ておらず、旧harnessが92 helperしか持たないことから成り立つと判断した。
- GREEN: `cargo test --locked` は893件成功（終了コード0）。`pwsh -NoProfile -File tests/arith/run_arith.ps1` は2391行×4構成＝9564件成功、警告0件（終了コード0）。harnessは136 helper、2391行（既存854行は変更なし、wrappingの直接行1526、集約行11）。
- レビュー: APPROVED。期待値はRustの各幅の `wrapping_*` から作られ、C本文の式を複製していない。全16のdiv・remにゼロ除数の停止行があり、符号付きの各幅に `(MIN, -1)` の行がある。集約行は反復回数も確かめるため、何も比較せずに成功することはない。行数は、tasksの「境界値とその組合せを直接行として置く」とbitwiseの前例どおりで、過剰ではないと判断された。arith runnerの所要時間は約1分から約3分に延び、CIの8構成も同じ割合で延びる。短くするには仕様の変更が要る。
- 完了確認: 制御側で `cargo test --locked`（893件、終了コード0）を再実行し、生成された `target/arith_harness.c` の `static inline` が136、wrappingの集約関数が11種類であることを確かめた。

## 3.1 計画列の保持・公開と名前の割り当てを接続する

- 基準: `64e8d81`。変更: `src/semantic/typing.rs`（`ArithmeticTable` だけ）、`src/semantic.rs`、`src/validated.rs`、`src/cnames.rs`。
- RED: テストを先に置いた状態で `cargo test --locked --lib wrapping` が、未定義のメソッド・import・フィールドによる20件のコンパイルエラーで失敗。
- GREEN: `cargo test --locked` は全件成功（lib 708）。`cargo fmt --check` 成功。snapshotは91／91。clippyの警告は、まだproductionから使われない項目のdead codeだけ。
- レビュー: APPROVED。名前の割り当ては既存の最後の割り当て（評価順序の一時変数）の後にあり、計画が空ならレジストリを呼ばない。並び順は演算、符号付き→符号なし、幅8→64。site用の一時変数は作らない。整合性検査は既存のbitwiseの `debug_assert` の直後で呼ばれる。レビューの判定欄は `- VERDICT:` ではなく `VERDICT: APPROVED` と書かれていたが、`## Review Verdict` の下で一意に読めるため、そのまま採った。
- 完了確認: 制御側で `cargo test --locked`（904件、終了コード0）と `cargo fmt --check`（終了コード0）を再実行した。

## 3.2 呼び出しのC表現、helperの出力、停止入口の条件を接続する

- 基準: `656c349`。変更: `src/codegen.rs` だけ。
- RED: 対象外。計画の書き手（4.2）がまだ無く、新しい分岐はどの入力でも動かない。tasksは4.2と5.1を受け入れの証拠と定めている。
- GREEN: `cargo test --locked` 全件成功、`cargo fmt --check` 成功、snapshot 91／91。clippyの警告は `record_wrapping` の未使用1件だけ（4.2で解消）。
- レビュー: APPROVED。呼び出しの分岐は名前だけを差し替え、実引数・置換・評価順序計画の消費位置は変わらない。計画のある呼び出しに名前が無ければpanicし、未宣言のC関数へ落ちない。停止入口はdiv・remの計画があるときだけ出る。レビュアーが `tests/e2e/run_e2e.ps1 -Compiler gcc` を実行し91／91。
- 完了確認: 制御側で `cargo test --locked` と `cargo fmt --check` を再実行し、いずれも終了コード0。

## 4.1 呼び出し先の解決結果と期待型の受け渡しを、振る舞いを変えずに整える

- 基準: `63585dd`。変更: `src/semantic/typing.rs` だけ。
- RED: 対象外（振る舞いを変えない構造変更）。保存は既存テストの不変で示す。
- GREEN: `cargo test --locked` 全件成功（lib 708、`tests/reserved_overflow_names.rs` を含む）、`cargo fmt --check` 成功、snapshot 91／91。`wrapping_add(1, 2)` は今までどおり ``undefined function `wrapping_add` ``。clippyの警告は未構築の `Callee::Wrapping` と未使用の `record_wrapping` のdead codeだけ（4.2で解消）。
- レビュー: APPROVED。`resolve_callee` の早期returnは全て一対一に置き換わり、診断の文面・位置・件数は変わらない。`type_call` は組み込み演算と未解決を既存の未解決経路へまとめ、実引数の型付けは以前と同じ。
- 完了確認: 制御側で `cargo test --locked` と `cargo fmt --check` を再実行し、いずれも終了コード0。

## 4.2 二項5演算を認識し、即時の経路で型付けする

- 基準: `50d97de`。変更: `src/semantic/typing.rs`、`src/semantic/evaluation.rs`。
- RED: 実装前に `cargo test --locked --lib wrapping` で7件が失敗（``undefined function `wrapping_add` `` など）。
- GREEN: `cargo test --locked` 全件成功（lib 726）、`tests/reserved_overflow_names.rs` は変更なしで成功、`cargo fmt --check` 成功、`cargo clippy --all-targets` 警告0件、snapshot 91／91、`tests/e2e/run_e2e.ps1 -Compiler gcc` 91／91。gccでの確認（E2Eと同じ `-Werror` フラグ）: add・sub・mulだけのプログラムは生成Cに `cyan_trap` が無く期待どおりの値で終了し、実行時の除数0では終了コード127で停止した。
- レビュー: APPROVED。解決順は局所束縛→拒否済み宣言→組み込み演算→未定義→利用者関数で、登録は5名の完全一致。診断の文面と位置はdesignのError Handlingの表どおりで、ゼロ除数は型の不一致より先に1件だけ出る。成功した呼び出しごとに計画と候補がちょうど1件で、入れ子は内側から記録され、`Poisoned` の経路では何も記録しない。レビュアーもgccで確認した（`wrapping_div(MIN, -1)` はMIN、`wrapping_rem(7, zero())` は終了コード127で停止）。
- 任意の提案2件: ゼロ除数の文面の選び方を既存の `report_zero_divisor` と共有すること（4.3で扱う）、定数式の境界のテストで既存の検査計画が残ることもassertすること（5.1のcompile APIテストで確かめる）。
- 完了確認: 制御側で `cargo test --locked` と `cargo fmt --check` を再実行し、いずれも終了コード0。作業中にリポジトリ直下へできた0バイトの `None`、`bool`、`i32` は削除した。

## 4.3 期待型の無い保留どうしの二項演算を持ち上げる

- 基準: `d5bf1cd`。変更: `src/semantic/typing.rs` だけ。
- 当時の負の対照: 持ち上げの条件を一時的に無効にして `cargo test --locked --lib semantic::typing` を実行し、新しいテスト5件が失敗した（例: 文脈の無い `wrapping_div(1, 0)` の診断が出ず、型が `Some(i32)` になった）。条件を戻して以降の検証を行った。これは実装前の本体でのRED証拠とは区別する。
- RED（2026-10-12再構成）: `git archive d5bf1cd` の本体へ `c11815e` のtestsモジュールだけを移植し、`cargo test --locked --lib semantic::typing` を実行。終了コード101、150件成功・4件失敗。型持ち上げに依存する外側の型、比較、入れ子、失敗確定のテストが失敗した。`target/reproduce_task43_red.py` と `target/task43-red.log`。実装当時のRED記録ではない。
- GREEN: `cargo test --locked` 全件成功（lib 735）、`cargo fmt --check` 成功、`cargo clippy --all-targets -- -D warnings` 成功、snapshot 91／91、`tests/e2e/run_e2e.ps1 -Compiler gcc` 91／91。gccでの確認: `wrapping_mul(200, 2) == x_u8` と `wrapping_add(18446744073709551615, 2) == 1u64` がともに成り立ち、終了コード42。
- ゼロ除数の文面は `report_constant_zero_divisor` の1か所に共有した。bareな `/`・`%` の診断は文面・位置・件数とも変わらない。
- レビュー: APPROVED。持ち上げはdesignの手順3どおりで、ゼロ除数の検査が合流より先にあり、持ち上げる経路は計画を記録しない。`return` の位置（`fn f() -> u8 { return wrapping_add(200, 100); }` は実行して44）、式文、条件、添字、単項 `-`・`~`、shiftの両辺、代入、利用者関数の実引数、配列要素でもCLIで確認し、panicは無かった。`let b: bool = wrapping_add(1, 2);` はbareな `1 + 2` と同じ1件の診断になる。
- 軽微な指摘: `return` を文として通す単体テストは無く、CLIでの確認で補った（5.2のE2Eに含める）。`type_wrapping_call` のdocコメントが持ち上げの経路に触れていない（4.4で直す）。
- 完了確認: 制御側で `cargo test --locked` と `cargo fmt --check` を再実行し、いずれも終了コード0。
