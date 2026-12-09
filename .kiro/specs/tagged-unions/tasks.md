# Implementation Plan

要件58基準、設計hash `0c4029b568aa41aba50eb09ef757e3bd59c6e26e096f58707d15ffe8eb679a6d`に対応する。工程進行は`workflow-delegation.md`による仮許可であり、正式承認は保留する。

実装は記載順に直列で行う。共通のAST・意味表・型・C名割当・fixtureへ変更が及ぶため、並列実装の指定は付けない。各実行単位は1〜3時間を目安とし、見積りは完了時刻の保証ではない。

各単位は振る舞いを固定する小さなREDを保存して実装し、対象検証・独立レビュー・修正・再審査を経て完了を判定する。未接続の新節点を検証済みとしてcodegenへ渡さず、必要な中間段階では専用の未対応診断で止める。既存programの処理は維持する。実装と重い検証の担当は各1つとし、同じ入力版の完全ログは再利用する。

4.1〜5.3ではparser・型/参照/所有の担当passを直接検証する。公開compile入口の有効なmatch受理は6.2で検証し、それまでは未達として残す。最終受理テストの期待値を中間の未対応診断へ変更しない。不正入力の公開compile診断は、その違反を検出できるpassが接続済みの範囲だけを段階検証する。

- [x] 1. 検証環境と互換性の基準を固定する
  - PowerShell 7、Rust/Cargo、gcc/clang、ccccの実体とversionを確認し、既存runnerを起動できるプロセス環境を準備する。過去のPowerShell実体が現sandboxから起動できない問題を解消してから、依存するmatrixへ進む。
  - 新機能を含まない正常/異常programを、既存snapshot・module・参照・move・defer・条件中のmatch関数から選び、対象一覧と入力hashを固定する。
  - 開始版compilerによる生成C・診断・実行結果、command、stdout/stderr、exitを保存する。生成Cは変更前後で同じ設定とcompilerを使って比較できる状態にする。
  - 全58基準の受入対応表を作り、受理・拒否・実行のどの検証が必要か、後続の担当単位を記録する。
  - 完了時には環境の短い起動確認が成功し、入力と結果の対応を再読込して検証できるbaseline manifestがある。
  - _Boundary: Validation_
  - _Requirements: 9.5, 9.6, 9.7, 10.1, 10.3, 10.4, 10.5_

- [x] 2. enumの構文と型を追加する
- [x] 2.1 宣言・修飾構築・patternを位置付き構文として読めるようにする
  - enum宣言、公開属性、move属性、連続した修飾記号とarm記号を解析する。constructorと通常callを区別し、引数なしでも構築の括弧を要求する。
  - module修飾、複数payload型、末尾comma、禁止属性・空variant一覧・壊れた区切りを扱う。回復は後続の独立宣言を残す。
  - matchのpatternを共通の構文表現にするが、matchの入口と実行は後続単位へ残す。未接続のenum構文はcompile入口で明示拒否する。
  - 完了時にはparserテストが位置と構造を検査し、単独の字句/構文違反が一件、既存の単独colonと予約名の診断が維持される。
  - _Boundary: Syntax_
  - _Requirements: 1.1, 1.4, 2.1, 2.2, 3.2, 3.5, 9.1, 9.6, 10.1_

- [x] 2.2 名前付き型と値包含を統合する
  - struct/enumを宣言順によらず解決し、moduleの公開性・同名衝突・拒否済み名の扱いを既存規則へ統合する。
  - 全variantのpayloadとstruct field、配列要素を横断して循環を検査し、完全型の安定出力順を作る。Unit/参照payloadを拒否する。
  - loaderのenum統合と型記録を接続する。異なる宣言のenumは別型とし、未知型からの派生診断を抑える。
  - 完了時には宣言順を入れ替えた有効型、直接/間接/配列経由の循環、空variantを併せ持つ循環の検査が通り、非enumの定義順はbaselineと一致する。
  - _Boundary: TypeModel, EnumTyping, ModuleIntegration integration_
  - _Depends: 2.1_
  - _Requirements: 1.2, 1.3, 1.4, 1.5, 9.1, 9.2, 9.7, 10.1_

- [x] 2.3 enumのmove分類とC境界の拒否を統合する
  - 属性または全payloadのmove性を、enumと包含するstruct/enumへ伝播させる。循環・未知型があっても検査を終了できるようにする。
  - move型を含む配列を宣言と推論の双方で拒否し、copy型enum配列は許す。
  - enumのrepr(C)、enumを含むC互換struct、extern/export引数・戻り値を、間接包含も含めて拒否する。
  - 完了時にはcopy/move分類・配列・C境界の単独違反fixtureが一件の診断で止まり、既存move/ABIの受理と診断が維持される。
  - _Boundary: TypeModel, Ownership, EnumTyping integration_
  - _Requirements: 6.1, 6.2, 7.5, 9.3, 10.1_

- [x] 3. enum値の構築とC出力を成立させる
- [x] 3.1 型定義・内部名・保持をC出力へ統合する
  - tagと選択payloadを持つ標準C表現を出し、配列wrapperと完全型順へ接続する。全variantが引数なしの場合も空struct/unionを作らない。
  - enum名と内部memberを既存の名前割当へ加え、module・外部固定名・利用者の名前との衝突を防ぐ。
  - root型と到達したnon-root型から全payloadの型閉包を保持する。未使用型・helperの除外規則を維持する。
  - 完了時には型定義のsnapshotとC99の厳格compileが通り、非enumの出力名と定義順がbaselineと一致する。
  - _Boundary: CNames, EnumEmission, ValidatedBoundary, ModuleIntegration integration_
  - _Depends: 2.2, 2.3_
  - _Requirements: 1.5, 9.1, 9.2, 9.3, 9.4, 9.7_

- [x] 3.2 constructorの型と所有の検査を接続する
  - 型名とvariantをlocal名と区別して解決し、payloadの個数と期待型を検査する。裸のvariant、型引数指定、constructorの関数値化を拒否する。
  - 構築引数へ左から右の消費・再使用・参照との重なりの検査を適用する。全enum演算・payload直接field・数値tag操作を拒否する。
  - 完成計画へ渡すconstructor情報と使用型を記録する。未実装の描画へ到達させない中間拒否は維持する。
  - 完了時には同名local、公開/非公開module、arity・型違い、move引数再使用の回帰が通り、別enum間の暗黙変換を拒否する。
  - _Boundary: EnumTyping, Ownership, References integration_
  - _Requirements: 1.5, 1.6, 2.1, 2.2, 2.3, 6.5, 9.1, 10.1_

- [x] 3.3 constructorの評価計画と描画を統合する
  - payloadを順に一度ずつ取得し、後の副作用が先の値を変更しないよう既存のaggregate captureへ接続する。
  - 選択variantだけを初期化し、引数なしvariantも有効な値として構築する。配列・入れ子enum・move型の値を既存の値渡しへ接続する。
  - 完成計画・名前・描画台帳を対応付け、この範囲の中間拒否を外す。
  - 完了時には実生成Cで構築順・配列コピー・関数引数/戻り値/代入が正しい。非選択payloadを読まず、constructorを含まないbaselineは不変となる。
  - _Boundary: Evaluation, ValidatedBoundary, CNames, EnumEmission integration_
  - _Depends: 3.1, 3.2_
  - _Requirements: 1.5, 2.4, 2.5, 6.5, 9.4, 9.7_

- [x] 4. matchの構文・型・scopeを接続する
- [x] 4.1 既存の識別子を維持して式matchと文matchを解析する
  - 対象の括弧、variant/wildcard pattern、armのcommaを解析し、式本体と文blockを区別する。混在、空arm、禁止patternを拒否する。
  - 条件modeと副作用のない先読みで、通常のmatch関数と新しいmatch構文を区別する。field/型/module名としてのmatchを維持する。
  - deferの文matchを入口へ接続し、回復時の前進と後続宣言の保存を確認する。未検証matchは専用診断でcodegen到達を止める。
  - 完了時にはif/while/forの既存関数呼び出しと空block、新しいbool式matchをparserで受理し、通常式/文位置での空matchは公開compile入口で拒否する。有効matchの公開compile受理は6.2へ残す。
  - _Boundary: Syntax_
  - _Depends: 2.1_
  - _Requirements: 3.1, 3.2, 3.5, 5.1, 5.4, 5.5, 8.2, 9.5, 9.6, 10.1_

- [x] 4.2 網羅性・arm束縛・結果型を検査する
  - subjectを外側scopeで検査し、同じenumのpattern・arity・重複・不足名・末尾wildcardを検査する。既知variantでも全armを検査する。
  - pattern名を不変localとして登録し、宣言位置・型・使用の対応を記録する。別armとmatch後へ束縛を持ち越さない。
  - 期待型のある/ない式match、同型結果、Unitの限定位置、文matchの値位置拒否を実装する。全armの戻り値充足は所有の到達性と分ける。
  - 完了時には網羅性・scope・shadowing・型不一致・全arm returnを担当passの直接テストで検査でき、未知型から診断が連鎖しない。有効matchの公開compile契約テストは期待値を保って6.2の未達項目へ残す。
  - _Boundary: EnumTyping, References, ReturnAnalysis integration_
  - _Depends: 4.1, 2.2_
  - _Requirements: 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.4, 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 10.1_

- [x] 5. matchを所有・参照・deferへ統合する
- [x] 5.1 全体消費とarmごとの所有状態を検査する
  - move型subjectを全体として一度消費し、選択payloadの新しい束縛を利用可能な独立所有値とする。全ignoreと空variantでも元rootを消費する。
  - 部分moveを禁止したまま、全armを共通entryから検査し、armの束縛を全出口で除去して後続へ到達する経路だけを合流する。
  - 短絡・loop反復・再初期化・move結果破棄へ接続し、外側callの別引数との消費/参照衝突は全armから収集する。
  - 完了時には担当passの直接テストで、元enumの再使用拒否、payload再所有、return/divergeの合流差、loopと短絡の回帰、別引数衝突の拒否が通る。
  - _Boundary: Ownership_
  - _Depends: 4.2, 2.3_
  - _Requirements: 3.6, 4.2, 4.4, 5.3, 6.3, 6.4, 6.5, 6.6, 6.7_

- [x] 5.2 観察対象と参照検査の実行段階を統合する
  - shared場所と直接の参照仮引数を観察subjectとして認め、読み取り権限・場所・添字の既存検査へ接続する。
  - 観察はcopy payloadだけを束縛し、move payloadはignoreに限定する。利用不可root、一時借用、直接のmutable参照式を拒否する。
  - match内部のsubject取得とarm実行、相互排他的armを別段階として検査し、完了済み観察後の合法な元値更新を受理する。外側callの別引数の保護は短縮しない。
  - 完了時には担当passの直接テストで、内部の更新は受理し、外側callとの重なりは拒否する対が通る。入れ子match、共有/可変参照仮引数、配列の観察も検査する。
  - _Boundary: References, EnumTyping, Ownership integration_
  - _Depends: 5.1_
  - _Requirements: 4.5, 6.5, 7.1, 7.2, 7.3, 7.4, 7.5, 10.1_

- [x] 5.3 deferの保護と実行後状態へmatchを接続する
  - defer登録時にsubjectと全armの外側使用を保護し、patternとarm内localは外側captureへ含めない。
  - 逆順実行時の所有消費・観察・分岐状態を次のdeferへ伝え、未実行deferの保護とreturn消費を検査する。
  - defer内return/defer禁止、loopのscope終了、停止/外部非復帰時の既存契約を全armへ適用する。
  - 完了時には担当passの直接テストで、登録後更新・同名pattern・全arm保護・逆順消費の受理/拒否が固定され、既存defer契約は不変となる。
  - _Boundary: Ownership, EnumTyping integration_
  - _Requirements: 4.4, 8.1, 8.2, 8.3, 8.4, 8.5, 10.1_

- [x] 6. matchの値と制御フローをCへ統合する
- [x] 6.1 完成計画と束縛のstorageを割り当てる
  - 所有subjectの値、観察場所とtag、選択payloadのcaptureを型付き計画にする。観察のためにenum全体をコピーしない。
  - pattern宣言別の固有storageと使用対応を既存C名割当へ接続し、複数の文やdeferをまたぐ値を完全式slotと共有しない。
  - 式armは外側完全式へ含め、aggregate結果のread/projectionを既存backingへ接続する。新節点の全使用型・位置検索・temp要求を走査する。
  - 完了時には入れ子と同名pattern、複数matchの計画とstorageが衝突せず、未完成計画を検証済み入力へ渡さない内部検査が通る。
  - _Boundary: Evaluation, ValidatedBoundary, CNames integration_
  - _Depends: 5.1, 5.2, 5.3_
  - _Requirements: 4.1, 4.2, 4.4, 4.5, 5.3, 5.7, 7.2, 8.1, 8.2, 9.2, 9.4_

- [x] 6.2 式matchと文matchの実行を成立させる
  - 式matchをcommaと条件演算、文matchをif/elseで描画し、対象を一度、選択armだけを実行する。全payload取得をbodyより先に行う。
  - Unit、scalar、str、配列wrapper、struct、enum、move結果を扱い、aggregate結果のfield/indexは安定した値storageから読む。
  - 短絡・loop・return/deferの位置を保ち、新経路を台帳へ登録する。deferは一度描画した行を既存どおり複製する。
  - 残るmatchの中間拒否を外す。全armのmodule使用型/call/helperを保持し、未使用関数の検査を省かない。
  - 完了時には4.1〜5.3で未達とした有効matchの公開compile受理がすべて通り、実生成Cで一回評価・非選択arm・観察後更新・同名束縛・array projection・defer順序が正しく、台帳の未描画/二重登録がない。
  - _Boundary: EnumEmission, ModuleIntegration integration_
  - _Depends: 6.1, 3.3_
  - _Requirements: 3.1, 3.6, 4.1, 4.5, 5.1, 5.3, 5.4, 5.7, 6.3, 6.4, 7.2, 8.1, 8.2, 8.5, 9.2, 9.4_

- [x] 7. 実行matrixと利用例を完成させる
- [x] 7.1 専用runner・fixture・oracleを準備する
  - 設計の専用matrix runner、C driver、Cytlus fixture、値/副作用/停止の固定oracleを作成し、既存の実行記録helperと捕捉方式を再利用する。
  - fixtureを受入対応表へ結び、生成Cの出力から期待値を作ることなく各結果を定める。hostedとfreestandingのcustom trapを実行できる入口を作る。
  - 正常な代表fixtureの一構成を実行し、開始失敗・timeout・欠落lane・期待値違い・壊れたoracleを成功として扱わない集約契約を負対照で検査する。
  - 完了時にはrunnerを直接起動でき、一構成の正常試行が成功し、各負対照が非成功として記録される。全32構成は7.2へ残す。
  - _Boundary: Validation_
  - _Depends: 1, 6.2_
  - _Requirements: 10.3, 10.4, 10.5_

- [x] 7.2 実生成Cを32構成で検証する
  - 既存runnerの記録形式を使い、gcc/clang × C99/C11/C17/C23 × O0/O2の16構成をhosted/freestandingそれぞれで検証する。
  - 構築順、対象一回、非選択arm、配列payload、観察後更新、move/defer/loop、再帰呼出し、非root型の保持を固定oracleへ対応付ける。
  - 値だけでなく副作用・停止順をCytlusのfreestanding preludeとcustom trapで実測する。手書きCの試作やcompile-onlyで代替しない。
  - 7.1で検証したrunnerとoracleで全構成を実行し、失敗があれば実装またはrunnerの起因箇所を修正して必要な範囲を再検証する。
  - 完了時には全構成の入力hash・compiler実体/version・command・stdout/stderr・exitが残り、必要な停止fixtureも固定oracleと一致する。
  - _Boundary: Validation_
  - _Depends: 7.1_
  - _Requirements: 2.4, 2.5, 4.5, 5.7, 6.7, 7.2, 8.1, 8.2, 8.4, 8.5, 9.2, 9.4, 10.4, 10.5_

- [x] 7.3 利用文書と実行可能な例を同期する
  - 宣言、引数なし/複数payload、式/文match、網羅性、shadowing、move、観察、module、deferの受理/拒否例を掲載する。
  - 具体的な成功/失敗enumから値を取り出して後続へ渡す例を実行し、非提供のgenerics/Option/Result/一般pattern/借用/C ABI/自動解放を明記する。
  - sourceコメントと公開文書のうち今回変更する契約を同期し、過去の承認済み仕様と正式承認保留を維持する。
  - 完了時には文書の受理例が実行fixtureと一致し、受入対応表の全基準が実装・検証入口へ結び付く。
  - _Boundary: UserDocumentation, Validation integration_
  - _Requirements: 10.2, 10.3, 10.5_

- [x] 8. 統合回帰と独立レビューを完了する
  - 標準検証セット、影響する参照・move・defer・評価順・配列・moduleの回帰、fmt・warnings-denied clippyを直列で行う。
  - 開始版との非enum生成C・診断・実行比較を行い、差があれば起因箇所を調査して修正する。未説明のsnapshot更新やallowlist拡張で通過させない。
  - 同じversion・設定のccccで変更Rustを前後比較し、対象数・解析エラー・複雑な関数を記録する。数値だけを下げる分割は行わない。
  - 全58基準と完成計画/境界を独立レビューし、必要な修正と対象再検証・再審査を行う。タスク完了とfeature検証の手順に従い、対象revisionと証拠hashを記録する。
  - 完了時には未解決の必須指摘と未確認の受入基準がなく、技術的GOと正式承認・merge・release保留を区別した報告がある。
  - _Boundary: Validation_
  - _Depends: 7.2, 7.3_
  - _Requirements: 9.7, 10.1, 10.3, 10.4, 10.5_
