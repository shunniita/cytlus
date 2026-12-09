# Implementation Plan

要件8群42基準と設計hash`75efb619d8987a9430d343ea53fd3d34f74e6492f6044be795e7f48dad1e686c`に対応する。各工程の進行許可は委任による仮決定で、正式human承認は保留する。

共通AST、型schema、名前表を更新するため、実装は記載順に直列で行う。各実行単位の目安は1〜3時間で、時刻の保証ではない。各単位は固有の開始版とtask差分を固定し、対象検証・別担当確認・必要な修正と再確認を経て完了にする。振る舞いを追加する単位では小さなREDを保存する。環境準備・既存証拠の保存だけの単位は直接検証する。

Task 6.2まではgeneric構文が読めても公開compileの最終受理とはしない。未接続のgeneric使用を専用診断で止め、具体化漏れや型変数が既存の生成器へ流れないようにする。公開受理の未達テストは期待値を弱めず残す。後続の接続で必要なものだけ暫定拒否を外し、最後に全て除去する。既存の非generic programは各単位で動く状態を維持する。

- [x] 1. 開始版と受入検証の根拠を保存する
  - 現在のbranch・HEAD・差分と入力を復元可能な形で保存し、比較用compilerを隔離した出力先へbuildする。既存の実行物を根拠なく開始版とみなさない。
  - 既存snapshot/E2E corpusと固定した拒否入力について、開始版の生成C・診断・exitと固定runtime期待値への結果を保存する。各入力・実行物・toolchainのhashを残す。
  - 新旧compilerを同じ絶対source pathへ渡せる比較入口を準備し、結果改変や欠落を成功扱いしないことを小さな負対照で確認する。
  - ccccの実体・版・設定と開始時Rustの複雑度・対象数・parse errorを保存し、後の変更ファイルを同じ条件で比較できるようにする。
  - 42基準と今後の検証入口を対応させ、未実装・未実行を明記する。既存の完全ログを再利用できる範囲を確認し、標準suiteを理由なく重複実行しない。
  - 完了時には隔離compilerを起動でき、入力の再読込・自己比較・負対照が成功し、比較用の原本と完全ログへたどれる。
  - _Boundary: Validation_
  - _Requirements: 7.4, 8.3, 8.4_

- [x] 2. 型引数を持つ構文と位置を保持する
- [x] 2.1 型宣言と型使用の引数を解析する
  - struct/enumの型仮引数と、型位置の明示的な型引数を保持する。複数引数・module修飾・入れ子・配列を解析し、型の閉じとしての`>>`と`>=`を文脈限定で分ける。
  - lexerのshift/比較token化、字句エラー一回、型parserのcur/peek契約、構文エラー後の前進を維持する。型仮引数/型引数のemptyと末尾commaは拒否する。`as`変換先は参照・配列の内側も既存の型文法を維持し、名前付き型の後の比較と旧診断を変えない。
  - module読込の既存source baseを、新しい型引数と型仮引数の全位置に保つ。AST結合後に再移動せず、既存の全型字面走査とAST構築箇所を整合させる。
  - 未接続のgeneric宣言・使用を公開compileからCへ流さず、暫定診断で止める。
  - 完了時にはparserの型字面・Span・回復の契約が通り、既存shift/比較と非genericの生成/診断比較が一致する。generic値の最終受理はまだ完了としない。
  - _Boundary: GenericTypeSyntax_
  - _Depends: 1_
  - _Requirements: 1.1, 1.2, 1.3, 2.1, 2.4, 2.5, 6.5, 7.4, 7.5_

- [x] 2.2 型引数付きの構築と既存patternを区別する
  - 式の`Name::<...>`を読み、後続のfield構築とvariant構築へ接続する。module修飾、複数引数、入れ子の閉じも扱う。
  - 型位置と同じ`Name<...>`を構築として受理せず、比較式・通常関数呼び出し・既存のmatch識別子の読まれ方を維持する。
  - patternの型名は型引数なしを維持し、明示型引数を付けたpatternを拒否する。壊れた構築の後の独立宣言を保持する。
  - 完了時にはstruct/enum構築ASTと拒否位置の契約が通り、先読みでpending tokenと字句診断を失わず、非genericの比較が一致する。
  - _Boundary: GenericTypeSyntax_
  - _Requirements: 3.1, 3.2, 3.4, 3.5, 4.1, 6.5, 7.4_

- [x] 3. 型宣言の解決と展開の停止条件を定める
- [x] 3.1 宣言と型仮引数を束縛する
  - 元の型宣言と具体型の識別を分け、宣言名・型引数の個数・属性を収集する。型仮引数のshadow、自己名衝突、トップレベル名衝突を検査する。
  - 固定名は宣言module、使用側の型引数は使用moduleで解決する。未使用templateでも固定名・arity・公開型・重複・配列長と、symbolic段階で判定できる非依存の禁止を検査する。
  - 型仮引数を含まない閉じた部分型式と、実際に型引数へ依存する検査を区別する。具体schemaを要する閉じた型式は、配列全体・source Span・使用位置を保持してTask 4.1のseed収集と4.2の検査へ渡す。Unit/ref型引数と未提供の属性・generic関数等の迂回を拒否する。
  - 完了時にはmodule別の同名型、非公開template、不正な未使用template、shadowと衝突の受理/拒否が直接検査で固定される。
  - _Boundary: TypeInstantiation_
  - _Depends: 2.2_
  - _Requirements: 1.4, 1.5, 2.5, 4.1, 4.2, 4.4, 6.1, 6.5, 7.3, 7.5_

- [x] 3.2 有限の具体化と無限展開を区別する
  - 型仮引数が使用先の各引数へ渡る依存と、array/named型で包まれるgrowthを調べる。型の分解や条件付き置換を追加しない。
  - 要求された展開でgrowthを含む強連結成分を診断し、未使用templateの任意引数を仮展開しない。使用側の有限nesting、定数への収束、phantom、仮引数の入替えを誤拒否しない。
  - 同じ具体keyへの再訪と実field/payloadの値包含循環を別に扱い、任意深さ上限で判定を代替しない。
  - 完了時には設計の有限/直接growth/相互growth/入替えgrowth/定数reset/未使用growthの対が期待どおりとなり、無限例はtimeoutやpanicではなく有限の診断で止まる。
  - _Boundary: TypeInstantiation_
  - _Requirements: 2.4, 6.1, 6.2, 6.3, 6.4, 6.5_

- [x] 4. 具体型の集合を構築して凍結する
- [x] 4.1 全静的使用から具体schemaを作る
  - 非generic singletonを従来順に予約し、宣言と順序付き型引数列の同じkeyを同じ具体型へまとめる。phantom引数も型同一性に含める。
  - signature、field/payload、local型注釈、全構築式、cast先、閉じたtemplate型式を収集する。未使用関数や短絡内の型使用も検査する。
  - 使用側の引数を内側から解決してからschemaを展開し、構築中・完成・失敗を区別する。失敗keyを再展開せず、独立seedを続ける。
  - 完了時には同一/異種instance、複数引数、phantom、有限の入れ子、全型使用位置が具体schemaへ解決され、同じfield Spanの別具体化を取り違えない。
  - _Boundary: TypeInstantiation_
  - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.6, 6.1, 6.2, 6.4, 6.5_

- [x] 4.2 具体型の所有分類と位置制約を検査して凍結する
  - 明示moveを元宣言から読み、具体field/payloadでmoveを固定点まで伝播する。phantomのmove引数をcopy具体化へ誤伝播させない。
  - resolved配列と型引数への置換後の配列を検査し、move配列・Unit・参照保存の禁止を維持する。template共通不正とinstance固有不正を区別する。
  - 実field/payloadの値包含循環と型出力順を検査する。source使用の失敗は一度だけ診断し、Unknownによる派生抑止と独立seedの検査を維持する。
  - 制約を検査した型集合を凍結し、後段で新しいinstanceを作らない。
  - 完了時にはcopy/move具体化、phantom、置換配列、循環の受理/拒否が通り、一つの不正instanceから別の合法instanceを無効化せず、不完全schemaを検証済み境界へ渡さない。
  - _Boundary: TypeInstantiation, ConcreteTypeIntegration integration_
  - _Requirements: 5.1, 5.5, 5.6, 6.2, 6.3, 6.5, 7.1_

- [x] 4.3 凍結した具体型とglobal検査を統合する
  - field/payloadの型を具体schemaへ集約し、複数具体化をSpanだけの表へ登録しない。通常関数のlocal/parameter/returnの既存表は維持する。
  - signatureの型解決と公開型検査を具体originへ接続し、phantomを含むprivate型引数を検査する。
  - repr(C)/extern/exportの直接・間接のgeneric拒否と、元宣言の属性・固定名の参照を整合させる。
  - 完了時には具体化を含むglobal型検査、private/ABIの拒否、非genericの型・診断比較が通り、凍結済みの型情報だけを本体検査へ渡す。
  - _Boundary: TypeInstantiation, ConcreteTypeIntegration integration_
  - _Requirements: 2.6, 4.3, 4.4, 6.5, 7.1, 7.3, 7.4_

- [x] 5. 具体型の値と所有を既存の意味へ接続する
- [x] 5.1 構築とmatchの具体型を検査する
  - struct/enum構築を具体schemaへ解決し、field/payload、文脈依存literal、型表示を型引数別に扱う。
  - patternの宣言を対象具体型のoriginへ照合し、対象schemaのpayloadだけを束縛する。網羅性・重複・式/文armの既存規則を維持する。
  - 異なる具体化の構築・projection・関数間受渡し・入れ子を同じ本体で扱い、本体を一度だけ解析する。
  - 完了時には同一templateのi32/bool等を混同せず、別宣言や異なる引数列の値は拒否し、pattern型引数とpayloadの不正操作を正しい位置で診断する。
  - _Boundary: ConcreteTypeIntegration_
  - _Depends: 4.3_
  - _Requirements: 2.2, 2.3, 3.3, 3.4, 3.5, 3.6, 4.2, 6.5_

- [x] 5.2 凍結した具体型の消費・参照・deferを統合する
  - Task 4.2で確定したcopy/move分類と有効性を使い、値渡し・代入・所有match・returnの全体消費と再使用拒否へ接続する。
  - 観察match・参照の場所/権限/競合・defer登録時保護と逆順消費を具体型で検査する。部分moveや暗黙copyを追加しない。
  - 同じtemplateのcopy/move具体化を一つの本体で扱い、それぞれの消費状態を区別する。
  - 完了時には再使用拒否、観察ignore、参照の重複、deferの消費が直接テストで通り、既存の参照・move・defer契約を維持する。
  - _Boundary: ConcreteTypeIntegration_
  - _Depends: 4.2_
  - _Requirements: 5.1, 5.2, 5.3, 5.4, 6.5_

- [x] 6. 具体型を標準Cの実行へ統合する
- [x] 6.1 C名と保持する型を決める
  - 元の宣言添字と具体型IDの直接対応を、origin/singletonの対応へ移す。非genericのC名割当て順を維持し、genericは具体IDと既存の衝突回避を使う。
  - rootの非generic singleton、保持関数・型、exportから必要な具体schemaを保持する。template単体をC定義へ出さず、phantom引数を不要なstorage依存にしない。
  - 同名templateの別module、同一関数の複数具体化、empty struct、未使用関数の具体化を扱う。
  - 完了時には必要な具体型のC名と定義順が衝突せず、未使用定義が出力から除かれ、非genericの生成C比較が一致する。
  - _Boundary: ConcreteTypeIntegration_
  - _Requirements: 2.2, 4.5, 7.1, 7.2, 7.4_

- [x] 6.2 公開compileから実生成Cまで接続する
  - 具体型になった構築・match・配列・参照・deferを完成した評価計画と既存描画へ渡す。型別の一時値と再帰呼び出しごとのlocal storageを保つ。
  - 静的型使用の収集とすべての下流参照を照合し、未接続のgeneric暫定拒否を除く。instance追加・未解決型・構築途中schemaを検証済み境界の外へ出さない。
  - Task 2〜5で未達のまま保存した公開compile受理テストを全て通し、最終仕様で拒否すべきものだけを拒否する。
  - 完了時にはPair/Maybe/Outcome、copy/move、module、観察、配列、defer、再帰を実コンパイラからCへ変換し、一構成で固定値・traceが一致する。未説明の既存生成/診断差は残さない。
  - _Boundary: TypeInstantiation, ConcreteTypeIntegration integration_
  - _Requirements: 2.6, 3.1, 3.3, 3.6, 4.5, 5.1, 5.2, 5.3, 5.4, 5.6, 7.1, 7.2, 7.4_

- [x] 7. 実行matrixと失敗判定を完成させる
- [x] 7.1 固定oracleと専用runnerを準備する
  - 値・構築順・選択arm・配列独立性/境界停止・module・move/観察/defer・再帰をfixtureと固定CSVへ対応付ける。生成Cや実行結果から期待値を作らない。
  - 既存のcommand捕捉・record・停止handlerと証拠保存を再利用し、実行物と観測ログを分ける。開始失敗・timeout・欠落/重複case/lane・不一致・入力変更を失敗にする。
  - 完了時には一構成で正常fixtureが成功し、壊れたoracleと各失敗注入が非成功として記録される。probeを32構成完了と扱わない。
  - _Boundary: Validation_
  - _Depends: 6.2_
  - _Requirements: 3.3, 3.6, 5.3, 5.4, 5.6, 7.1, 7.2, 8.2, 8.4_

- [x] 7.2 全32構成の生成Cを実行する
  - gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestandingを直列に実行し、固定oracleへ値・trace・停止を照合する。
  - 入力hash、compiler実体/version、完全command、stdout/stderr/exit、全case/laneの集約を保存し、失敗があれば起因箇所を修正して必要な範囲を再確認する。
  - 完了時には全32構成が実生成Cで成功し、runner契約と結果の入力が一致する。未確認laneを成功や省略として埋めない。
  - _Boundary: Validation_
  - _Requirements: 3.3, 3.6, 5.1, 5.2, 5.3, 5.4, 5.6, 7.1, 7.2, 8.2, 8.4_

- [x] 8. 利用文書と実行可能な例を同期する
  - 宣言、明示型引数、Pair/Maybe/Outcome、module、入れ子、copy/move、観察・deferの完全programを掲載し、主要な拒否例も用意する。
  - 文書から受理/拒否例を取り出して実コンパイラと生成Cで検証する。標準Option/Resultと汎用関数は未提供であることを区別する。
  - 利用範囲と技術的な検証状況をREADME・言語仕様・steeringへ同期し、42基準の対応を実在する検証入口へ更新する。過去の正式承認や公開状態は変えない。
  - 完了時には文書自身の受理例が固定値で実行でき、拒否例が期待位置で拒否され、全基準に検証入口と状態がある。
  - _Boundary: Validation, ConcreteTypeIntegration integration_
  - _Depends: 7.2_
  - _Requirements: 1.1, 2.1, 3.1, 3.4, 4.1, 5.1, 5.3, 5.4, 6.4, 7.3, 7.5, 8.1, 8.4_

- [x] 9. 統合回帰と最終審査を完了する
  - 標準検証、tagged-unions・参照・move・defer・配列・module・reachability・評価順序の影響範囲、fmt・warnings-denied clippyを直列に検証する。対応する完全ログは再利用する。
  - 開始版との非generic生成C・診断・runtimeを同じ入力で比較し、未説明の差を期待値更新で通過させない。
  - 同じ版・設定のccccで変更Rustの前後値と対象数・parse errorを保存する。複雑度だけを下げる分割は行わない。
  - CIへ専用契約・matrixと証拠保存を接続し、設定確認と実際の実行結果を区別する。push/merge/releaseは今回の許可に含めない。
  - 42基準と設計の境界、型展開の停止、ID・Span・move有効性・ABI・保持を別担当が審査し、必要な修正・対象再検証・再審査を行う。
  - 完了時には未解決の必須指摘・未確認基準がなく、task完了とfeature全体の検証手順に沿った技術的GOの証拠が対象版へ結び付き、正式承認・公開保留と区別される。
  - _Boundary: Validation_
  - _Requirements: 6.3, 6.4, 6.5, 7.4, 8.2, 8.3, 8.4_
