# C の内部リンケージの設計

## 概要

[要件](requirements.md)に従い、`#[export]` 関数と公開の `main` 以外の定義済み関数を `static` で出力し、保持の起点から到達しない関数を root module のものも含めて生成 C から除く。変更の中心は3か所に限る。公開の `main` の判定（`src/validated.rs`）、関数の保持の起点（`src/reachability.rs`）、関数のリンケージ（`src/codegen.rs`）。名前の採番・条件付きの改名・条件付きの衝突の診断は、保持集合を受け取る既存の処理がそのまま新しい保持集合に従う。比較基準 `9808ecd` との差分は、生成 C の全文を凍結した新しい互換比較で確かめる。調査の詳細は[調査記録](research.md)に示す。

### Goals

- 別の C ファイルの同名の関数とリンクで衝突しない生成 C にする。
- 使わない関数を、`import` の有無や module によらず生成 C から除く。
- 比較基準との差分が要件 3.3–3.5 の範囲に収まることを、入力ごとに機械的に確かめる。

### Non-Goals

- struct・enum・外部関数の出力の選択規則、`#[export]` の名前と ABI、header の形式の変更。
- 名前の採番方法の変更。保持集合に依存する名前は、比較基準と同じ規則のまま新しい保持集合で決まる。
- 使わない関数への警告。

## Boundary Commitments

### This Spec Owns

- 公開関数の述語 `ValidatedProgram::is_public_main` と、`plan_entry_point` での利用。
- 関数の保持の起点を「`#[export]` 関数と公開の `main`」にすることと、`KeepSet::All` を「関数以外の宣言を全部残す」印に置き換えること。
- 定義済み関数のリンケージを決める1つの条件（`format_signature_with_type`）。
- 既存の試験・snapshot・比較基準・試験用 C ファイルを新しい規則に合わせること。
- 互換比較ツール `tests/c_internal_linkage/compat.py` と凍結した比較基準、リンクの試験、E2E の16構成の比較。
- `docs/LANGUAGE_SPEC.md`・README・steering の記述の更新。

### Out of Boundary

- struct・enum・外部関数・helper・型定義を選ぶ規則（`module-reachability` のまま）。
- C 名の割り当てと採番（`src/cnames.rs`・`src/cnames/closures.rs`）。保持集合を受け取る既存の動作を変えない。
- `plan_limits_names` の診断の規則。保持集合を受け取る既存の動作を変えない。
- 意味解析とその診断。保持集合の計算より前に終わる。
- `char-type` の凍結記録（`tests/char_type/compat/`）。書き換えない。

### Allowed Dependencies

- `ValidatedProgram` の既存の述語（`is_instance`・`is_impl`・`is_extern`）と、関数定義の `export`・`owner`・`module`。
- 生成 C 側の `is_entry_body`（`src/codegen/entry_point.rs:71`）。
- 試験は gcc・clang（Windows の MSYS2 と WSL Ubuntu の CI 名の compiler）と、Python 3 の標準ライブラリだけを使う。新しい外部ライブラリは使わない。

### Revalidation Triggers

- 関数を値として扱う構文（関数 pointer）を入れる場合は、値として使った関数を保持の起点または到達の辺に加え、リンケージの条件を見直す。
- 定義済み関数の prototype や定義を出力する新しい経路を作る場合は、`format_signature_with_type` を通すか、同じ条件でリンケージを決める。
- 保持集合に依存する新しい生成名の系統を作る場合は、`compat.py` の正規化に加える。
- 公開関数の定義（`main` の条件）を変える場合は、`is_public_main` の利用箇所（到達性・リンケージ・入口の計画）をすべて再検証する。
- 後続の仕様は、本仕様の完了時に保存する一覧（要件 6.10）を比較基準にする。

## Architecture

### 既存の構造との関係

コンパイラは意味解析 → 保持集合の計算 → 入口の計画 → C 名の割り当て → C 生成の順に進む。本仕様は保持集合の起点と、C 生成でのリンケージの1か所を変える。後段は保持集合を受け取って動くので、新しい保持集合に従って出力・名前・条件付きの診断が変わる。

```mermaid
flowchart LR
    S[意味解析<br/>全関数の診断] --> K[保持集合<br/>起点: export と公開の main]
    K --> E[入口の計画<br/>条件付きの衝突の診断]
    K --> N[C 名の割り当て]
    K --> G[C 生成<br/>非公開関数は static]
    E --> G
    N --> G
    V[is_public_main] --> K
    V --> E
    V --> G
```

### 技術スタック

Rust の既存のコンパイラと、試験の PowerShell・Python 3。新しい依存は加えない。

## File Structure Plan

### コンパイラ

| ファイル | 変更 | 責務 |
|---|---|---|
| `src/validated.rs` | 変更 | `is_public_main(id)` を足す。`is_instance`・`is_impl` の隣に置く |
| `src/entry_point.rs` | 変更 | `plan_entry_point` の `main` の判定を `is_public_main` に置き換える。試験の `KeepSet::All` を直す |
| `src/reachability.rs` | 変更 | 関数の起点の条件を変える。`KeepSet::All` を、関数は新しい起点で選び、関数以外の宣言は旧 `All` と同じく全部を残す形に置き換え、`with_required_selection` を削除する。古い注釈（349行目）と試験を直す |
| `src/lib.rs` | 変更 | 常に `KeepSet::compute` を使う（198-202） |
| `src/codegen.rs` | 変更 | リンケージの条件（1163-1171）を置き換える。`CodeGenerator::new`・`with_profile`（515）・`with_keep_set`（557）の `KeepSet::All` と `with_required_selection` を `KeepSet::compute` に直す |
| `src/cnames.rs` | 変更 | 試験用の `CNames::build`（365）の `KeepSet::All` を直す。採番は変えない |

### 試験と比較基準

| ファイル | 変更 | 責務 |
|---|---|---|
| `src/**` と `tests/*.rs` の試験 | 変更 | `static` のない prototype や、使わない root の関数が残ることを前提にした確認を新しい規則に直す |
| `tests/snapshot/expected/*.c` | 再生成 | `run_snapshot.ps1 -Update` で作り直し、差分を `compat.py` の結果と照合する |
| `tests/reachability.rs` | 変更 | 比較基準の単位に、非公開関数へ `static` を補ってから比べる。新しい出力にない関数は、ケースごとに期待する名前を列挙して確かめる |
| `tests/e2e/cases/export_names.{cyt,c}` | 変更 | C から呼ぶ `ordinary_visible` を `#[export]` にするか、`#[export]` 関数で包む。非公開関数が外から見えないことの確認に改める |
| `tests/float/{numeric,literals,stop}.cyt` と `run_{numeric,literals}.ps1`・`stop_harness.c` | 変更 | 公開関数がなく全関数が除かれるため、C から呼ぶ関数を `#[export]` にする（`stop_harness.c` はマクロ `##` で名前を組み立てる）。`stop.cyt` の未使用の `abort`・`exit` の意図を確かめ、停止試験の計装と負例が働き続けることを確認する |
| `tests/evaluation_order/{order.cyt,order_harness.c,run_order.ps1,test_order.ps1}` | 変更 | C から呼ぶ関数を移行する。`run_order.ps1` の関数定義の正規表現（161・185行目）を `static` 付きに合わせ、215行目の `static` の検査を定義行を除いた本体に限る |
| `tests/readonly_array_slices/harness.c`、`tests/references/harness.c`、`tests/arithmetic_bounds/matrix/float_values_driver.c`、`tests/generic_functions/codegen_order_driver.c`、`tests/compound_assignment/observed_cleanup.c` と対応する `.cyt` | 変更 | 非公開関数を C から呼ぶので、`#[export]` にするか、型の制約に収まらない関数は `#[export]` 関数で包む |
| 上記以外の実行試験 | 確認 | 名前の検索では、連結・マクロ・動的に組み立てた呼び出しを見落とす。コンパイラの変更後に `tests/arith/run_arith.ps1` を含む全実行試験を走らせ、リンクに失敗したものを同じ方針で移行する |
| `tests/c_internal_linkage/freeze_baseline.py` | 新規 | `9808ecd` の `cytlusc` で、入力ごとの生成 C・header・stderr・終了コードの全文と、比較基準側で求めた期待する保持（判定2）を一度だけ凍結する |
| `tests/c_internal_linkage/compat.py` | 新規 | 凍結した比較基準と現在の `cytlusc` を比べ、要件 3.1–3.5 を入力ごとに判定する。自己試験を持つ |
| `tests/c_internal_linkage/compat/inventory.json.gz` | 新規 | 凍結した比較基準。入力の `.cyt` と C の本文も含める |
| `tests/c_internal_linkage/compat/inputs/*.cyt` | 新規 | 本仕様で加える入力（要件 6.3・6.5・6.6 の各事例） |
| `tests/c_internal_linkage/run_link.ps1` と `link/*.{cyt,c}` | 新規 | 同名の関数との共存、公開関数の外部からの呼び出し、外部実装と handler を省いたリンク、新たに受理する入力、要件 6.5 の入力の両版での実行比較を、gcc・clang と hosted・freestanding で実際に build・実行する |
| `.github/workflows/ci.yml` | 変更 | Ubuntu のジョブで `run_link.ps1` を実行する。標準検証（`run_compact.ps1`）には段の契約試験があるため加えず、Windows では検証の記録の手順として実行する |
| `tests/e2e/compare_baseline.ps1` | 変更 | 構成を引数で選べるようにし、16構成で2つの `cytlusc` の終了コードと stdout を比べる。警告の設定を `run_e2e.ps1` に揃える（`-pedantic-errors`・`-Werror=unused-label` と、C23 での `-include tests/e2e/c23_reserved_name_probe.h` を足す） |

### 文書

| ファイル | 変更 | 責務 |
|---|---|---|
| `docs/LANGUAGE_SPEC.md` | 変更 | 1557・1838・2040・5199・5205-5216・5263 付近を新しい規則に直し、リンケージ・移行の節を足す |
| `README.md`・`README.ja.md` | 変更 | 到達性の説明を root module を含む規則に直す |
| `.kiro/steering/tech.md` | 変更 | 145・149行目の `#[export]` と到達性の説明を直す |
| `.kiro/steering/roadmap.md` | 変更 | 完了時に 1.5 の状態と負債 #2 の記録を更新する |

## Components and Interfaces

### 1. 公開の `main` の判定（1.3、1.4、2.1、2.2）

```rust
impl ValidatedProgram {
    /// root module のトップレベルで定義した、型引数のない `main`。
    pub fn is_public_main(&self, id: FunctionId) -> bool;
}
```

条件は「`FunctionDeclaration::Defined` であり、`!is_instance(id) && owner == FunctionOwner::TopLevel && module == ModuleId(0) && name == "main"`」。外部関数と具体化していない汎用関数には `false` を返す。現在 `entry_point.rs:58-63` が同じ条件を書いているので、`plan_entry_point` はこの述語を呼ぶ形にする。型引数を持つ `main`・非 root の `main`・`#[export]` の `main` は意味解析が拒否するため、ここでは考えない。

### 2. 関数の保持の起点（2.1–2.7、4.1、4.3）

- 関数の起点を「`function.export.is_some() || validated.is_public_main(id)`」にする（`reachability.rs:157`）。具体化と impl のメソッドは従来どおり起点にしない。
- 到達の辺は変えない。保持する関数の本体と、その中の無名関数の本体（`facts.children`）の直接の呼び出しと、callback として外部関数に渡す関数をたどる（`reachability.rs:181-215`）。
- 関数は `import` の有無と profile によらず同じ起点で選ぶ（2.4、2.5）。`lib.rs` は常に `KeepSet::compute` を使い、`with_required_selection` を削除する。
- 関数以外の宣言の選択は変えない。旧 `KeepSet::All` の条件（`reachability.rs:141-149`。literal の本体・具体化・import・impl・汎用の struct や enum がない入力）を満たす入力では、旧 `All` と同じく、struct・enum・不透明な型（`extern "C" type`）・外部関数をすべて残す。そうでない入力では従来の `Selected` の規則（root の外部関数と root の型引数のない struct・enum を起点にする。163-167、226-243）を使う。`KeepSet` は変種 `All` をなくし、この区別を「関数以外の宣言を全部残すか」の印として持つ。旧 `All` の条件を満たし、`extern "C" type spare;` のように使わない不透明な型だけを持つ入力で、前方宣言 `struct spare;` が比較基準どおり残ることを試験する（Astra の確認）。
- 関数から決まる問い合わせ（helper・`io_needs`・`uses_str`・`uses_c_int`・無名関数）は、どちらの入力でも保持する関数から決める。保持が変わらない入力では、旧 `All` が全関数から決めた結果と一致する。`KeepSet` のすべての問い合わせを棚卸しし、どちらに属するかを実装のタスクで表にする。
- 公開関数がなければ関数の起点は空になり、関数は1つも出力されない（2.6）。意味解析はこれより前に終わるので、使わない関数の誤りもこれまでどおり報告される（2.3）。
- helper・停止の入口・型定義・外部関数の prototype は既存の規則で保持する関数から決まるので、使わない関数だけが必要としていたものは出力されない（2.7、4.1、4.3）。

### 3. リンケージ（1.1、1.2、1.5、1.6）

`format_signature_with_type`（`codegen.rs:1163-1171`）の条件を次に置き換える。

```rust
let exported = matches!(
    self.validated.function(func_id),
    FunctionDeclaration::Defined(definition) if definition.export.is_some()
);
let external = self.validated.is_extern(func_id)
    || exported
    || (self.validated.is_public_main(func_id) && !self.is_entry_body(func_id));
let linkage = if external { "" } else { "static " };
```

入口の計画を持たない試験用の生成器（`CodeGenerator::new`・`with_profile`）では `is_entry_body` が常に偽なので、hosted を指定しても `main` は外部になる。本番の hosted 出力は必ず入口の計画を持つので、試験だけの挙動として残す。`main` も `#[export]` もない単体試験は保持する関数が空になるため、`#[export]` を足すか、試験用に保持集合を明示する。

- 既存の `static` の4条件（具体化・impl のメソッド・`cytlus_entry_body`・検査付きシフト）は「外部でない」に含まれる。
- 外部関数の prototype は `is_extern` で外部のまま `extern` が前置される。名前・型は変わらない（1.6）。
- hosted の `main` は `cytlus_entry_body` として `static` のまま、C の `int main(void)`（`codegen/entry_point.rs:35-69`）が唯一の外部の `main` になる（1.3）。freestanding の `main` は宣言どおりの型で外部になる（1.4）。
- export header は同じ関数を通るが、対象は `#[export]` 関数だけなので `static` は付かない。
- callback の入口・thunk・無名関数は別の経路で、すでに `static`。`#[callback]` 関数そのものは非公開関数として `static` になり、入口から呼ばれるので未使用にならない。

### 4. 名前と条件付きの診断（3.1、3.2、3.5）

変更しない。保持集合を受け取る次の処理が、新しい保持集合に従う。

- `plan_limits_names`（`entry_point.rs:111-204`）: 保持する宣言だけで条件付きの標準ヘッダとの衝突を診断し、位置で並べる。除いた関数だけが引き起こしていた衝突は診断されず、残る診断の相対的な順序は変わらない。
- slice・無名関数・callable の名前: 保持する関数だけで採番する。除いた関数が先にあると番号が変わる（要件 3.4 で許す）。
- `cytlus_temp`・`cytlus_param` と、利用者の名前の条件付きの改名は全宣言で決まるので、関数を除いても変わらない。ただし io の書き込みまたは読み取り（`write_bytes || read_byte`、`cnames.rs:1047`・`entry_point.rs:158`）を使う関数をすべて除くと、Windows の CRT ヘッダとの衝突を避ける改名がなくなる（要件 3.4–3.5 で許す）。

### 5. 互換比較（3.1–3.8、6.5–6.7、6.10）

#### 凍結の順序と内容

作業の順序は「追加の入力を作る → 比較基準を凍結して照合する → 比較器と自己試験を作る → コンパイラを変え既存の試験を移行する → 全検証 → 後続の比較基準を保存する」とする。既存の入力を移行する前に凍結を終える。

`freeze_baseline.py` は `target/wt-cil-baseline` に作った `9808ecd` の worktree で build した `cytlusc` を使い、一度だけ一覧を作る。

- 入力: `char-type` の一覧の1,174入力を `git show 9808ecd:<path>` で読んだ本文と、`tests/c_internal_linkage/compat/inputs/*.cyt`。入力の本文を一覧に含め、後から入力ファイルを直しても比較基準が動かないようにする。
- 記録: hosted と freestanding のそれぞれで、終了コード・stderr・生成 C の全文。`#[export]` を含む入力は `--emit-header` の出力も記録する。一覧には作成元の版と `cytlusc` の SHA-256 を記録する。
- 期待する保持: 受理した全入力について、判定2の方法で比較基準の C だけから「残るべき関数の単位」を求めて一覧に記録する。解析できない構文があれば凍結を失敗させ、その入力の期待を手で確かめて一覧に固定する。
- 照合: 受理した入力の生成 C の SHA-256 が `char-type` の一覧の値と一致することを確かめる。

#### `compat.py` の判定

1. **受理と診断（3.1、3.2）**: stderr を診断のブロック（`error:` の行、`--> path:行:列`、抜粋、caret、note）に分ける。比較基準のブロックから、一覧の `intended_changes` にその入力・profile で列挙したブロック（全文で固定する）を除いた列が、現在の stderr のブロックの列とバイト単位で一致すること。`intended_changes` に入れられるのは、条件付きの標準ヘッダとの衝突の3つの文面の型（`entry_point.rs:173-198`）だけで、拒否が続く入力にも同じ規則を当てる。拒否した入力では生成 C が空であること。比較基準が拒否し現在が受理した入力は、`intended_changes` で全診断の消失を列挙したものだけを許す。
2. **期待する保持（比較基準の側）**: 比較基準の C を、文字列・文字のリテラル、コメント、前処理指令を取り除く軽量の字句解析にかけ、単位に分ける。単位は「関数の定義」「関数の prototype」「関数以外（型・変数・外部関数の宣言）」「前処理のまとまり（`#include` と `#if`〜`#endif`）」に分類する。関数の定義どうしの辺は、本体の中の識別子 `f` が関数の定義名と完全に一致し、`.`・`->`・`struct`・`enum` の直後でも、その本体の仮引数・局所変数の宣言名でもないときに張る。呼び出しだけでなく、関数のアドレスや初期化子に現れる名前（callback の入口・無名関数の関数ポインター・thunk）も辺にする。起点は、`#[export]` 関数、freestanding の `main`、hosted の `int main(void)`。起点から到達する関数の定義の集合を「期待する保持」とし、helper も含める。比較基準の C に分類できない構文があれば、その入力を失敗させる。
3. **分岐**: 期待する保持が比較基準の関数の定義の全体と同じ入力を「保持が変わらない入力」、そうでない入力を「保持が変わる入力」とする。分岐はコンパイラの出力ではなく期待する保持で決め、保持が変わる入力の件数も期待する側で数える（6.7）。
4. **公開関数**: 現在の C で `static` のない関数の prototype と定義が、起点の関数にちょうど一致すること（1.1–1.4）。
5. **保持が変わらない入力（3.3）**: 比較基準の非公開関数の prototype と定義に `static ` を補った結果が、現在の生成 C とバイト単位で一致すること。header も一致すること。
6. **保持が変わる入力（3.4、3.5）**:
   - 現在の関数の定義が、期待する保持にちょうど対応すること。
   - 生成名の対応は、系統ごとに翻訳単位で1つの対応表を作り、C と header で共有する。系統は `cytlus_slice_N`・`cytlus_length_*`・`cytlus_closure_*`（環境・storage・temp・return を含む）・`cytlus_callable_N`・`cytlus_call(_N)`・`cytlus_env(_N)`・`cytlus_capture_*`・`cytlus_environment(_N)`・`cytlus_callback_*`・`cytlus_callback_argument*`・`cytlus_nullable_opaque_N`。対応は定義の側で決める。比較基準と現在のそれぞれで、その系統の定義が現れる順に並べ、期待する保持に従って比較基準から除いたものを外したうえで、k 番目どうしを対応させる。参照の側からは新しい対応を作らない。対応のない名前が現れたら失敗にする。
   - `cytlus_` で始まる名前のうち、上の系統に当てはまらないものは固定名として正規化しない（`tests/e2e/cases/export_names.cyt:6-8` のように利用者が同じ接頭辞の固定名を書けるため）。
   - 条件付きの改名は対応表と分けた規則で扱う。比較基準に Windows の CRT ヘッダまたは `<stddef.h>` の include があり、現在にない場合に限り、`io_header_conflict`・`is_stddef_remapped` と同じ語の集合について `cytlus_<語>(_N)` を `<語>` に戻してから比べる。
   - 正規化の後、残った関数の prototype（`static` を含むシグネチャ）と定義を1つずつ比べる。
   - 関数以外の単位と前処理のまとまりは、比較基準から許された削除（除いた関数だけが使っていたもの）を除いた列が、現在の列と順序・個数まで一致すること。header は include guard の名前を除いて同じ規則で比べる。
7. **自己試験**: 固定した比較基準に対して、現在の出力を改ざんした写しを作り、すべて検出できることを確かめる。改ざんは、残る関数の本体の変更、残るべき関数の削除、余分な関数の追加、除くべき関数を全部残して `static` だけ付けたもの、`static` を外したもの、prototype だけの変更、同じ型の生成関数の参照先の入れ替え（`cytlus_slice_0` と `cytlus_slice_1` など）、必要な宣言の削除、宣言の重複、単位の順序の入れ替え、include の削除、診断の1つの削除（拒否が続く入力を含む）。

新たに受理した入力（3.8）は比較する C がないので、`run_link.ps1` が build と実行を確かめる。完了時に、本機能の版で同じ形式の一覧を作り、後続の仕様の比較基準として保存する（6.10）。

### 6. リンクと実行の試験（1.5、3.6–3.8、4.1–4.3、6.1–6.4、6.8）

`run_link.ps1` は gcc と clang、hosted と freestanding で、警告を誤りとして build し実行する。

- 同名の関数（6.1）: std の非汎用関数（`char_from_u32`）、root と非 root の通常関数・`pub fn`、`#[callback]` 関数と同じ名前の関数を定義する C ファイルとリンクし、双方の関数がそれぞれの呼び出し元から実行されて期待の値を返すことを確かめる。
- 公開関数（6.2）: `#[export]` 関数と freestanding の `main` を C から呼ぶ。hosted の `main` は起動点として実行する。
- link 依存（6.4）: 使わない関数だけが呼ぶ外部関数の実装を与えずにリンクする。freestanding で検査が使わない関数にだけある入力を、`cytlus_trap_handler` の定義なしでリンクする。
- 新たに受理する入力（3.8）: 条件付きの衝突が消える入力を build・実行する。
- 保持に従う出力（6.5）: `compat/inputs` のうち要件 6.5 の入力を、比較基準の `cytlusc` と現在の `cytlusc` の両方で build・実行し、終了コードと stdout を比べる。`#[export]` を含む入力は、生成した header を C 側が include して呼ぶ。

E2E の16構成（6.8）は、`compare_baseline.ps1` を構成を選べる形に広げ、比較基準の `cytlusc` と現在の `cytlusc` で、gcc/clang×C99/C11/C17/C23×O0/O2 の終了コードと stdout を比べる。build の警告の設定は `run_e2e.ps1` に揃え（`-pedantic-errors`・`-Werror=unused-function`・`-Werror=unused-label` などと、C23 での `-include tests/e2e/c23_reserved_name_probe.h`）、各ケースの C ファイルを使う。

### 7. 文書（5.1–5.11）

`docs/LANGUAGE_SPEC.md` の「生成Cに含まれる宣言」の節を、関数の保持の起点を `#[export]` と公開の `main` にした規則に書き直し、リンケージの節を足す。書く内容は要件 5.1–5.11 のとおりで、特に次を含める。

- C から外部名で参照できるのは `#[export]` と公開の `main` だけで、`pub` は Cytlus の中の公開範囲であること。
- `#[callback]` 関数は `static` でも関数ポインターで呼べること。
- root の型引数のない struct・enum と外部関数の prototype は従来どおり残ること。
- 破壊的な変更と移行手順（`#[export]` を付ける、型の制約に収まらない関数は包む、header と C 側の宣言を更新する）。

## Requirements Traceability

| 要件 | 設計の対応 |
|---|---|
| 1.1, 1.2 | 3. リンケージの条件 |
| 1.3, 1.4 | 1. `is_public_main`、3. hosted の入口と freestanding の `main` |
| 1.5 | 3. `static`、6. 同名の関数のリンク試験 |
| 1.6 | 3. `is_extern` を外部に含める |
| 2.1–2.6 | 2. 関数の起点と `KeepSet::All` の削除 |
| 2.7 | 2. 既存の選択規則、5. 判定6の関数以外の単位の照合 |
| 3.1, 3.2 | 4. `plan_limits_names` の動作、5. 判定1 |
| 3.3 | 2. 旧 `All` の条件の入力で関数以外の宣言を全部残す、5. 判定5 |
| 3.4, 3.5 | 4. 名前の動作、5. 判定2・3・6 |
| 3.6, 3.7 | 6. E2E の16構成とリンク試験の停止の事例 |
| 3.8 | 5. 判定1、6. 新たに受理する入力 |
| 4.1–4.3 | 2. 外部関数と停止の入口の選択、6. link 依存の試験 |
| 5.1–5.11 | 7. 文書 |
| 6.1, 6.2, 6.4 | 6. リンクと実行の試験 |
| 6.3 | 2. 単体試験、5. `compat/inputs` の事例、6. 正常な入力と誤りを含む入力の対 |
| 6.5–6.7 | 5. 判定1–7、6. 保持に従う出力の両版での実行 |
| 6.8 | 6. E2E の16構成 |
| 6.9 | 試験と文書: Windows と WSL Ubuntu の標準検証・文書検査と記録 |
| 6.10 | 5. 完了時の一覧の保存 |

## Error Handling

新しい診断は加えない。使わない関数の誤りは意味解析で従来どおり報告する。条件付きの標準ヘッダとの衝突の診断は、保持する宣言だけで判定する既存の動作に従う。`compat.py` は判定に失敗した入力を、入力の path・profile・判定の番号・最初に食い違った単位とともに報告し、終了コード1で終わる。

## Testing Strategy

- **単体試験**: `is_public_main` の真偽（root のトップレベル、非 root、impl のメソッド、汎用関数の具体化）。保持集合で、`import` のない入力の使わない root の関数・自己再帰と相互再帰・無名関数の本体からだけ呼ぶ関数・callback としてだけ使う関数が正しく保持・除外されること。リンケージで、非公開関数・`#[export]`・外部関数・hosted と freestanding の `main` の出力形式。
- **互換比較**: `compat.py` を自己試験と全入力（1,174＋追加）で実行し、保持が変わる入力の件数と、診断が消えた入力・新たに受理した入力の一覧を記録する。
- **リンクと実行**: `run_link.ps1` を Windows と WSL Ubuntu で実行し、`.github/workflows/ci.yml` の Ubuntu のジョブにも加える（手動でしか動かない試験を増やさないため）。E2E の16構成は WSL Ubuntu の CI 名の gcc・clang で実行する。
- **既存の試験**: snapshot の再生成の差分を `compat.py` の結果と照合する。標準検証（`tests/run_compact.ps1`）と文書検査（`tests/run_docs.py`）を Windows と WSL Ubuntu で成功させる。
