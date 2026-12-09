# move型の受入基準と検証の対応

[要件](requirements.md)の44 ACを、実際に検査する契約テスト・実行ケース・文書へ対応付ける。対象はtask 6の最終検証版`7d881ac2b042f58bde8e31f7fd2f5cf8df4f1212`。自己代入補修、実行matrix、利用文書を含む。

「確認済み」は各行に記した範囲の検証結果を指す。[全体検証](implementation-validation.md)で44 ACを確認し、技術的GOとした。正式承認とは区別する。`human_reviewed=false`、正式承認は保留、merge/releaseは未許可。

## 証拠の読み方

- 静的契約は[tests/move_types.rs](../../../tests/move_types.rs)。[補修記録](verification/self-assignment-fix.md)の契約74件・flow unit 13件を含むRust全体1,375件の成功ログを再利用する。task 6の標準14段でも同じ1,375件が成功し、コンパイラと既存テストの入力hashが一致する。
- 単独違反のhelperは[semantic_rejection](../../../tests/move_types.rs#L388)と[flow_rejection](../../../tests/move_types.rs#L406)。コンパイル失敗、診断1件、完全なmessage、source spanを検査する。回復テストは独立した後続宣言と別の誤りも検査する。APIの失敗時にはCを返さず、文書のCLI拒否例でもstdoutが空であることを確認する。
- 実行ケース名は[CSV](../../../tests/moves/cases.csv)と[観測内容](../../../tests/moves/README.md)を参照。[task 5.1の証拠](verification/task-5.1.md)は28ケース×32構成の896実行。生成Cの戻り値・trace・stderr・停止markerを固定した期待値と照合する。表の`—`は静的な拒否または文書要件で、無効なprogramを実行していないことを示す。
- 利用例は[言語仕様のmove型](../../../docs/LANGUAGE_SPEC.md#move型)から[docs.py](../../../tests/moves/docs.py)が抽出する。4受理例を両profile・GCC/Clangで16回実行し、8拒否例を両profileで検査する。例の名前はHTML commentの`move-example`に対応する。
- task 5.2の実行・文書確認・レビューの詳細は[完了記録](verification/task-5.2.md)へ保存する。入力hashが一致する既存証拠を再利用し、[task 6](verification/task-6.md)で最終回帰と独立統合レビューを完了した。

## 要件1: 宣言と分類

| AC | 静的契約で確認する内容 | 実行・文書 | 状態 |
|---|---|---|---|
| 1.1 | [空・公開・field付きstruct](../../../tests/move_types.rs#L36)、[属性順](../../../tests/move_types.rs#L51)を受理 | `empty_owner`、文書`ownership` | 確認済み |
| 1.2 | [両宣言順での推移的伝播](../../../tests/move_types.rs#L1441)、[moduleをまたぐ分類](../../../tests/move_types.rs#L1529) | `module_implicit`、文書`implicit-error` | 確認済み |
| 1.3 | [数値・bool・str・配列・通常structのコピーとC表現](../../../tests/move_types.rs#L1551)、[copy自己代入と同名move local](../../../tests/move_types.rs#L1848) | `copy_stays_copy`、文書`ownership` | 確認済み。全既存programの回帰は6.4 |
| 1.4 | [不正引数](../../../tests/move_types.rs#L73)、[重複](../../../tests/move_types.rs#L94)、[不正位置](../../../tests/move_types.rs#L115)、[対象なし](../../../tests/move_types.rs#L177)、[構文回復](../../../tests/move_types.rs#L241)、[通常識別子move](../../../tests/move_types.rs#L346) | 文書`attribute-error` | 確認済み |
| 1.5 | [全宣言位置の配列](../../../tests/move_types.rs#L1382)、[入れ子の診断位置・件数](../../../tests/move_types.rs#L1407)、[repr(C)内の重複抑止](../../../tests/move_types.rs#L1416) | 保証の範囲に明記 | 確認済み |
| 1.6 | [明示moveと含有moveのrepr(C)拒否](../../../tests/move_types.rs#L1465) | 保証の範囲に明記 | 確認済み |

## 要件2: 移動と再初期化

| AC | 静的契約で確認する内容 | 実行・文書 | 状態 |
|---|---|---|---|
| 2.1 | [各消費位置の次の使用を拒否](../../../tests/move_types.rs#L424)、[不変値の移動と戻り値を受理](../../../tests/move_types.rs#L467) | `transfer_zero`、`transfer_negative`、`recursive`、文書`return-error` | 確認済み |
| 2.2 | [literal・関数の戻り値を受理](../../../tests/move_types.rs#L467)、[fieldと引数の順序](../../../tests/move_types.rs#L451) | `literal_order`、`argument_order` | 確認済み |
| 2.3 | [移動後の値](../../../tests/move_types.rs#L424)、[copy field読書き・借用](../../../tests/move_types.rs#L522)を拒否 | 文書`implicit-error`、`return-error` | 確認済み |
| 2.4 | [全体代入・自己代入・移動後の自己代入拒否](../../../tests/move_types.rs#L467)、[分岐後の再初期化](../../../tests/move_types.rs#L889)、[厳密Clang警告での自己代入](../../../tests/move_types.rs#L1737) | `transfer_zero`、`transfer_negative`、`while_twice`、文書`ownership` | 確認済み |
| 2.5 | [不変localと値仮引数への再代入を拒否](../../../tests/move_types.rs#L540) | 文書`immutable-error` | 確認済み |
| 2.6 | [上書き・未消費localを受理](../../../tests/move_types.rs#L467)、[破棄式のC99実行と副作用](../../../tests/move_types.rs#L1607) | `discard_no_cleanup`、`defer_whole_reinit`。自動解放・漏れ検査なしと明記 | 確認済み |
| 2.7 | [二重移動・移動後field参照を左から右に拒否](../../../tests/move_types.rs#L451)、[移動前field参照を受理](../../../tests/move_types.rs#L467)、[添字評価による消費](../../../tests/move_types.rs#L568) | `literal_order`、`argument_order`、`borrow_nested` | 確認済み |

## 要件3: 部分値と参照

| AC | 静的契約で確認する内容 | 実行・文書 | 状態 |
|---|---|---|---|
| 3.1 | [local・値/参照仮引数・一時値からの部分moveを拒否](../../../tests/move_types.rs#L494) | — | 確認済み |
| 3.2 | [copy fieldを読んだ後の消費を受理](../../../tests/move_types.rs#L467)、[参照からのfield読出し](../../../tests/move_types.rs#L1159) | `borrow_nested`、文書`borrowing` | 確認済み |
| 3.3 | [可変localでの更新](../../../tests/move_types.rs#L467)、[&mutでの更新](../../../tests/move_types.rs#L1159)、[右辺/添字でrootを消費した書込みの拒否](../../../tests/move_types.rs#L522)・[添字詳細](../../../tests/move_types.rs#L568) | `borrow_nested`、文書`borrowing` | 確認済み |
| 3.4 | [move field置換の拒否](../../../tests/move_types.rs#L494)、[値仮引数の不変性](../../../tests/move_types.rs#L540)、[参照越しの置換](../../../tests/move_types.rs#L1199) | — | 確認済み |
| 3.5 | [借用・再借用の後も消費できること](../../../tests/move_types.rs#L1159)、[別rootと完了済み内側借用](../../../tests/move_types.rs#L1269) | `borrow_nested`、文書`borrowing` | 確認済み |
| 3.6 | [参照越しの全体移動・置換拒否](../../../tests/move_types.rs#L1178)、[copy fieldと権限を弱める再借用](../../../tests/move_types.rs#L1159) | 文書`reference-error`、`borrowing` | 確認済み |
| 3.7 | [共有/可変参照と消費の両順序](../../../tests/move_types.rs#L1213)、[fieldとroot](../../../tests/move_types.rs#L1238)、[短絡内](../../../tests/move_types.rs#L1252)、[完了済み可変借用の既存制限](../../../tests/move_types.rs#L1286) | `borrow_nested`。同call競合と完全式制限を文書化 | 確認済み |

## 要件4: 制御フロー

| AC | 静的契約で確認する内容 | 実行・文書 | 状態 |
|---|---|---|---|
| 4.1 | [if合流とelse省略](../../../tests/move_types.rs#L875)、[分岐別再初期化](../../../tests/move_types.rs#L889)、[return経路の除外](../../../tests/move_types.rs#L912) | `branch_taken`、`branch_not_taken`、`return_taken`、`return_fallthrough`、文書`branch-error` | 確認済み |
| 4.2 | [短絡両経路の合流と左辺の消費](../../../tests/move_types.rs#L1305)、[分岐内の短絡](../../../tests/move_types.rs#L926) | `and_taken`、`and_skipped`、`or_taken`、`or_skipped` | 確認済み |
| 4.3 | [二回目の使用拒否](../../../tests/move_types.rs#L942)、[再初期化・return・反復local受理](../../../tests/move_types.rs#L969)、[更新での消費と診断重複防止](../../../tests/move_types.rs#L1019) | `while_twice`、`for_defer`、文書`loop-error` | 確認済み |
| 4.4 | [ゼロ回終了](../../../tests/move_types.rs#L942)、[条件・本体・更新の順序](../../../tests/move_types.rs#L986)、[条件の消費を出口へ反映](../../../tests/move_types.rs#L1042)、[forのscope](../../../tests/move_types.rs#L1057) | `while_zero`、`while_twice`、`for_defer`、文書`control` | 確認済み |
| 4.5 | [literal分岐と相関を推測しない合流](../../../tests/move_types.rs#L875)、[literal短絡](../../../tests/move_types.rs#L1305)、[true/省略条件loopの出口](../../../tests/move_types.rs#L1082) | 文書「分岐とループ」。外部非復帰の実行は`external_stop_no_defer` | 確認済み |
| 4.6 | [return経路の除外](../../../tests/move_types.rs#L912)、[無限loop後の到達性](../../../tests/move_types.rs#L1082)、[到達不能文の名前・型・return検査](../../../tests/move_types.rs#L1103) | `return_taken`、`return_fallthrough` | 確認済み |
| 4.7 | [反復localとscope](../../../tests/move_types.rs#L969)、[defer内local/shadowing](../../../tests/move_types.rs#L699)、[既存shadowing制限](../../../tests/move_types.rs#L811)、[同名copy/move識別](../../../tests/move_types.rs#L1848) | `defer_local_shadow` | 確認済み |

## 要件5: defer

| AC | 静的契約で確認する内容 | 実行・文書 | 状態 |
|---|---|---|---|
| 5.1 | [値・参照・copy fieldのcapture保護](../../../tests/move_types.rs#L635)、[defer内localは除外](../../../tests/move_types.rs#L699)、[添字・一時値内のcapture](../../../tests/move_types.rs#L852) | 文書`defer-error` | 確認済み |
| 5.2 | [登録時の利用可能性と二重診断防止](../../../tests/move_types.rs#L682)、[内部localの初期化・消費](../../../tests/move_types.rs#L699) | `defer_local_shadow` | 確認済み |
| 5.3 | [逆順実行と保護の維持](../../../tests/move_types.rs#L659)、[loop本体終了時のframe実行](../../../tests/move_types.rs#L769)、[到達不能時のdefer非実行](../../../tests/move_types.rs#L793) | `return_before_defer`、`for_defer`、文書`deferred` | 確認済み |
| 5.4 | [defer消費の外側への反映・分岐間の分離](../../../tests/move_types.rs#L749) | `for_defer`、文書`deferred` | 確認済み |
| 5.5 | [読むdeferが先なら受理、逆順・二重消費は拒否](../../../tests/move_types.rs#L659) | `defer_late_value` | 確認済み |
| 5.6 | [保護中の全体再代入とcopy field更新](../../../tests/move_types.rs#L736)、[代入左辺と右辺のcapture区別](../../../tests/move_types.rs#L719) | `defer_late_value`、`defer_whole_reinit`、文書`deferred` | 確認済み |
| 5.7 | [defer内return/deferとshadowingの既存制限](../../../tests/move_types.rs#L811) | `trap_no_defer`、`trap_normal_return`、`external_stop_no_defer` | 確認済み。既存deferの再照合も7.5で完了 |

## 要件6: 出力・module・互換性

| AC | 静的契約で確認する内容 | 実行・文書 | 状態 |
|---|---|---|---|
| 6.1 | [属性有無で通常structのC表現が同一](../../../tests/move_types.rs#L1551)、[破棄のC99実行](../../../tests/move_types.rs#L1607)、[自己代入のC99実行](../../../tests/move_types.rs#L1737)。所有状態は意味解析で保持し、codegenには破棄・自己代入の式位置だけを渡す（[設計補足](verification/self-assignment-fix.md)） | 全28ケース×32構成、特に`discard_no_cleanup`。自動破棄・heap・実行時所有flagなし | 確認済み |
| 6.2 | [module間の分類とsource位置](../../../tests/move_types.rs#L1529)、[必要なprivate callee保持・未使用関数除外・両moduleの診断](../../../tests/move_types.rs#L1686)、[属性と可視性のロード](../../../tests/move_types.rs#L362) | `module_implicit` | 確認済み。既存moduleの再照合も7.5で完了 |
| 6.3 | [extern/exportの引数・戻り値](../../../tests/move_types.rs#L1481)、[C境界のmove配列](../../../tests/move_types.rs#L1512)で専用診断1件 | — | 確認済み |
| 6.4 | [通常識別子move](../../../tests/move_types.rs#L346)、[通常copyのC表現](../../../tests/move_types.rs#L1551)、[copy自己代入の出力維持](../../../tests/move_types.rs#L1848)。補修時に非move生成C248比較成功 | `copy_stays_copy`。開始版`79d745a`との生成244比較、E2E244比較/488実行、関連343変換の終了値・診断を照合 | 確認済み。[最終互換性検証](implementation-validation.md#開始版との互換性) |
| 6.5 | 上記拒否helper、[後続宣言への回復](../../../tests/move_types.rs#L241)、[独立所有診断](../../../tests/move_types.rs#L587)、[参照競合の抑止範囲](../../../tests/move_types.rs#L1336)・[root/call別の重複抑止](../../../tests/move_types.rs#L1355)、[module位置](../../../tests/move_types.rs#L1686)、[無効globalの回復](../../../tests/move_types.rs#L1869) | 文書8拒否例×両profileでexit1・診断1件・行/列・C不出力を確認 | 確認済み |

## 要件7: 利用と検証

| AC | 対応する検証 | 実行・文書 | 状態 |
|---|---|---|---|
| 7.1 | [文書抽出runner](../../../tests/moves/docs.py)の12例。属性・伝播・値渡し・戻り値・再初期化・参照・分岐・loop・deferの受理/拒否 | `ownership`、`borrowing`、`control`、`deferred`と8拒否例。受理16実行・拒否16検査 | 確認済み |
| 7.2 | [保証の範囲](../../../docs/LANGUAGE_SPEC.md#保証の範囲と例の実行)に自動解放/漏れ検査なし、copy handle/Cの保証外、配列・部分move・field/参照全体の置換・C境界の制限を明記 | 拒否契約は1.5、1.6、3.1、3.4、3.6、6.3、解放なしは2.6 | 確認済み |
| 7.3 | 本表44 AC。要件1〜6の受理/拒否と診断helperを対応付け、module・shadowing・短絡・loop/defer・defer内localを上記契約で検査 | 再帰は`recursive`、moduleは`module_implicit`、loop/deferは`for_defer`、内部localは`defer_local_shadow` | 確認済み。最終証拠照合もtask 6で完了 |
| 7.4 | [matrix runnerと固定oracle](../../../tests/moves/README.md)、[task 5.1記録](verification/task-5.1.md) | 16構成×hosted/freestanding、896実行。全command・hash・stdout/stderr・exit、値/trace負対照を保存 | 確認済み |
| 7.5 | [task 6](tasks.md)の標準14段・関連回帰証拠照合・全E2E比較・fmt/clippy・Rust複雑度・独立統合レビュー | 標準14段成功、関連8系統343変換一致、全E2E一致、fmt/clippy/cccc成功、独立レビュー合格 | 確認済み。[全体検証](implementation-validation.md)でFEATURE_GO |

## 判定の範囲

task 6で開始版との比較、標準検証と関連証拠の同一性確認、独立統合レビューを完了した。技術的GOはWindowsの記録された環境と本specの範囲に対する判定である。正式承認は委任された仮決定とは分けて保留する。
