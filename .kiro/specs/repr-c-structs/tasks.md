# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。

- [x] 1. 属性・名前・型の契約
- [x] 1.1 トップレベルの属性列を解析する
  - `#[repr(C)] struct P { x: i32 }`の受理testが現行compilerで失敗するREDを保存してから、`parse_export_function`を属性列を読んでから対象で判定する入口へ置き換え、`StructDef.repr_c`を追加する。
  - designの判定順（重複は2つ目以降の各`#`に1件ずつ出して対象判定をしない、対象外は最初の対象外属性の`#` spanに1件、本体の解析が前進しなければ1token進める）と`repr`の引数の不正token位置を実装する。
  - `tests/c_export_functions.rs`の既存の構文・回復testが変更なしで成功し、新規`tests/repr_c_structs.rs`の構文test（引数の各不正形、3つ以上の重複、`#[repr(C)] struct 1 {}`が1件、`fn`・`extern`・EOF・nested位置、`#[export]`との2順序の混在、属性外の`repr`・`C`、未対応の属性名）が成功する。名前・型の意味検査は1.3・1.4に残す。
  - _Boundary: AttributeSyntax_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 7.3, 7.4_

- [x] 1.2 C標準headerのmacro名の表を作る
  - 新規`src/cmacros.rs`に、C99（N1256）・C11（N1570）・C17（N2310）・C23（N3220）の標準headerがobject-like macroとして定義する名前の完全一致表と、future library directions（C99 7.26、C11/C17 7.31、C23 7.33）がheaderのmacroとして予約する接頭辞の表を置き、`is_standard_macro_name`を提供する。`src/lib.rs`に`mod cmacros;`を追加する。
  - 各行に節番号・header・正例・負例を持たせ、全行の正例が一致し負例が一致しないunit testを置く。一次資料の節番号で追跡し、二次資料だけで行を決めない。function-like macroは含めない。
  - `EDOM`・`I`・`INT_MAX`・`errno`・`EINVAL`・`SIGFOO`・`LC_FOO`がtrue、`log`・`x`・`point`がfalseになるunit testが`cargo test`で成功する。1.3で参照されるまでの未使用警告は、理由を書いた一時的な`#[cfg_attr(not(test), allow(dead_code))]`で抑え、1.3で外す。
  - _Boundary: CMacros_
  - _Requirements: 3.2, 3.3_

- [x] 1.3 repr(C) structの名前とfield型を検証する
  - `RawGlobalIndex`にrepr(C)の列を持たせ、designのReprContractどおりにstruct名・field名の規則（`main`は同名の別宣言がない場合だけ、31文字衝突は改名対象でない関数・extern・structと同一でない名前だけ、field名は`classify_rejected`を重ねない）とfield型・空structの検査を実装し、1.2の一時的な`allow`を外す。
  - 意味検査のRED→GREENを保存する。全scalar field、入れ子、対象外のfield型、`Unit` fieldの既存診断、空struct、自己包含・循環、31/32文字境界、非ASCII、予約名、改名対象、標準macro名と予約接頭辞、function-like macro名の受理、`main`と`fn main`の2順序、宣言順を逆にした31文字衝突、通常structの改名と`==`の拒否が変わらないことを`tests/repr_c_structs.rs`で確認する。
  - 改名で`cytlus_FILE`になる通常struct `FILE`と、字面が`cytlus_FILE`のrepr(C) structが共存しても、repr(C)側が字面のまま残り、通常struct側が別名へ割り当てられることを確認する。
  - 生成Cのtag・typedef・member名が字面のまま宣言順に並ぶtestが成功し、`cargo clippy --all-targets -- -D warnings`が成功する。
  - _Boundary: ReprContract, ContractTests_
  - _Depends: 1.1, 1.2_
  - _Requirements: 2.1, 2.2, 2.3, 2.4, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 5.1, 5.2, 5.4, 7.3_

- [x] 1.4 ABI型にrepr(C) structを加える
  - `validate_abi_type`がrepr(C) structを受理し、通常structには`#[repr(C)]`が必要であることを示す診断、その他の対象外の型には新しい文言の診断を、従来と同じ位置・件数で出す。
  - extern prototypeと公開関数がrepr(C) structを値で受け渡すCを出力し、通常structとその他の型の拒否を確認するtestが`tests/repr_c_structs.rs`で成功する。
  - 既存の`tests/extern_c_functions.rs`・`tests/c_export_functions.rs`が成功する。失敗した場合だけ、このtaskで期待値の文言を新しい文言へ更新する。
  - _Boundary: ReprContract, ContractTests_
  - _Depends: 1.3_
  - _Requirements: 4.1, 4.2, 4.3, 4.4, 5.3, 7.3, 7.4_

- [x] 2. Cとの往復と統合検証
- [x] 2.1 別TUのCとの往復caseを追加する
  - `tests/e2e/cases/repr_c_*.cyt`（Cytlusの`main`なし、`// expect: 0`）と同名`.c`（C `main`・同じtagの手書き定義・prototype・外部C実装）で、8整数の端値とbool、paddingのあるlayout、8 byte以下・9–16 byte・16 byte超、入れ子、export/externの仮引数・戻り値、C→Cytlus→Cの往復、extern実引数の左から各1回の評価、受け取った値のコピーの独立性を観測する。
  - `run_snapshot.ps1`は期待ファイルがなければUTF8で自動作成して比較しないので、`tests/snapshot/expected/repr_c_*.c`を先にLFで作成・commitし、その状態でsnapshotが比較に成功することを確認する。
  - `run_e2e.ps1`のgcc/clang×O0/O2（c11）とsnapshotで全caseが成功する。
  - _Boundary: RoundTrip_
  - _Depends: 1.4_
  - _Requirements: 4.1, 4.2, 4.5, 4.6, 7.1_

- [x] 2.2 layout計測と16構成の実行入口を追加する
  - `tests/repr_c/layout.cyt`（extern呼び出しと`main`なし）と、生成Cを`#include`して別tagの`intN_t`・`bool`の写しと`sizeof`・各`offsetof`を比べる`tests/repr_c/layout.c`を追加する。
  - `tests/repr_c/run_matrix.ps1`がgcc/clang×C99/C11/C17/C23×O0/O2でlayout probeと`repr_c_*`の往復caseを（`run_e2e.ps1 -Std -Opt -Filter`経由で）実行し、c23では`-include tests/e2e/c23_reserved_name_probe.h`を付け、往復caseも自分で変換して生成Cのhashを記録し、完全command・両stream・終了コード・compiler versionを`target/test-logs/repr-c/<run-id>/`へ保存する。
  - 全16構成でlayout probeと全往復caseが成功する。写しのfield順を一時的に入れ替えるとprobeが非0になることを確かめ、その記録を`target/test-logs/repr-c/<run-id>/negative-control/`へ保存する。
  - _Boundary: LayoutAndMatrix_
  - _Depends: 2.1_
  - _Requirements: 7.1, 7.2, 7.5_

- [x] 2.3 利用手順と利用前提を文書化する
  - `docs/LANGUAGE_SPEC.md`の構造体の節へ`#[repr(C)]`を加え、外部C関数とCからCytlus関数を呼ぶ節のABI型の表と「structは未対応」の記述を更新する。`README.md`・`README.ja.md`、`.kiro/steering/product.md`・`.kiro/steering/tech.md`（`#[repr(C)]`の未実装表記）・`.kiro/steering/roadmap.md`（Phase 3）の実装範囲を同期する。
  - Cytlusのstruct定義と対応するCの定義・prototype、export/externでの値渡し、C `main`とcompile/link/run commandの例を載せ、その例を実際に実行して成功させる。
  - 利用前提（同じtag名・member名・順序・対応するC型、同じtarget ABI、互換prototype、`bool` memberへの0・1以外の格納を含む未定義動作の回避）と対象外を明記し、参照先と用語がrequirements/designと一致する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 1.4_
  - _Requirements: 6.1, 6.2, 6.3_

- [x] 2.4 全体回帰と統合検証を完了する（統合task）
  - 1担当が`pwsh -NoProfile -File tests/run_compact.ps1`の14段と`tests/repr_c/run_matrix.ps1`の16構成を直列実行し、fmt/clippyと変更Rustファイルの`cccc`を確認する。
  - 全ACを実装・負例・実生成物の実行・利用文書へ対応付け、承認対象hash・各taskのレビュー・終了値・skip・失敗の有無を照合する。parser→semantic→生成C→別TU Cの契約と、既存のextern・export・名前安全化・評価順序への影響を統合レビューする。
  - 全必須検証の成功と、対象revisionと完全証拠を結んだ`implementation-validation.md`を成果とする。正式な利用者承認・merge・releaseは含めない。
  - _Boundary: AttributeSyntax, CMacros, ReprContract, ContractTests, RoundTrip, LayoutAndMatrix, UsageAndEvidence_
  - _Depends: 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 2.3_
  - _Requirements: 7.5_

## Implementation Notes

- 編集担当は1つなので並行の印は付けない。1.1と1.2は編集するファイルが重ならないので、どちらから着手してもよい。
- 標準の`run_compact.ps1`には新しい段を加えず、既存のE2E段が`repr_c_*`の往復caseを実行する。
