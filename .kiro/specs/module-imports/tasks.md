# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。module構文は言語の公開面を大きく決めるため、実装の着手前に利用者の確認を受けることが望ましい。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。gccを使う検証はBashツールから`pwsh`で起動する。

- [x] 1. 読み込みと構文
- [x] 1.1 SourceMapとbase offset付きの字句解析を加える
  - 新規`src/source_map.rs`に`SourceFile`・`SourceMap`・`locate`（範囲は`base`から`base+長さ`まで）を置き、`Lexer::with_base`で全tokenのspanへbaseを加える。`render_in(map, diagnostic)`を`src/diagnostic.rs`へ加え、既存の`render`は残す。
  - baseが0のときにspanと診断の表示が従来と同一であること、baseを与えたときに`locate`が正しいファイルと局所位置を返すこと（EOFを含む）をunit testで確かめる（REDを保存）。
  - 既存の全test・snapshotが変わらず成功する。
  - _Boundary: SourceMap, DiagnosticsAndCli_
  - _Requirements: 4.2_

- [x] 1.2 `import`・`pub`・修飾付きの名前を構文に加える
  - `Program.imports`、`FunctionDef`・`StructDef`の`module`・`public`、`Expression::QualifiedName`、`TypeSyntax::Named.module`、`StructLiteral.module`を加え、designのModuleSyntaxの規則で解析する。単一ファイルではすべて`ModuleId(0)`と修飾なしになる。
  - 新しい`match`の腕は、typingでは「module未対応」の明示の診断にし、evaluation・codegen・cnamesの腕はtypingを通らないので`unreachable!`にする。
  - 構文の各誤り（後置の`import`、`;`の欠落、余分なtoken、`pub`の位置・重複）が宣言ごとに1件で後続を回復すること、識別子`pub`の従来の利用、`if a.b {}`の不変、`import`を含む単一ファイルの入力が修飾付きの名前でtypingの未対応の診断になりpanicしないことを`tests/modules.rs`で確かめる（REDを保存）。既存の全test・snapshotが変わらない。
  - _Boundary: ModuleSyntax, ModuleNamespaces, ModuleCNames, ContractTests_
  - _Depends: 1.1_
  - _Requirements: 1.2, 1.8, 2.2, 2.3, 2.6, 6.3_

- [x] 1.3 moduleの読み込みとcompile APIを実装する
  - 新規`src/modules.rs`に`ModuleSource`（ファイルsystemとin-memory）、探索（同じdirectory、名前の完全一致）、読み込み順（深さ優先・各ファイル1回）、循環・重複import・不正なmodule名の診断、表示path、段階の規則（読み込み・字句・構文の誤りだけを返す）、宣言への`ModuleId`の付与と1つの`Program`への統合を置く。`src/lib.rs`へ`compile_program`と`ProgramFailure`を加え、`compile`は`import`があればin-memoryの経路を使う。
  - in-memoryの`ModuleSource`で、欠落・大文字小文字の不一致・不正な名前・自己/間接/rootへの循環・ひし形・重複import・読み込み順・表示path・読み込み/字句/構文の診断の段階と順序を`tests/modules.rs`で確かめる（REDを保存）。fixtureはmodule間で異なる名前を使い、修飾付きの参照を使わず、意味解析の受理やC出力は確かめない（2.xで扱う）。
  - `import`を含まない既存の`compile`の呼び出しの結果が変わらない。
  - _Boundary: ModuleLoader, ContractTests_
  - _Depends: 1.2_
  - _Requirements: 1.1, 1.3, 1.4, 1.5, 1.6, 1.7, 4.1, 4.3, 4.6, 4.7_

- [x] 2. 名前空間とC名
- [x] 2.1 moduleごとの名前の表と修飾付きの名前の解決を実装する
  - `collect_globals`・`resolve_globals`の名前の表とstruct名の集合を`(ModuleId, 名前)`にし、修飾付きの名前の解決（呼び出し・値・代入先・型の位置、`wrapping_*`へ解決しない）、未定義（式の`x.f`と型の`x.T`の違い）、再公開なし、moduleの中の既存規則の適用を実装する。型検査が呼び出しごとの`FunctionId`、structリテラルごとの`StructId`を記録し、`ValidatedProgram`から引けるようにする。評価計画では`QualifiedName`の呼び出し先を`Identifier`の呼び出し先と同じに扱う。`compile_program`は、修飾付きの呼び出しを含む入力について、codegenの前で「未対応」の明示の診断を返す（2.5で外す）。
  - 各規則と記録の引き当てを`tests/modules.rs`で確かめる（REDを保存）。module間の同名の受理は検証の結果までを確かめ、生成Cのcompileは2.5で確かめる。修飾付きの呼び出しを含む入力のC生成は2.5まで行わない（validationまでのtest）。
  - 単一ファイルの既存の全test・snapshotが変わらない。
  - _Boundary: ModuleNamespaces, ContractTests_
  - _Depends: 1.3_
  - _Requirements: 2.4, 2.5, 2.8, 2.11, 3.6_

- [x] 2.2 公開範囲と名前の制限を実装する
  - 公開範囲（2.7）、型の可視性（2.9・2.10）、rootの`pub`（2.12）、module名の隠蔽の禁止（3.2）、root以外の`main`（3.5）を実装する。
  - 各規則の受理と拒否（位置・件数・C不出力）を`tests/modules.rs`で確かめる（REDを保存）。
  - _Boundary: ModuleNamespaces, ContractTests_
  - _Depends: 2.1_
  - _Requirements: 2.1, 2.7, 2.9, 2.10, 2.12, 3.2, 3.5_

- [x] 2.3 固定名の一意性とexternの統合を実装する
  - 全moduleの固定名を集め、解決済みの型で同signatureの`extern "C"`を統合し、異なるsignature・externとexport・exportどうし・repr(C)どうし・31文字の衝突を読み込み順で後の宣言に診断する。
  - `A.P`と`P`で同じstructを書いたexternの統合、各衝突の診断を`tests/modules.rs`で確かめる（REDを保存）。単一ファイルの固定名の既存testが変わらない。
  - _Boundary: ModuleNamespaces, ContractTests_
  - _Depends: 2.2_
  - _Requirements: 3.3, 3.4_

- [x] 2.4 C名を宣言の同一性で引く形へ変える
  - `CNames`の関数・structのC名を`FunctionId`・`StructId`で引く形にし、codegenの宣言名・呼び出し先・structリテラル・`c_declarator`・`generate_struct`をそれに合わせる。割当ての規則はまだ単一ファイルと同じにする。
  - hostedとfreestandingのsnapshot・既存の全testがbyte単位で変わらないことを成果とする。
  - _Boundary: ModuleCNames, ContractTests_
  - _Depends: 2.3_
  - _Requirements: 4.7, 4.8_

- [x] 2.5 複数ファイルのC名の規則を実装する
  - designのModuleCNamesの規則2–5（固定名の先取り、通常名の衝突の改名、別moduleの固定名と同じ綴りの局所の改名、統合したexternのprototypeを1つにする）と、`QualifiedName`の呼び出しのC生成を実装し、2.1で置いた「未対応」の診断を外す。
  - 同名の関数・struct、rootの通常名とmoduleの固定名、rootのlocalと別moduleの関数・struct・固定名の同名の各組み合わせで、生成Cがgcc/clangでcompileできること、moduleをまたいで使うstructの型定義が依存の順に出ることを`tests/modules.rs`で確かめる（REDを保存）。
  - _Boundary: ModuleCNames, ContractTests_
  - _Depends: 2.4_
  - _Requirements: 3.1, 3.3, 4.8_

- [x] 3. CLI・検証・文書
- [x] 3.1 CLIと複数ファイルの診断の表示を接続する
  - `src/main.rs`をファイルsystemの`ModuleSource`で`compile_program`を呼ぶ形にし、失敗を`render_in`で表示する。`--freestanding`も同じ経路を通す。
  - 複数ファイルの誤りの表示（rootのdirectory部分にファイル名をつないだpath・`/`・行・列）、意味の診断のファイルをまたぐ順序、単一ファイルのCLIの出力の不変を確かめる。
  - _Boundary: DiagnosticsAndCli, ContractTests_
  - _Depends: 2.5_
  - _Requirements: 4.2, 4.4, 4.5, 4.7_

- [x] 3.2 moduleの実行検証の入口を追加する
  - `tests/modules/cases/<case>/`（`main.cyt`・module・`flat.cyt`・必要なら`.c`）と`tests/modules/run_matrix.ps1`を追加し、16構成で`main.cyt`と`flat.cyt`の終了コードと標準出力の一致を確かめる。caseは同名の宣言、moduleをまたぐstructの値渡し、ひし形のimport、検査の停止、同signatureのextern、export、2.5のC名の各組み合わせを含む。
  - 全構成で全caseが成功し、記録が`target/test-logs/modules/<run-id>/`に残る。
  - _Boundary: ModuleMatrix_
  - _Depends: 3.1_
  - _Requirements: 6.2_

- [x] 3.3 利用手順を文書化する
  - `docs/LANGUAGE_SPEC.md`へmoduleの節（`import`・`pub`・修飾付きの参照・ファイルの置き方・compile command・5.2の規則・5.3の対象外）を加え、例を実際に実行する。README 2本とsteeringを同期する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 3.1_
  - _Requirements: 5.1, 5.2, 5.3_

- [x] 3.4 全体回帰と統合検証を完了する（統合task）
  - 標準検証の14段、`tests/modules/run_matrix.ps1`、`tests/freestanding/run_matrix.ps1`、`tests/repr_c/run_matrix.ps1`、fmt・clippy・変更Rustファイルのccccを1担当が直列実行し、全ACの対応付けと統合レビューを行い、`implementation-validation.md`を作る。
  - _Boundary: SourceMap, ModuleLoader, ModuleSyntax, ModuleNamespaces, ModuleCNames, DiagnosticsAndCli, ContractTests, ModuleMatrix, UsageAndEvidence_
  - _Depends: 1.1, 1.2, 1.3, 2.1, 2.2, 2.3, 2.4, 2.5, 3.1, 3.2, 3.3_
  - _Requirements: 6.1, 6.3, 6.4_

## Implementation Notes

- 編集担当は1つなので並行の印は付けない。
- 1.2で加える`match`の腕は、typingでは明示の未対応の診断、evaluation・codegen・cnamesでは`unreachable!`にして、2.1–2.5で順に意味を与える。1.2から2.1の間はtypingが先に拒否し、2.1から2.5の間は`compile_program`がcodegenの前に「未対応」の診断を返すので、途中のtaskの状態でもcompilerはpanicしない。
