# 外部C関数呼び出しの実装・検証記録

2026-11-01 JST。全4タスクの実装・実測・独立統合レビューと、controllerによるfeature検証を完了した。公開HEADのGitHub CIも成功した。正式承認・merge・releaseは別工程。

## Validation Report
- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段はexit 0。外部Cは全16構成・112実行、既存評価順序は全16構成・2,208観測に成功した。
  - TBD/TODO grep: CLEAN（追加したcompiler/testと文書の実装範囲）。
  - Secrets grep: CLEAN（実際のcredentialを検出していない）。
  - Smoke boot: PASS。CLIが生成したままのCを別C実装とlinkし、実行した。C原本7件、実行binary112件と完全ログを保存した。
- INTEGRATION:
  - Cross-task contracts: PASS。bodyなし外部宣言→共通signature/型検査/名前解決→固定名prototype→別TUのC定義→実行結果を照合した。
  - Shared state consistency: PASS。通常関数のbody走査と既存call plannerを保持し、独立した外部用plannerやdummy bodyを追加していない。
  - Boundary audit: PASS。export、repr/layout、pointer/参照、float ABI、variadic、module、linker CLIへの拡張はない。
- COVERAGE:
  - Requirements mapped: 26/26 acceptance criteria。
  - Coverage gaps: なし。全26基準の動作・診断・利用手順と独立統合レビューを確認した。
- DESIGN:
  - Architecture drift: なし。既存extern tokenの再利用と、Program構築箇所がparserだけだった実態をdesign/researchへ同期した。
  - Dependency direction: 追加の逆依存なし。意味解析・C名割当て・生成器の既存境界を使う。
  - File Structure Plan vs actual: 一致。候補だったtoken/typingの編集と既存AST test移行は不要だった。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。全4タスクがVERIFIEDで、tasks.mdの項目はすべて完了した。
- REMEDIATION: 必須なし。hostの実行上限は独立Codex CLIプロセスで解消し、APPROVEDを確認した。非阻害の参照件数表記も同期した。

## 対象版と実行結果

compiler実装は`1586274a4f55504aa66b04d3454c16c26229d860`、別TUテストは`b34c00f4dab9ba97c8251ac34b751377ce071277`、利用文書は`93875c69d2d939b95e7fde07cdeb5b111e0b2573`。標準14段はTask 1.2の未commit差分で実行し、後のcommitとコード・test・設定・実行環境が一致している。後続差分は文書、checkbox、検証記録だけ。

- 標準: `pwsh -NoProfile -File tests/run_compact.ps1`、exit 0。Rust984、snapshot112、算術9,564、C11のgcc/clang×O0/O2全E2E各112、C23予約名probe、出力契約、評価順序契約/C11 matrix、float18、Release境界43が成功。失敗・skipなし。
- 外部C: gcc/clang×C99/C11/C17/C23×O0/O2の16構成。7fixtureをそれぞれ別TUでbuild/link/runし、112実行すべて成功。外部`exit(7)`は期待値7、先行checked trapは異常終了として区別した。234コマンドの起動・timeout・stdout/stderr・終了値を保存した。
- 非終了の追加検査: 要件3.4について、先行引数が`while true {}`で戻らない例と、C呼び出しを先にした対照例を全16構成で実行した。原例は実際に起動して1,500msでtimeoutし、後続Cの出力は空だった。対照例は`LATE`を出力してexit 0。生成Cの原本も読み、定数trueのloopと、先行引数の完了後に後続へ進むcomma式を確認した。16原例＋16対照、68コマンド・136streamと32binaryのhashを保存した。
- 評価順序: 標準14段内のC11の4構成を再利用し、`pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c17,c23 -RecordDirectory target/extern-c-task22/evaluation-order-rest`で残り12構成を追加した。全16構成・2,208観測が成功。
- 静的検査: `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`git diff --check`はexit 0。cccc 1.8.0の`--no-cache --table`とJSONは20ファイル・843関数・解析エラー0。PowerShell/Cyanは未対応で未計測。
- 複雑度: 同一7sourceの既存比較は772→782関数、解析エラー0。新Rust testは22関数。変更関数の認知/循環はparse_extern_function 7/6、validate_external_name 3/6、collect_globals 22/15、CNames::build 33/20。数値だけを理由とした分割は加えていない。
- 実行環境: Windows x64、Rust/cargo 1.98.1、gcc 16.2.0、clang 23.1.3、PowerShell 7。`C:/msys64/ucrt64/bin`を当該プロセスのPATH先頭へ設定した。
- cyanc SHA256: `2a667cccfc20fe290eab255e329fd19d139c23a3b198ea3bc0ac5b0c66af1a55`。標準run・外部matrix・評価順序runで同じcompilerと入力を照合した。

完全ログ・生成C・binaryはgit管理外のローカル成果物である。主要な入口は次のとおり。

| 証拠 | ローカルpath |
|---|---|
| 標準14段のcommand、exit、330入力hash、28 stream hash | `target/extern-c-task12/evidence.json` |
| 標準14段の完全stdout/stderr | `target/test-logs/20261031T183443506Z-312d2cb8de1c4b959c21d33fa5d559d1/` |
| 外部16構成の全command/resultとC/binary hash | `target/extern-c-task22/extern-matrix/matrix.json` |
| 非終了の原例・対照の全16構成と完全stream/source/binary hash | `target/extern-c-task22/nonreturn-probe/record.json` |
| C11の評価順序4構成 | `target/test-logs/evaluation-order/matrix-20261031T183937132Z-47400/matrix.json` |
| 残り12構成のcommand、source hash、完全log | `target/extern-c-task22/eo-rest.json`、`evaluation-order-rest/matrix.json` |
| 集約監査・静的検査 | `target/extern-c-task22/evidence.json`、`final-checks.py` |
| 利用文書の実行例、67参照先、lint/22段落確認 | `target/extern-c-task21/evidence.json` |
| 全26基準と実際に成功した15 Rust test・各runtime結果の対応、現在のローカル参照先 | `target/extern-c-task22/coverage-bindings.json` |
| 独立ネイティブ統合レビューの実行引数・終了値・完全出力hash | `target/extern-c-feature-review/cli-run.json` |

`final-checks.py`はexit 0。16laneの重複・欠落、112caseの組、234commandの起動/timeout、生成Cとbinaryの224回のhash照合、468 stream、評価順序の2,208caseを確認した。標準run後の330入力に対する差分はspec.jsonとtasks.mdの完了記録だけだった。snapshotは従来の末尾空白正規化で比較し、実行したC原本はcompiler stdoutから変更していない。

## 全26基準の対応

Rust testは`tests/extern_c_functions.rs`、実行fixtureは`tests/e2e/cases/extern_*.cyan`と同名のCである。

| 基準 | 実装・検査 |
|---|---|
| 1.1 | parserのbodyなし宣言、external_call_uses_the_declared_symbol_and_typed_prototype、全外部fixture |
| 1.2 | boolean_unit_omitted_return_and_zero_parameters_emit_only_prototypes、extern_scalars |
| 1.3 | invalid_syntax_is_positioned_and_recovers_to_independent_declarations |
| 1.4 | extern_is_reserved_at_declaration_positions |
| 1.5 | invalid_syntax_is_positioned_and_recovers_to_independent_declarations、unterminated_normal_body_recovers_at_an_external_declaration |
| 2.1 | all_integer_boundaries_use_the_external_parameters_expected_type、boolean_unit_omitted_return_and_zero_parameters_emit_only_prototypes、extern_scalarsの全16構成 |
| 2.2 | external_signature_rejects_non_abi_types_at_the_annotation、mutable_variadic_and_duplicate_parameters_are_rejected |
| 2.3 | external_and_normal_functions_share_the_declaration_namespace |
| 2.4 | external_call_uses_the_declared_symbol_and_typed_prototype、extern_namesの実link |
| 2.5 | external_names_are_validated_instead_of_renamed |
| 2.6 | significant_external_name_collisions_are_reported_at_the_external_declaration |
| 2.7 | generated_and_remapped_names_avoid_fixed_external_symbols、external_programs_bound_new_names_and_reserve_long_source_prefixes、extern_namesの全16構成 |
| 3.1 | external_calls_keep_normal_arity_type_literal_and_unit_rules、前方宣言を含むextern_scalars |
| 3.2 | locals_and_parameters_shadow_external_function_names |
| 3.3 | extern_orderのC counterと通常call/外部call混在、全16構成 |
| 3.4 | extern_trap_argumentのchecked trap→後続exit(0)抑止、非終了の先行引数→後続C抑止と順序変更対照、各全16構成 |
| 3.5 | extern_controlの短絡/分岐/while/for条件・本体回数、全16構成 |
| 3.6 | extern_exitのexact exit 7と後続exit(0)抑止、全16構成 |
| 4.1 | prototypeのみ・ゼロ引数voidのRust test、全16構成のC compile |
| 4.2 | C実装なしでもCLIのC生成成功、C定義を欠く実linkはundefined referenceで失敗 |
| 4.3 | extern_unusedがC sidecarなしで全16構成のlink/run成功 |
| 4.4 | LANGUAGE_SPECの宣言/型対応/PowerShell7の実コマンド/FP信頼境界/未使用通常関数のlink依存、README英日とsteering同期 |
| 4.5 | 従来105 snapshot無変更、標準14段の既存全E2E成功 |
| 5.1 | 外部16lane・112実行、型端値/停止/固定名/helper衝突を実生成物で確認、通常名衝突はRustで拒否を確認 |
| 5.2 | 標準14段成功、15新Rust testの構文/型/ABI/名前/重複/呼び出し反例 |
| 5.3 | revision、入力/C/binary hash、compiler version、234commandの完全stream/終了値と16構成を保存 |

## レビューと完了判定

要件・設計・task計画とTask 1.1は独立native reviewerが審査した。Task 1.2/2.1の初回はhost上限による主担当inline/manual fallbackだった。その後、実装担当の会話を引き継がない新規Codex CLIプロセスで、HEAD `93fb6d0de6fe8bcfb367284eab7a9b9ff93dcaca`の[独立ネイティブ統合レビュー](verification/integration-review.md)を実施した。判定はAPPROVED、必須指摘なし、CLIはexit 0。非阻害の指摘は参照件数の古い表記だけで、完了記録とともに同期した。

起動引数は`gpt-6.1-sol`／`high`、sandboxはread-only、権限昇格は拒否。reviewer自身が正確なruntime model ID／effortを確認したとは扱わない。MCPのindex/coverage確認は環境に拒否されたため、実ソースの直接読込で補った。独立reviewerは標準14段・外部16構成・評価順序16構成・非終了probeの実ログとhashを照合し、ccccも同じ設定で再測定した。

Gemini補助レビューは当初の自動承認審査で拒否された。その後、利用者がTask 1.2の対象21ファイルと関連仕様・検証記録のGoogle/Antigravity送信を明示承認し、[補助レビュー](verification/task-1.2-auxiliary-review.md)はapprove・指摘なしで完了した。OpenAIへの統合対象送信も別途明示承認を受けた。補助レビューと独立統合レビューは区別して保持する。送信の承認を仕様の正式承認・公開・merge・releaseに使っていない。

controllerは`kiro-verify-completion`でTask 2.2の必須証拠と独立判定を確認してからcheckboxを更新し、`kiro-validate-impl`で全タスクの契約・設計境界・26基準・実生成物・標準14段・blocked taskなしを確認した。レビュー後の差分は参照案内・委任と完了記録・metadataだけで、compiler/test/利用契約は不変。全suiteの重複実行は行っていない。

完了時の監査は`target/extern-c-feature-review/completion_audit.py`、結果は同directoryの`completion-audit.json`。330入力の差はspec.json、tasks.md、送信承認を追記したworkflow-delegation.mdの3件で、実行対象は不変だった。全4タスク・26基準・原本C/binary・完全stream・既存18specのapprovals・現在の参照先を照合した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: extern-c-functionsのローカルFEATURE_GO。
- EVIDENCE: 上記の全26基準、標準14段、外部16構成、評価順序16構成、非終了原例・対照、静的検査、実生成物と独立APPROVEDを確認した。`target/extern-c-task22/check-coverage-bindings.py`もexit 0。全4タスクの完了と既存18specのapprovals保持を確認した。
- GAPS: なし。
- NOTES: 利用者のpush依頼に基づき`fa42a8e`を公開し、[同じHEADのCI成功](verification/publication-20261101.md)を確認した。正式承認・PR merge・releaseは未実施。`human_reviewed`はfalseのまま。

## 見つけた文書とコードの食い違い

- Phase 2のStatement一覧からfor文が欠けていたため追記した。
- tech/roadmapの整数castの意味が未定義という旧説明を、現在の診断・実行時検査へ合わせた。
- string-literalsの未push/未公開という旧記録を、着手時に確認したPR #40とexact-head CIへ合わせた。
- 初期designがextern token追加と既存AST test移行を想定していたが、token/keywordは既存でProgram構築はparserだけだった。実装を増やさず文書を同期した。
- parserの構文回復コメントにexternが欠けていたため、実装どおり追記した。
- Phase/機能表の「C相互運用は未実装」と、日付付き旧検証件数を今回のscalar実装・実測へ同期した。export/layout等は後続のまま。
- `TokenType::Char`は既存のplaceholderでlexerから生成されない。文字リテラルは未対応と明示されており、今回の対象外として実装を追加していない。
- 独立レビュー時に参照先件数71と実測73の差を確認し、完了記録では現在の参照先一覧へ案内する形に同期した。追加した完了記録のリンクも再検証した。
