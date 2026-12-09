# Research Log: c-interop-acceptance

## Summary

- 分類: 新しいテスト基盤（既存のE2E・標準検証・CIへの統合を含む）。light discovery。
- 調査範囲: `tests/e2e/run_e2e.ps1`、`tests/run_compact.ps1`、`.github/workflows/ci.yml`、`tests/test_support/{CapturedCommand,MsvcEnvironment}.psm1`、外部Cを別の翻訳単位でリンクする既存テスト（`tests/extern_scalar_references/`、`tests/extern_repr_c_references/`、`tests/c_export/`、E2Eの `.c` サイドカー）、`src/semantic.rs` のC境界の型検査、生成Cの実出力。

## Investigations

### 既存のE2Eの判定

- ケースは `tests/e2e/cases/*.cyt` の先頭行 `// expect: N` か `// expect: trap` で、終了コードだけを照合する（`run_e2e.ps1:147-165`、`:252-288`）。標準出力は照合しない。
- 同名の `.c` があれば、生成Cと同じコンパイラ引数で別の翻訳単位としてリンクする（`run_e2e.ps1:206-217`）。複数の `.c` やinclude pathの仕組みはない。
- MSVCは x64・C11・`/Od` の1構成だけを受け付け（`run_e2e.ps1:41-44`）、環境は `Initialize-MsvcEnvironment` が読み込む。警告は出力をgrepして失敗にする（`run_e2e.ps1:229-241`）。

### 標準検証の集計の契約

- `Case` の段は `合計: N  PASS: n  FAIL: n  SKIP: n` の1行を要求し、SKIPが1件以上、合計が0、合計の不一致、2行以上のいずれかで段を失敗にする（`run_compact.ps1:138-139`、`:175-177`、`:242-244`）。
- MSVCがない環境では、段に `NotRunReason` を付けて未実行と表示する（`run_compact.ps1:380-389`、`:549-553`）。
- 既存の「期待する失敗」の表示（`EXPECTED FAIL` など）は負の対照で、保留の仕組みはない。

### C境界の現状

- `validate_abi_type`（`semantic.rs:3003-3047`）が許すのは固定幅整数、`bool`、`#[repr(C)]` struct（値）、戻り値の `Unit`。参照は外部C関数の引数だけ（`semantic.rs:2435-2447`）。
- `#[export] fn f(a: i32) -> i32` は、生成Cで非staticの `i32 f(i32 a);`（`i32` は `int32_t` のtypedef）になり、C名は改名されない。手書きの宣言は `int32_t f(int32_t a);` で合う。
- 生成Cは、Cytlusに `fn main()` または `fn main() -> i32` があるときだけ hosted の `int main(void)` を出す。

### CI

- Ubuntuの `test` ジョブは gcc-14・clang-18 で E2E を C99〜C23 × O0/O2 の16構成で回し、`target/test-logs/` を常にartifactにする（`ci.yml:299-329`、`:346-376`）。C23対応はジョブの冒頭で確かめる（`ci.yml:135-140`）。
- Windowsの `msvc-e2e` ジョブは失敗時のartifactを残さない（`ci.yml:22-29`）。

## Design Decisions

### 新しいランナーを作る（build vs adopt）

既存のE2Eランナーは終了コードしか照合せず、保留の概念も、複数の翻訳単位やinclude pathもない。拡張すると既存の全ケースの契約に触れるため、C連携の合格条件専用のランナーをPowerShellで作る。コマンドの実行とlogは `Invoke-CapturedCommand`、MSVCは `Initialize-MsvcEnvironment` と `Get-MsvcC11Arguments` を再利用する。PowerShellにすることで、Git Bashの `python` のstubの問題も避けられる。

### 保留は集計行に載せず、別行で示す

集計行の契約を変えずに要件4.7を満たすため、判定の単位（シナリオ×構成）ごとに次のように数える。

- PASS: 必須のシナリオの成功、保留のシナリオがまだ成功しないことの確認
- FAIL: 必須のシナリオの失敗、保留のシナリオの成功、判定できない状態

保留の件数と判定できない状態の件数は、集計行の前の別行に出す。最初は必須のシナリオが少ないが、保留の確認がPASSに入るので合計が0にならない。

### 公開関数を呼ぶライブラリの部分を別の翻訳単位にする

合格用Cライブラリの中からCytlusの公開関数を呼ぶ関数を本体と同じ翻訳単位に置くと、公開関数を定義しないシナリオがリンクできなくなる。公開関数を呼ぶ部分を別の翻訳単位に分け、それを使うシナリオだけがリンクする。宣言はinclude pathで差し替える同名のヘッダーから得るので、手書きの宣言から生成したヘッダーへの切り替えは、include pathの差し替えだけで済む。

### 文書と記録の食い違いをランナーで検出する

要件7.2（必須への切り替えと同じ変更で文書を更新する）を人の注意に頼らないよう、ランナーが文書の表とシナリオの記録・完了の記録を突き合わせ、食い違いを判定できない状態として失敗にする。

### 物差しの宣言は現実のCの形のまま固定する（2026-12-06 利用者決定）

Codexのレビューで、`cia_divide` の `int *` 出力引数とコールバックの `int` を、今のCytlusの型（`int32_t`）にそろえる案が出た。利用者は、現実のCのAPIと同じ `int *` と `int` のまま固定すると決めた。代わりに、設計の「後続の仕様への求め」で、`c-scalar-types` と `c-callbacks` が満たすべきことを明記した。

### 実行基盤の異常は保留に数えない

最初の案は、変換・ビルド・起動の失敗を一律に保留の確認へ流していた。Codexのレビューで、起動エラーやlogの保存の失敗まで保留のPASSになり得ることと、全てのシナリオが変換で止まる初期状態ではライブラリ自体が一度もコンパイルされないことが分かった。起動エラーは判定できない状態とし、ライブラリは構成ごとに単独で事前にコンパイルする。

## Risks

- `export-headers` のヘッダー生成のコマンドはまだない。ランナーは仮のinterfaceで呼び、`export-headers` の設計で確定させる（Revalidation Triggers）。それまで、生成したヘッダーを使うシナリオはヘッダー生成の段階で失敗し、保留のまま留まる。
- 合格用Cライブラリは、`-pedantic-errors`、`-Werror=unused-function` などのE2Eの引数と、MSVCの `/W3 /WX` で警告なしにコンパイルできる必要がある。C99で書き、C23で予約語になった `bool` などを再定義しない。
