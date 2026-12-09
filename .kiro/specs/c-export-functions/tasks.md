# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。

- [x] 1. 公開指定の構文と契約
- [x] 1.1 通常関数の公開属性を解析する
  - 公開関数の受理testが実際に失敗するREDを保存してから、属性の位置・重複・不正対象・未知名と後続宣言への回復を通常関数の解析へ追加する。
  - 属性Spanと通常関数の本体を保持し、属性外のexportを識別子として保つ。未閉鎖本体に続く属性付き宣言への回復と前進保証を維持する。
  - 既存の未知文字2件testは、引き続き未知の2文字を使って同じ集約検査を維持する。
  - 有効な属性を持つASTを得られ、不正属性は要求位置の診断と後続宣言への回復、compile時のC不出力を確認するtestが成功する。公開ABIの意味検査は次のtaskに残す。
  - _Boundary: ExportSyntax_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 6.3_

- [x] 1.2 公開signatureと固定symbolを検証する
  - 公開型・main除外・固定名・31文字衝突を、通常関数とexternの既存signature/namespace検査へ追加し、同じ名前・型の条件を重複させない。
  - 8整数・bool・Unit・ゼロ引数を受理し、対象外型・mut/variadic・main・重複・予約名・非ASCII・31/32文字境界を正しい位置で拒否する。
  - 宣言順を逆にした通常名/externとの衝突と、短いprefixの非衝突を確認する。公開型の制限を本体のlocal型へ広げない。
  - 意味検査のRED→GREENを保存し、有効な公開契約だけがValidatedProgramへ進み、不正入力はC不出力となるtestが成功する。導入名の割当ては次のtaskに残す。
  - _Boundary: ExportContract_
  - _Requirements: 1.9, 2.1, 2.2, 2.3, 2.4, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 6.3_

- [x] 1.3 公開固定名と導入名の衝突を防ぐ
  - exportだけの入力でも固定外部名があるものとして扱い、既存の31文字内の割当てと完全名/有意prefixの占有を適用する。
  - 公開名を保持し、helper/temp/改名結果を固定名の有意範囲から避ける。通常関数名は切り詰めない。
  - 実生成Cの名前検査についてRED→GREENを保存し、exportだけ/extern併用/長い通常名との組合せで安全な割当てを確認する。属性もexternもない入力の割当ては従来どおりであることを確認する。
  - _Boundary: FixedNames_
  - _Requirements: 3.7, 4.6, 6.4_

- [x] 2. Cからの利用と統合検証
- [x] 2.1 公開関数を既存の本体・call・C生成へ統合する
  - 通常関数の型検査・戻り値・可変性・引数の期待型・shadowing・前方呼出し・直接/相互再帰を公開指定付き関数でも検証し、非ABI型のlocal利用を確認する。
  - 共通のsignature/body生成で8整数・bool・void・ゼロ引数を出力し、公開/未指定の双方を一律static化・削除しない。Cyan mainやC callerがなくてもC生成できることを確認する。
  - 既存corpusのsnapshot、Rust全件、fmt/clippyと変更Rustのccccを確認する。新しい統合testは実際のREDが必要な場合は保存し、既に正しい経路の接続確認はその直接検証を残す。
  - 公開関数と通常/externの型・call・名前の情報が同じ経路へ繋がり、属性なしの受理・診断・C出力を保った統合testが成功する状態を成果とする。
  - _Boundary: ContractTests, FunctionEmission_
  - _Depends: 1.1, 1.2, 1.3_
  - _Requirements: 2.5, 2.6, 4.1, 4.2, 4.3, 4.6, 4.7, 5.1, 5.2, 6.3, 6.4_

- [x] 2.2 別TUのC mainから実生成物を検証する
  - C側の互換prototypeから8整数の端値・bool・Unit明示/省略・ゼロ引数を呼び、C→公開Cyan→通常Cyan/外部Cの往復、Cyan内の前方/直接/相互再帰を観測する。
  - C側のcounter/oracleで各1回の評価順序・短絡・loop・再帰ごとの値保持を確認し、checked trapと外部C exitでは後続へ到達しないことを区別して確認する。
  - 通常corpus外の非復帰probeと有限復帰する対照を用意し、入口marker・実timeout・後続不達と対照の正常復帰を確認する。通常E2Eのtimeout失敗条件は変更しない。
  - 未改変の生成Cと別TUのC callerを全16構成でbuild/link/runし、対応snapshotが成功する。原本・生成物・binary hash、compiler version、完全command・両stream・終了値を保存する。
  - _Boundary: LinkExecution_
  - _Requirements: 2.5, 2.6, 3.1, 3.5, 3.6, 3.7, 4.2, 4.3, 4.4, 4.5, 4.7, 5.1, 6.1, 6.2, 6.4, 6.5_

- [x] 2.3 C組込みの利用手順と信頼境界を記録する
  - 8整数・bool・Unit・ゼロ引数の互換prototype、Cyan側mainなしの例、実際のC mainと生成・compile/link/run commandを利用文書へ追加し、その例を実行して成功を確認する。
  - 同じtarget ABI・C側の未定義動作の回避・Cyan本体が必要とするFP環境、未使用の通常関数の外部参照もlink依存になり得ることを示す。
  - 公開指定を未指定関数の非公開保証、header/DLL/module/reachability、新しいlibrary modeとして説明しない。READMEと関連steeringの実装範囲を同期し、正式承認と実装/検証の状態を区別する。
  - 文書の例が実生成物で動き、参照先・技術用語・境界がrequirements/designと一致する状態を成果とする。
  - _Boundary: UsageAndEvidence_
  - _Requirements: 5.3, 5.4, 5.5, 5.6_

- [x] 2.4 全体回帰と跨る契約の統合検証を完了する
  - 利用可能なRust/C/PowerShell環境を記録し、1担当が標準14段と既存評価順序の全16構成を直列実行する。feature固有の16構成は入力・設定・環境が一致する完全証拠を再利用し、変更や不足があった範囲だけ再実行する。
  - 全40のACを実装・負例・実生成物の実行・利用文書へ対応付け、承認対象hash、各taskの独立レビュー、終了値・skip・失敗の有無を照合する。
  - parser→semantic→CNames→生成C→別TU callerと専用probeの契約、既存extern・名前安全化・評価順序への影響を統合レビューする。未完了/阻害taskや境界逸脱を残さない。
  - 全必須検証の成功、対象revisionと完全証拠を結んだ記録、feature GOの根拠を成果とする。正式な利用者承認・merge・releaseはこの完了へ含めない。
  - _Boundary: ExportSyntax, ExportContract, FixedNames, FunctionEmission, ContractTests, LinkExecution, UsageAndEvidence_
  - _Depends: 1.1, 1.2, 1.3, 2.1, 2.2, 2.3_
  - _Requirements: 4.4, 4.5, 4.6, 4.7, 6.1, 6.2, 6.3, 6.4, 6.5_

## Implementation Notes

- 通常E2Eは既存の同名C sidecar機能を使う。意図的な非復帰fixtureは通常corpus外へ置く。
- 構文・公開契約・名前割当てを個別に検証してから2.1で統合する。2.4は証拠と隣接契約の統合task。共有する生成物・承認・検証があるため並行実装の印は付けない。
