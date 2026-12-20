# c-internal-linkage 調査記録

## 調査の範囲

既存の到達性と C 生成を変える拡張のため、軽量の調査（既存コードとの接続点の確認）を行った。外部ライブラリは使わない。2026-12-21 に、`5622b70`（ソースは比較基準 `9808ecd` と同じ）を読み、`target/debug/cytlusc.exe` で生成 C を確かめた。

## 主な発見

### 保持集合

- `src/reachability.rs:141-149` は、literal の本体・具体化・import・impl・汎用の struct や enum がない入力で `KeepSet::All` を返す。`with_required_selection`（129-137）は callable や impl があれば `All` を `compute` に上げる。
- 関数の起点は 154-162 で、「具体化でも impl のメソッドでもなく、root module にあるか `#[export]` を持つ」定義済み関数。root の外部関数（163-167）と root の型引数のない struct・enum（226-243）は別に起点になる。
- 保持集合は意味解析の後に計算される（`src/lib.rs:182-202`）。意味解析の診断は保持集合に依存しない。保持集合に依存する診断は `plan_limits_names`（`src/entry_point.rs:111-204`）だけで、診断は位置で並べ替えられる（154行目）。
- `KeepSet::All` を本番で作るのは `lib.rs:198-202` と、`CodeGenerator::new`・`with_profile` の既定値（`codegen.rs:515`）だけ。ほかは試験。

### リンケージ

- 定義済み関数のリンケージは `format_signature_with_type`（`codegen.rs:1163-1171`）の1か所で決まり、`is_instance || is_impl || is_entry_body || checked_shift` のときだけ `static` を付ける。外部関数の prototype（911行目、`extern` を前置）と export header（`export_header.rs:74`）も同じ関数を通る。
- callback の入口（`codegen/c_callbacks.rs:50`）と外部呼び出しの thunk（`codegen/extern_calls.rs:210`）は別の経路で、すでに `static`。無名関数も `static`。
- hosted の `main` は `cytlus_entry_body` に改名されて `static` になり、C の `int main(void)` が別に出る。freestanding の `main` は特別扱いがなく、普通の root の関数として外部リンケージで出る。`main` の判定は `entry_point.rs:58-63` にある（非 root と `#[export]` の `main` は意味解析が拒否する。`semantic.rs:389-401`）。

### 名前

- `cytlus_temp\d+`・`cytlus_param(_N)` は保持集合によらず全関数で採番する（`cnames.rs:823-834`）。関数を出力から除いても、残る関数の名前は比較基準と変わらない。
- slice の型名（`cnames.rs:836-847`）と無名関数・callable の名前（`cnames/closures.rs:46,93`）は保持する関数だけで採番するため、除いた関数が先にあると番号が詰まる。
- `remap_conditional_header_names`（`cnames.rs:1041-1078`）は全宣言を対象に改名する。ただし io の書き込みを使うかどうか（`writer`）は保持集合で決まるので、それを使う関数を除くと改名がなくなり得る。

### 試験と比較基準

- `tests/snapshot/expected/*.c`（136件）のほぼすべてに、外部リンケージの定義済み関数がある。
- `tests/reachability.rs:297-383` は `tests/reachability/baseline/*.c`（`9077957` の出力、30件）と単位ごとに一致を比べる。
- Rust の試験で、`static` のない prototype や「使わない root の関数が残る」ことを確かめている箇所が、`tests/*.rs` に約30ファイル、`src/**` に約13ファイルある（例: `tests/c_export_functions.rs:692-726`、`src/codegen/c_callbacks.rs:85-93`）。
- 試験用の C ファイルが export していない関数を名前で呼ぶもの（設計レビューで確定）: `tests/e2e/cases/export_names.c:17`、`tests/float/{numeric,literals}` のハーネス（runner が生成 C に連結する）、`tests/float/stop_harness.c`（マクロ `##` で名前を組み立てる）、`tests/evaluation_order/order_harness.c`（`run_order.ps1` は `static` のない定義を正規表現で探す）、`tests/readonly_array_slices/harness.c`、`tests/references/harness.c`、`tests/arithmetic_bounds/matrix/float_values_driver.c`、`tests/generic_functions/codegen_order_driver.c`、`tests/compound_assignment/observed_cleanup.c`。`tests/array_value/stack_reference.c` は独立の参照実装で対象外。名前の検索では連結・マクロ・動的な組み立てを見落とすため、変更後に全実行試験を走らせて確かめる。
- `char-type` の互換比較（`tests/char_type/compat.py`）は、1,174入力×2 profile の終了コード・stdout の SHA-256・stderr を凍結した一覧と比べる。生成 C は全文を持たない。入力の `.cyt` は `79a00d5` の SHA-256 で固定しているため、入力ファイルを直すと照合が崩れる。
- `tests/e2e/run_e2e.ps1` はすでに `-Werror=unused-function` を含む警告を誤りとして build し、`<case>.c` があれば一緒にリンクする（194-217）。`tests/e2e/compare_baseline.ps1` は2つの `cytlusc` の終了コードと stdout を2構成で比べる。

## 設計判断

| 判断 | 採用 | 理由 |
|---|---|---|
| 公開の `main` の判定 | `ValidatedProgram::is_public_main` を足し、`plan_entry_point` もこれを使う | 到達性・C 生成・入口の計画が同じ述語を使い、判定がずれない |
| 関数の保持の起点 | `#[export]` と公開の `main` だけ。`KeepSet::All` は、関数を新しい起点で選び関数以外の宣言を全部残す印に置き換え、`with_required_selection` を削除 | 「全部を残す」経路が関数に残ると、`import` のない入力でだけ使わない `static` 関数が出る。関数以外まで `Selected` にすると、使わない不透明な型の前方宣言が消え、保持が変わらない入力の出力が変わる（Astra の確認） |
| リンケージ | `format_signature_with_type` の条件を「外部関数・`#[export]`・hosted 以外の公開の `main` だけ外部、それ以外の定義済み関数は `static`」に置き換える | 既存の `static` の4条件を包含し、1か所で決まる |
| 保持集合に依存する名前 | 採番を変えない | 比較基準と全入力で同じ綴りにするには旧版の保持集合を二重に持つ必要があり、要件 3.4–3.5 で変化を許した |
| 互換比較 | `9808ecd` の生成 C・header・stderr の全文を一度だけ凍結し、新しい `tests/c_internal_linkage/compat.py` で比べる | 生成 C のハッシュでは差分の中身を検査できない。全文は gzip で約1 MB |
| 保持が変わる入力の判定 | 比較基準のコンパイラに到達性の事実を書き出すパッチを当て、その辺を新しい起点からたどって全入力の期待する保持を凍結時に求める。分岐もこの期待で決める | 新しいコンパイラの保持集合を使わない独立の判定にする。出力から分岐を決めると、使わない関数を全部残す実装が通る（Astra の指摘）。C の文面から呼び出し関係を作る案は、局所変数の有効範囲まで解決する必要があり、正しい入力を誤判定する例が見つかったため捨てた（設計の再レビュー） |
| 生成名の対応 | 正規化した定義の本文で対応させ、生成物の出力順は比べない | callable は保持する関数からの初回登録順に番号が付くので、関数を除くと正しく入れ替わる。順序で対応させるとこれを拒否する（Astra の例） |

## 単純化

- `KeepSet::All` の変種を削除する。本番で作られなくなり、残すと試験だけが別の経路を通る。
- 名前の採番・条件付きの改名・`plan_limits_names` は変えない。保持集合を受け取る既存の処理が、新しい保持集合にそのまま従う。
- 互換比較は `char-type` の道具を拡張せず、別のツールにする。比べるもの（C の全文と単位ごとの正規化）が違い、`char-type` の凍結記録は変えない。

## 危険と対策

| 危険 | 対策 |
|---|---|
| 試験用の C ファイルが非公開関数を呼んでいてリンクに失敗する | タスクの最初に全件をリンクして洗い出し、`#[export]` を付けるか、型の制約に収まる `#[export]` 関数で包む |
| 生成名の正規化が甘く、残った関数の本体の変化を見逃す | 正規化は初出順の対応表で一貫して置き換え、改ざんした比較基準で検出できることを自己試験で確かめる |
| 比較基準を作り直して基準が動く | 凍結は1回だけにし、一覧に作成元の版と `cytlusc` のハッシュを記録する。`char-type` の一覧の C のハッシュと照合する |
