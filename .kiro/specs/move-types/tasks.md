# Implementation Plan

正式承認は保留し、workflow-delegation.mdの委任に基づき進める。各タスクは作業開始時点の差分基準、実際のRED/GREEN、独立レビューを残す。途中の構文受理や単体検証はfeature完成を意味しない。全タスクと統合検証が通るまで公開・mergeしない。

同じAST・意味解析入口・契約テストを共有するため、実装は直列とする。重い検証の担当も一人にする。実行可能な単位は小項目と、子項目のない大項目である。

- [x] 1. move型の宣言と禁止された型位置を扱う
- [x] 1.1 属性の受理と構文回復を追加する
  - 着手前にHEAD・dirty内容・未追跡対象を復元可能な形で保存し、Rust、PowerShell、C compiler、ccccの実体と版を記録する。既存の標準runnerを確認し、実行用の依存追加はしない。
  - 属性の順序、重複、引数、不正位置、通常識別子としてのmoveについて、変更前の失敗を保存してから構文とASTを更新する。
  - 既存fixtureとmodule統合を新しい属性情報に対応させる。名前解決や所有状態はここでは変えない。
  - 属性の正誤と後続宣言への回復を検査するテストが通り、既存parserテストが通ることを完了条件とする。変更前後の複雑度と解析失敗の有無を記録する。
  - _Boundary: MoveDeclarations_
  - _Requirements: 1.1, 1.4, 6.2, 6.5_

- [x] 1.2 move型の伝播と型宣言・C境界の制限を実装する
  - 明示moveを起点に、含有するstructへ宣言順とmoduleに依存せず伝播させる。通常の値型は従来のままにする。
  - move型配列の全型位置、repr(C)との併用・含有、extern/exportの値渡しを、既存の曖昧なABI診断と重複させず拒否する。
  - 無効・循環・欠落した型を、所有検査に使える型と区別する。既存の型診断を維持する。
  - 宣言の契約テストがREDからGREENになり、通常structの生成形を維持することを完了条件とする。
  - _Boundary: MoveDeclarations_
  - _Requirements: 1.1, 1.2, 1.3, 1.5, 1.6, 6.3, 6.4, 6.5_

- [x] 2. 式と制御フローの所有状態を検査する
- [x] 2.1 値の移動・再初期化と部分値の使用を検査する
  - 型付け済みの束縛を宣言位置で識別し、初期化・代入・値引数・return・field初期値・式文での消費を左から右へ反映する。
  - 可変localの全体再初期化、自己代入、copy fieldの読書き、移動後使用、部分move、move field置き換えを区別する。右辺でrootを移動した後のfield書込みも拒否する。
  - 一直線の処理を持つ関数の検査を意味解析へ接続する明示的な統合を含む。不完全な型・解決記録には成功経路用のpanicする照会を使わない。
  - 各消費位置・再初期化・shadowing・診断位置と件数のテストがGREENになることを完了条件とする。残る分岐/loop/deferは未完成として記録する。
  - _Boundary: MoveFlow, MoveDeclarations_
  - _Depends: 1.2_
  - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 3.1, 3.2, 3.3, 3.4, 4.7, 6.5_

- [x] 2.2 参照先の保護と同一呼び出しの消費競合を検査する
  - 借用自体は移動させず、参照越しのmoveとmove値全体の置き換えを拒否する。
  - 同じ呼び出しの参照と他の引数の消費を両順序で拒否し、入れ子・短絡内の消費も検査する。別の引数内で完了した内側の借用は持ち越さない。
  - 既存の参照場所と重なり判定を再利用し、一つの競合から派生した診断を重複させない。
  - 競合の両順序、再借用、copy field更新、完了済み内側借用の受理を示す契約テストがGREENになることを完了条件とする。
  - _Boundary: MoveReferences_
  - _Requirements: 3.5, 3.6, 3.7, 6.5_

- [x] 2.3 分岐・短絡・反復の合流を実装する
  - 到達可能な分岐だけを合流し、return後を除外する。条件相関を推測せず、短絡の左右も保守的に合流する。
  - whileとforを固定点まで解析し、初期化・条件・本体・更新の実行順、ゼロ回の反復、反復localの除去、再初期化を反映する。
  - 条件なしとboolean trueのloopだけは偽の出口を作らない。既存の戻り値充足と到達不能部分の型検査は維持する。
  - 二回目で失効する値、条件・更新での消費、return側、body-local、無限loop後の反例を含む契約テストがGREENになり、反復で診断件数が増えないことを完了条件とする。
  - _Boundary: MoveFlow_
  - _Requirements: 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 6.5_

- [x] 3. deferの登録・保護・逆順実行を所有検査へ統合する
  - 外側の値を読む・借りる・消費する使用だけを保護し、内部localと古い値を読まない全体代入左辺を除く。field更新と右辺使用は保護する。
  - 登録時にcaptureの利用可能性を確かめ、実行時に自分の保護だけを外して通常終了とreturnの逆順消費を反映する。
  - 分岐ごとのframe、loop本体終了、return値を先に評価する順序、未実行defer同士の保護を統合する。停止時の既存動作は変えない。
  - 内部local/shadowing、複数defer両順序、保護中の再代入、全体代入だけのdefer、外側値の消費を含むテストがGREENになることを完了条件とする。
  - _Boundary: MoveDefer, MoveFlow_
  - _Depends: 2.3_
  - _Requirements: 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.7_

- [x] 4. 診断回復・module・値の破棄をコンパイル全体へ統合する
  - 関数内診断、無効型への依存、必要な解決表を適格性へ集約する。途中の欠落ではその関数の所有結果だけを破棄し、完全な独立関数を引き続き検査する。
  - 到達不能部分も含めてmove値を捨てる式文とfor更新位置を保存し、厳密なC警告でもコンパイルできる形で評価する。所有のruntime状態や自動解放は追加しない。
  - moduleの名前・型解決と到達可能性、独立診断、C不出力を端から端まで確認する。
  - 全静的契約がGREENになり、無効struct/未解決call/重複/循環入力でpanicせず、独立正常関数の誤りを保持することを完了条件とする。C99の両profileで代表例を実行する。
  - _Boundary: MoveDeclarations, MoveFlow, MoveReferences, MoveDefer, MoveValidation_
  - _Depends: 1.2, 2.2, 3_
  - _Requirements: 2.6, 6.1, 6.2, 6.4, 6.5, 7.3_

- [x] 5. 実行検証と利用文書を揃える
- [x] 5.1 所有型の実行matrixを追加する
  - 既存の参照matrixからrunner・CSV・C harnessの必要な形だけを再利用し、件数を照合する。C入口はscalarに限り、内部でmove値を生成する。
  - 構築・消費・借用、評価順序、再帰、module、分岐/loop、defer、値の破棄を値とtraceで観測する。
  - GCC/Clang × C99/C11/C17/C23 × O0/O2の16構成をhosted/freestandingで直列実行し、stderr・停止marker・観測件数を確認する。
  - 全構成の完全ログと終了コード、入力hash、case対応を保存して成功を確認することを完了条件とする。
  - _Boundary: MoveValidation_
  - _Depends: 4_
  - _Requirements: 6.1, 6.2, 7.3, 7.4_

- [x] 5.2 利用例と対応基準を文書化する
  - moveとcopyの違い、借用と消費、再初期化、deferの実行順をコンパイル可能な例で説明する。
  - 自動解放なし、部分move・move配列・move field置き換え・Cへのmove値渡し非対応を明記する。過去の調査記録や承認hashは書き換えない。
  - 全44 ACを静的/実行テストへ対応付け、実装状態と正式承認を区別して公開文書・steeringを更新する。
  - 記載例の実行、参照先、差分、AC対応漏れ0を確認し、文書とコードの不一致が残っていないことを完了条件とする。
  - _Boundary: MoveValidation_
  - _Requirements: 1.3, 2.6, 7.1, 7.2, 7.3_

- [x] 6. 回帰証拠と独立統合レビューでfeatureを判定する
  - 開始版から隔離したbaseline binaryを用意し、全E2Eの受理・拒否・実行結果と非moveの生成Cを比較する。既存worktreeや共有targetを壊さない。
  - 標準14段、fmt、clippy、複雑度の変更前後と解析エラー数を保存する。参照/defer/評価順序/配列境界/module/freestanding/repr(C)/到達可能性は入力・出力・環境を照合し、対応する既存証拠を再利用、不足分だけ実行する。
  - 独立reviewerへtask別差分と完全ログを渡し、具体的指摘を修正・再検証する。要件・設計・タスクの対象版と証拠を照合する。
  - 必須検証と独立レビューを満たしたときだけFEATURE_GOを記録し、正式承認・merge・releaseを保留したまま報告する。
  - _Boundary: MoveValidation_
  - _Depends: 5.1, 5.2_
  - _Requirements: 6.4, 7.3, 7.4, 7.5_

## Implementation Notes

- GCCのcc1が0xC0000139で起動できない環境では、検証プロセス内のPATH先頭へ`C:/msys64/ucrt64/bin`を置き、実体・終了コード・環境を記録する。ユーザー共通設定は変更しない。
- task 1.1の構文・回復・14件のテストとRust全体1,301件を検証済み。native fresh reviewerはhost上限で起動できず、親のinlineレビューとGemini補助レビューを使用した。制約と証拠は[完了記録](verification/task-1.1.md)を参照。
- task 1.2の型分類・配列/C境界の制限を実装し、契約24件を含むRust全体1,312件と通常C出力244比較が成功した。fresh native独立レビューは合格。[完了記録](verification/task-1.2.md)を参照。次はtask 2.1の所有状態検査。
- task 2.1で直線関数の所有検査を接続し、契約33件・flow unit 2件を含むRust全体1,323件と通常C出力244比較が成功した。fresh native独立レビューは合格。[完了記録](verification/task-2.1.md)を参照。この段階では制御構造を含む関数の所有結果を除外する。task 2.3でif/短絡/loop、task 3でdeferの除外を解除する。shadowingは型付け済み内blockで検証した。
- task 2.2で参照越しのmove・置換と同callの消費競合を検査し、契約44件を含むRust全体1,334件、通常C出力244比較、独立CLI反例24件が成功した。fresh native独立レビューは合格。[完了記録](verification/task-2.2.md)を参照。短絡内の消費を検査するため設計どおりの状態合流を前倒しした。次のtask 2.3ではif/loopの除外を解除する。deferは引き続きtask 3の対象とする。
- task 2.3でif/loopの除外を解除し、到達性・分岐合流・反復の固定点解析を実装した。契約57件・flow unit 3件を含むRust全体1,348件、通常C出力244比較が成功し、独立CLI入力25件の契約を確認した。fresh native独立レビューは合格。[完了記録](verification/task-2.3.md)を参照。次はtask 3のdefer登録・保護・逆順実行で、deferを含む関数の除外を解除する。
- task 3でdeferを含む関数の除外を解除し、外側値の登録時保護・逆順実行・returnとloopのframe管理を実装した。契約68件・flow unit 4件を含むRust全体1,360件、通常C出力244比較と既存deferの別2比較が成功し、独立CLI33件も一致した。fresh native独立レビューは合格。[完了記録](verification/task-3.md)を参照。次はtask 4の診断回復・module・値の破棄の統合。
- task 4で不完全な関数の所有結果の取り消し、module診断、move値の破棄を統合した。契約72件・flow unit 12件を含むRust全体1,372件、通常C出力244比較と既存deferの別2比較、C99・O0の両profile実行が成功した。fresh native独立レビューは合格し、追加CLI18件とC99・O2の両profile実行も成功。[完了記録](verification/task-4.md)を参照。次はtask 5.1の完全なmove実行matrix。
- task 5.1で見つかったmove自己代入のClang警告をtask 4のC統合で補修した。契約74件・flow unit 13件を含むRust全体1,375件、非move生成C248比較、matrix896実行、値/trace変異検出が成功。host上限のため親nativeのmanualレビューとGemini補助レビューを使用した。[補修と設計補足の記録](verification/self-assignment-fix.md)を参照。task 5.1の8fileは変更せず保持し、別途完了レビューする。
- task 5.1は28ケース・21 scalar入口、16構成×両profileの896実行と値/trace負対照を完了した。元の8fileを保持し、補修commitと完全ログの同一性を照合した。host上限のため親nativeのmanualレビューを使用し、freshではない制約を[完了記録](verification/task-5.1.md)に残した。次はtask 5.2の利用例と全44 AC対応。

- task 5.2で利用文書と12例、全44 AC対応を追加した。受理16実行・拒否16検査、既存参照例2実行/2拒否、文書runnerの負対照2件が成功。コンパイラ/既存テスト502入力を保持し、契約74件とmatrix896実行の証拠を再利用した。host上限のため親が実装とmanualレビューを行い、独立ではない制約とGemini補助レビューを[完了記録](verification/task-5.2.md)へ残した。次はtask 6の全回帰と独立統合レビュー。

- task 6で標準14段（Rust1,375件）、開始版との生成244比較・E2E244比較/488実行、関連8系統343変換の同一性、fmt/clippyと全変更Rustの複雑度を確認した。全44 ACと独立統合レビューが合格し、ローカルFEATURE_GO。既存native childと親が自作scopeを除外して分担し、fresh contextではない制約は[完了記録](verification/task-6.md)と[全体検証](implementation-validation.md)に残した。正式承認・merge・releaseは保留。
