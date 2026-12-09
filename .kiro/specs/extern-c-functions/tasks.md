# Implementation Plan

全4タスクの実装・実測と統合後の独立ネイティブレビューが完了した。工程進行は委任による仮許可、正式承認は後回し。Task 1.2/2.1の初回レビューはhost上限によるinline/manual fallbackだったが、最終統合では独立したCodex CLIレビューを実施し、APPROVEDを確認した。

- [x] 1. 外部C関数へ到達する経路を実装する
- [x] 1.1 外部関数宣言を型検査とC生成へ統合する
  - 既存pipelineを使う契約testを先に実行し、外部宣言が未対応のbaselineで失敗するREDを保存する。
  - 本体を持たない外部宣言を表し、通常signatureの索引・型検査・名前解決へ統合する。単独宣言の文法と後続宣言への回復、Unit/scalar限定を確認する。
  - 固定外部名を保ち、既存の拒否/改名集合を外部では拒否する。通常名と31文字境界で衝突する外部宣言は拒否し、導入名と改名結果は有意prefixを避ける。
  - 外部prototypeのみを出し、通常関数のbody走査と既存call plannerを維持する。外部の未使用宣言だけなら定義なしでC出力できる。
  - 完了時には有効な外部呼び出しが正しいprototypeとC callを生成し、不正なABI・型・名前・shadow・引数・重複は位置付き診断でC出力を拒否する。既存snapshotのCは変化しない。
  - 明示的なcompiler横断の統合task。Programの構築箇所を移行し、既存testを維持して、fmt/clippy/Rust/snapshotと変更Rustのccccを確認する。
  - _Boundary: ExternalSyntax, ExternalSemantics, ExternalNames, ExternalEmission, ContractTests_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 3.1, 3.2, 4.1, 4.2, 4.5_

- [x] 1.2 外部Cの実体と別translation unitでlinkして動かす
  - 同名の固定C sidecarがあるfixtureだけ別sourceとしてcompile commandへ足し、sidecarなしの既存経路とstdout/stderr・終了コード・timeout保持を維持する。
  - 8整数端値・bool・Unit/ゼロ引数・前方宣言・未使用外部宣言を実体と結び付ける。未改変の生成Cを使い、C実装は互換なexact-width型を宣言する。
  - C counterで通常callとの混在・実引数の左から各1回・短絡・loop条件・先行checked trapを観測し、外部exit(7)とCyan trapを区別する。
  - 31文字の固定外部名・導入名の衝突回避を含むfixtureと、対応する生成C snapshotを整える。
  - 完了時には生成Cと別C実体のlink先が一致し、sidecarを欠いた参照はlink時に失敗し、未使用外部宣言はsidecarなしで成功する。既存のsidecarなし全E2Eも成功する。
  - _Boundary: LinkExecution, ContractTests_
  - _Depends: 1.1_
  - _Requirements: 2.4, 2.6, 2.7, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.5, 5.1, 5.2, 5.3_

- [x] 2. 利用手順と全構成の検証を完成させる
- [x] 2.1 外部Cを使う手順と境界を利用文書へ反映する
  - Cyan宣言とC側prototypeの対応、実際のcompile/linkコマンド、外部Cへの信頼とFP環境の前提、標準名をshim経由にする制限を利用文書へ反映する。
  - 未使用のCyan関数内の外部参照もlink依存となる制約を示し、進捗と利用可能範囲をsteering/README/言語仕様で同期する。
  - 完了時には実在するfixture・生成C・C実装に対応する再現コマンドと型・名前・信頼境界が文書から分かり、参照先と現実装が一致する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 1.2_
  - _Requirements: 2.1, 2.4, 2.5, 2.6, 2.7, 4.1, 4.3, 4.4_

- [x] 2.2 全構成の実生成物と回帰を検証する
  - 1担当で標準14段を直列実行し、外部fixture16構成と既存評価順序16構成、fmt/clippy/ccccの完全証拠を集める。変更のない同一実行証拠は再利用し、失敗した範囲は修正・再実行する。
  - 完了時には全26基準と証拠を対応付け、独立した実装レビュー・feature検証に未解決の必須指摘がなく、対象revision/入力hash・command・終了コード・ログ・compiler versionから再現できる。
  - 正式承認・PR merge・releaseは完了判定に混ぜない。
  - _Boundary: UsageAndEvidence, ContractTests, LinkExecution_
  - _Depends: 1.1, 1.2, 2.1_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.4, 4.5, 5.1, 5.2, 5.3_
