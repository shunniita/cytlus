# Task 1.1 の完了検証

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 外部関数宣言を共通の型検査・名前解決・C prototype生成へ統合した。
- EVIDENCE: baseline `130f243733e7de8ded4f821db80706389ce01879`。対象はsrc/{ast,parser,semantic,creserved,cnames,codegen}.rsとtests/extern_c_functions.rs。公開compile APIの実REDはexit 101、実装後のcargo testは984件成功、snapshotは105件成功・失敗/skip 0。fmt/clippy/diff-checkはexit 0。完全ログ・command・環境・7ファイルhashは`target/extern-c-task11/evidence.json`。
- EVIDENCE: 独立native reviewerの判定はAPPROVED。根拠は`target/extern-c-task11-review/review.md`。追加のscope/recovery/helper衝突probeと生成Cのgcc/clang C99構文確認6件もexit 0。
- EVIDENCE: cccc 1.8.0。同一7source範囲は772→782関数、解析エラー0。新testは22関数、解析エラー0。レビューの変更7ファイル範囲では798関数、解析エラー0。parse_extern_functionは認知7/循環6、validate_external_nameは3/6。既存collect_globalsは22/15、CNames::buildは33/20で、数値だけを理由とした分割はしない。
- GAPS: 別translation unitとのlink/runはTask 1.2、標準14段と16構成はTask 2.2に属し、この部分完了には含めない。
- NOTES: controllerは実ログ・hash・reviewを確認してからcheckboxを更新した。review後のsource差分はparser回復境界のコメントへexternを追記した1行のみ。design/research/tasksは、既存extern tokenとProgram構築箇所の実態へ説明を同期した。要件・公開契約・人の正式承認は変更していない。
