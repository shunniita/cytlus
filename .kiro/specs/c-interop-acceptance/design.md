# Design Document: c-interop-acceptance

## Overview

C連携の合格条件の物差しとして、合格用Cライブラリ（`cia_` 接頭辞）とシナリオを用意し、専用のランナーで必須・保留を判定する。ランナーは標準検証とCIに組み込み、後続の6仕様が完了するたびに、完了の記録へ仕様名を足すと該当するシナリオが必須になる。

### Goals

- 後から変えない合格用Cライブラリの宣言と振る舞いを、この設計で固定する（要件1）
- 固定した宣言をCytlusから呼ぶために、後続の各仕様が満たすべきことを明記する
- roadmapの合格条件の使い方を全て含むシナリオを用意する（要件2、3）
- 保留・必須・判定できない状態を、既存の集計の契約を変えずに判定・表示する（要件4）
- 既存のE2Eと同じ構成で、標準検証とCIで回す（要件5、6）
- 文書と記録の食い違いを機械的に検出する（要件7）

### Non-Goals

- 後続の6仕様の言語機能、`export-headers` のヘッダー生成のCLIの確定
- 既存のE2Eランナーや、標準検証の集計の契約（`Case` の形式）の変更

## Boundary Commitments

### This Spec Owns

- 合格用Cライブラリ `tests/c_interop/library/` の宣言・実装・振る舞いの定義
- シナリオ `tests/c_interop/scenarios/` と、その記録の書式
- 完了の記録 `tests/c_interop/completed-specs.txt` の書式・意味・更新の手順
- ランナー `tests/c_interop/run_acceptance.ps1` と、その自己検査 `tests/c_interop/test_runner.ps1`
- 標準検証の段 `c-interop`・`msvc-c-interop`、契約テストの更新、CIのstepとartifact
- 文書 `docs/C_INTEROP_ACCEPTANCE.md`

### Out of Boundary

- Cytlusコンパイラ本体（`src/`）と、後続の6仕様の言語機能
- 既存のE2Eランナー `tests/e2e/run_e2e.ps1`

### Allowed Dependencies

- `tests/test_support/CapturedCommand.psm1`（`Invoke-CapturedCommand`）、`MsvcEnvironment.psm1`（`Initialize-MsvcEnvironment`・`Get-MsvcC11Arguments` の引数）、`CargoArtifact.psm1`（ビルドした `cytlusc` の取得）、`compiler_family.c.in`
- 既存のE2Eのコンパイル引数と、C23の `c23_reserved_name_probe.h`

### Revalidation Triggers

- `export-headers` の設計でヘッダー生成のコマンドが決まったとき（ランナーの生成ヘッダーの手順を合わせる）
- 既存のE2Eの構成やコンパイル引数が変わったとき
- 後続の仕様が「後続の仕様への求め」を満たせないと判明したとき（合格用Cライブラリを変えるなら、この仕様の改訂として承認を得る）

## Architecture

```mermaid
flowchart LR
    S[scenarios/*.cyt<br/>記録の行] --> R[run_acceptance.ps1]
    C[completed-specs.txt] --> R
    D[docs/C_INTEROP_ACCEPTANCE.md<br/>状態の表] --> R
    L[library/cia.c<br/>library/cia_export.c] --> R
    R -->|cytlusc| G[生成C]
    R -->|gcc/clang/MSVC| X[実行file]
    R --> O[集計と log]
    RC[run_compact.ps1<br/>c-interop, msvc-c-interop] --> R
    CI[ci.yml<br/>Ubuntu 16構成, Windows MSVC] --> R
    T[test_runner.ps1] -->|自己検査| R
```

### Technology Stack

| 層 | 選択 | 役割 |
|---|---|---|
| 合格用Cライブラリ | C99（gcc・clangのE2Eの引数と、MSVCの `/std:c11 /W3 /WX` で警告なし） | 物差し |
| ランナー | PowerShell 7.5以上 | 変換・コンパイル・実行・判定 |
| CI | GitHub Actions（既存の `test` と `msvc-e2e` ジョブ） | 16構成とMSVC |

## File Structure Plan

### New Files

| File | 責務 |
|---|---|
| `tests/c_interop/library/cia.h` | 合格用Cライブラリの本体の宣言（固定） |
| `tests/c_interop/library/cia.c` | 本体の実装 |
| `tests/c_interop/library/cia_export.h` | Cytlusの公開関数を呼ぶ部分の宣言（固定） |
| `tests/c_interop/library/cia_export.c` | その実装。`cytlus_exports.h` をincludeする |
| `tests/c_interop/handwritten/cytlus_exports.h` | 手書きの公開関数の宣言 |
| `tests/c_interop/scenarios/*.cyt` | シナリオ（先頭の記録の行を含む） |
| `tests/c_interop/scenarios/*.stdout` | 期待する標準出力（任意。ない場合は空） |
| `tests/c_interop/completed-specs.txt` | 完了した仕様の記録 |
| `tests/c_interop/run_acceptance.ps1` | ランナー |
| `tests/c_interop/test_runner.ps1` | ランナーの判定の自己検査 |
| `docs/C_INTEROP_ACCEPTANCE.md` | APIの振る舞い、Cytlusとの対応、シナリオの一覧と状態 |

### Modified Files

| File | 変更 |
|---|---|
| `tests/run_compact.ps1` | 段 `c-interop`・`msvc-c-interop` の追加 |
| `tests/test_output_contract.ps1` | 段の一覧と件数（`Case` の段が2つ増える）、`msvc-c-interop` の `NotRunReason`、`test_runner.ps1` の呼び出し |
| `.github/workflows/ci.yml` | `test` ジョブに16構成のstep、`msvc-e2e` ジョブにMSVCのstepと失敗時のartifact |

## 合格用Cライブラリ（固定）

### `cia.h`

```c
#ifndef CIA_H
#define CIA_H
#include <stddef.h>

unsigned int cia_checksum(const unsigned char *data, size_t len);
size_t cia_fill_letters(char *out, size_t len);

typedef struct cia_counter cia_counter;
cia_counter *cia_counter_new(int initial);
int cia_counter_add(cia_counter *counter, int delta);
int cia_counter_get(const cia_counter *counter);
void cia_counter_free(cia_counter *counter);
int cia_counter_live(void);

int cia_divide(int numerator, int denominator, int *quotient);

double cia_scale(double value, double factor);

typedef int (*cia_visit_fn)(int value, void *user_data);
int cia_count_up(int from, int to, cia_visit_fn visit, void *user_data);

typedef int (*cia_handler_fn)(int event);
void cia_set_handler(cia_handler_fn handler);
int cia_dispatch(int event);

#endif
```

### `cia_export.h`

```c
#ifndef CIA_EXPORT_H
#define CIA_EXPORT_H
#include <stdint.h>

int32_t cia_apply_transform(int32_t value);

#endif
```

`cia_export.c` は `cytlus_exports.h` をincludeし、そこで宣言されたCytlusの公開関数 `int32_t cytlus_transform(int32_t value);` を呼ぶ。`cytlus_exports.h` は、手書きの宣言のdirectoryか、生成したヘッダーのdirectoryのどちらかをinclude pathに置いて解決する。

### 振る舞い（要件1.4）

| API | 振る舞い |
|---|---|
| `cia_checksum` | `data[0..len)` の各byteの和を `unsigned int` の折り返しで返す。`len` が0なら `data` を読まず0を返す。呼び出しの間だけ借用する |
| `cia_fill_letters` | `out[0..len)` に `'a'` から `'z'` を繰り返して書き、`len` を返す。範囲外には書かない。呼び出しの間だけ借用する |
| `cia_counter_new` | `initial` が0以上なら値 `initial` のハンドルを返し、所有は呼び出し側へ移る。`initial` が負、またはメモリの確保に失敗したらNULLを返す。負の `initial` は再現できる失敗の入力 |
| `cia_counter_add` | ハンドルを可変で借用して `delta` を足し、新しい値を返す。結果が `int` の範囲を超える入力は契約の外 |
| `cia_counter_get` | ハンドルを読み取りで借用し、現在の値を返す |
| `cia_counter_free` | ハンドルを消費して解放する。NULLなら何もしない |
| `cia_counter_live` | 生成されてまだ解放されていないハンドルの数を返す |
| `cia_divide` | 成功時は `*quotient` に0方向へ丸めた商を書いて0を返す。`denominator` が0なら1、`numerator` が `INT_MIN` で `denominator` が-1なら2を返し、どちらの失敗でも `*quotient` を書き換えない |
| `cia_scale` | `value * factor` を返す |
| `cia_count_up` | `i` を `from` から始めて `i < to` の間、昇順に `visit(i, user_data)` を呼ぶ。`visit` が0以外を返したらそこで止める。呼んだ回数を返す（`from >= to` なら0）。`to - from` が `int` の範囲を超える入力は契約の外。`user_data` は呼び出しの間だけ使い、戻った後は保持しない |
| `cia_set_handler` | `handler` を保存する（NULLで消す）。保存したhandlerは、この関数から戻った後で `cia_dispatch` が呼ぶ |
| `cia_dispatch` | 保存したhandlerを `event` で呼んでその戻り値を返す。保存がなければ-1を返す |
| `cia_apply_transform` | `cytlus_transform(value) + 1` を返す。`cytlus_transform(value)` が `INT32_MAX` になる入力は契約の外 |

エラーコードの値（0・1・2）は文書で定め、ヘッダーのマクロにはしない（マクロの取り込みはv0.1の対象外）。`cia_set_handler` の保存先と `cia_counter_live` の数は、`cia.c` の中の `static` 変数で、ヘッダーには出さない。

### 後続の仕様への求め

固定した宣言をCytlusからラッパーなしで呼ぶために、後続の各仕様は次を満たす。満たせないと分かった場合は、この仕様の改訂を検討する。

| 仕様 | 求めること | 使う宣言 |
|---|---|---|
| `c-scalar-types` | `int`・`unsigned int`・`size_t` を外部関数の引数と戻り値で使える。外部関数の引数で、C の `int` への可変参照を `int *` として渡せる | `cia_divide` の `int *quotient`、`cia_checksum` の戻り値、各 `int` |
| `c-float-boundary` | `f64` を `double` の引数と戻り値で受け渡せる | `cia_scale` |
| `opaque-handles` | `cia_counter` を中身のない型として宣言でき、所有を `cia_counter *` の戻り値と `cia_counter_free` の引数で受け渡し、`&` を `const cia_counter *`、`&mut` を `cia_counter *` として渡し、NULLを返し得る戻り値を `Option` で受け取れる | `cia_counter_*` |
| `c-buffers-and-strings` | 読み取り専用のbyteのスライスを `const unsigned char *` と `size_t` の組、`c_char` の可変スライスを `char *` と `size_t` の組として、長さを書かずに渡せる | `cia_checksum`、`cia_fill_letters` |
| `c-callbacks` | C の `int` を受け取り返すトップレベルの `fn` を、`cia_visit_fn`・`cia_handler_fn` 型の関数ポインターとして渡せる。呼び出し中のコールバックでは、`&mut T` を `void *user_data` として渡し、コールバックの中で `&mut T` として受け取れる（Cの宣言と一致する入口はコンパイラが生成する）。保存するコールバックには状態を持たない関数だけを渡せる | `cia_count_up`、`cia_set_handler`、`cia_dispatch` |
| `export-headers` | `#[export] fn cytlus_transform(value: i32) -> i32` の宣言を含むヘッダーを、`cytlus_exports.h` として生成できる | `cia_export.c` |

NULLを渡して保存したhandlerを消す使い方は、Cytlusから呼ぶ必須の経路に含めない。

## シナリオ

### 記録の書式

各 `.cyt` の先頭に、コメントの記録の行を置く。

```text
// requires: c-scalar-types opaque-handles
// exit: 0
// link: export
// header: handwritten
// retired-by: export-headers
```

| 行 | 必須 | 意味 |
|---|---|---|
| `requires:` | はい | 有効化する仕様の空白区切りの集合（空でもよい） |
| `exit:` | はい | 期待する終了コード（0〜255の整数） |
| `link:` | いいえ | `export` なら `cia_export.c` もリンクする |
| `header:` | `link: export` のとき | `handwritten` か `generated` |
| `retired-by:` | いいえ | この仕様が全て完了したら判定から外す |

記録の行の名前や値が不正なら、判定できない状態とする。期待する標準出力は同名の `.stdout`（ない場合は空）で、改行をLFに揃えて全文を比べる。

### 一覧

| シナリオ | 確かめること | 有効化する仕様 |
|---|---|---|
| `export_handwritten` | 手書きの宣言で、`cia_apply_transform` からCytlusの公開関数が呼ばれ、戻り値が `cytlus_transform` の結果に1を足した値になる（`retired-by: export-headers`） | なし |
| `export_generated` | 同じ呼び出しを生成したヘッダーで行う | `export-headers` |
| `buffer_checksum` | 読み取り用のバッファと長さを渡し、和と、`len` が0のときの0を確かめる | `c-scalar-types` `c-buffers-and-strings` |
| `buffer_fill_letters` | 大きい配列の部分範囲を書き込み用の `char` バッファとして渡し、戻り値が長さと一致し、範囲内が `'a'` からの文字で、範囲の直後の番兵が変わらないことを確かめる | `c-scalar-types` `c-buffers-and-strings` |
| `handle_lifecycle` | 生成・加算・読み取り・破棄を行い、`cia_counter_live` が生成後に1、破棄後に0になることを確かめる | `c-scalar-types` `opaque-handles` |
| `handle_create_failure` | 負の初期値でNULLになり、`None` として受け取り、`cia_counter_live` が0のままであることを確かめる | `c-scalar-types` `opaque-handles` |
| `error_code_success` | `cia_divide` の成功の戻り値0と出力引数の商 | `c-scalar-types` |
| `error_code_failure` | 0除算で1、`INT_MIN / -1` で2が返り、どちらでも出力引数があらかじめ入れた値のままであることを確かめる | `c-scalar-types` |
| `double_scale` | `double` の受け渡しと結果 | `c-float-boundary` |
| `callback_during_call` | 呼び出し中のコールバックが `user_data` の `&mut T` を更新し、0以外を返したところで止まり、呼んだ回数が返ることを確かめる | `c-scalar-types` `c-callbacks` |
| `callback_stored` | 登録の前の `cia_dispatch` が-1を返し、保存したhandlerが、`cia_set_handler` から戻った後で `cia_dispatch` から呼ばれ、その戻り値が返ることを確かめる | `c-scalar-types` `c-callbacks` |

各APIを使うシナリオ（要件2.1）: `cia_checksum` は `buffer_checksum`、`cia_fill_letters` は `buffer_fill_letters`、`cia_counter_new`・`add`・`get`・`free`・`live` は `handle_lifecycle`（`new` の失敗は `handle_create_failure`）、`cia_divide` は `error_code_success`・`error_code_failure`、`cia_scale` は `double_scale`、`cia_count_up` は `callback_during_call`、`cia_set_handler`・`cia_dispatch` は `callback_stored`、`cia_apply_transform` は `export_handwritten`・`export_generated`。

最初に必須になるのは `export_handwritten` だけで、ほかは保留から始まる。

## ランナー（`run_acceptance.ps1`）

### 引数

```powershell
run_acceptance.ps1 -Compiler gcc,clang -Std c11 -Opt O0,O2 [-Filter <名前>]
run_acceptance.ps1 -Compiler msvc
```

`-Compiler`・`-Std`・`-Opt` は、`pwsh -File` 経由で1つの文字列として渡っても扱えるよう、カンマで分けて検証する（既存の `tests/evaluation_order/run_matrix.ps1` と同じ扱い）。`msvc` は既存のE2Eと同じく C11・`/Od` だけを受け付ける。`cytlusc` は、既存のE2Eと同じく `CargoArtifact.psm1` でCargoのビルド出力から得る。

### 構成ごとの準備

1. C処理系の確認: `compiler_family.c.in` を前処理し、指定した処理系であることを確かめる。MSVCは `Initialize-MsvcEnvironment` でx64の環境を読み込む。処理系がない、別の処理系、初期化の例外のいずれかなら、その構成の全シナリオを判定できない状態とし、理由を示す
2. 合格用Cライブラリの事前コンパイル: `cia.c` を、シナリオと同じ引数で単独にコンパイルする。`export-headers` が完了していない間は、手書きの宣言を使う `cia_export.c` も同じく事前にコンパイルする。失敗するか、警告（MSVCでは `warning C`、gcc・clangでは診断の出力）が出れば、その構成の全シナリオを判定できない状態とする。これにより、全てのシナリオが変換で止まる段階でも、ライブラリ自体は全構成で検証される。`export-headers` の完了後は、手書きの宣言を合格判定の経路から外すため（要件3.2）、`cia_export.c` は `export_generated` の中で生成したヘッダーとともにコンパイルされる

### 判定の流れ（シナリオ×構成ごと）

```mermaid
flowchart TD
    A[記録の行を読む] -->|不正| U[判定できない]
    A --> B{retired-by が全て完了}
    B -->|はい| Z[退役: 判定から外す]
    B -->|いいえ| C[cytlusc で C へ変換]
    C --> H{header: generated}
    H -->|はい| HG[空のdirectoryにヘッダーを生成し、実在を確かめる]
    H -->|いいえ| K
    HG --> K[ライブラリと一緒にコンパイル・リンク]
    K --> E[実行して終了コードと標準出力を比べる]
    E --> J{requires が全て完了}
    J -->|必須| P1[成功 / 失敗]
    J -->|保留| P2[成功しなかった: 保留の確認 / 成功した: 失敗]
```

- 実行基盤の異常と、機能の未対応を分ける: `Invoke-CapturedCommand` の `StartError`（ツールの起動失敗、文字コードやlogの保存の失敗を含む）と、タイムアウト以外の打ち切りは、必須・保留を問わず判定できない状態とする。保留の確認に数えるのは、各段階のコマンドが起動して終了コードを返し、その結果が期待に届かなかった場合だけとする
- コンパイル: gcc・clangは既存のE2Eと同じ引数に、`-I tests/c_interop/library` と、`link: export` のとき `cytlus_exports.h` のdirectoryを足す。MSVCは `Get-MsvcC11Arguments` と同じオプションを使い、翻訳単位ごとに `/c` と `/Fo<出力directory>\` でobjectを作ってからリンクする（同じ `/Fo` のfileに複数の翻訳単位を渡さない）。出力の `warning C` は失敗とする
- 生成したヘッダー: `header: generated` のシナリオでは、空のdirectoryを出力先にしてヘッダー生成を求め、`cytlus_exports.h` がそこに作られたことを確かめてから、そのdirectoryだけをinclude pathにする（手書きの宣言のdirectoryは含めない）。コマンドは `export-headers` の設計で確定し、それまでの仮のinterfaceは `cytlusc <入力> --emit-header <出力>` とする。ヘッダーが作られなければ、そのシナリオは成功に当たらない
- 生成したヘッダーの必要性（要件3.3）: `header: generated` のシナリオが必須で成功した構成では、`cytlus_exports.h` を含むdirectoryを一切include pathに置かずに `cia_export.c` を新しい出力先へ再コンパイルし、失敗の原因が `cytlus_exports.h` の欠如であること（診断にそのfile名が出ること）を確かめる。確かめられなければ、そのシナリオを失敗とする。保留のシナリオが成功した場合は、この対照の結果にかかわらず失敗（保留の成功）とする
- 実行: 5秒で打ち切る。終了コードと、LFに揃えた標準出力を期待と比べる

### 完了の記録と文書の照合

- `completed-specs.txt` は1行に1つの仕様名を書く。空行と `#` で始まる行は無視する。後続の6仕様以外の名前や重複は、判定できない状態とする
- 完了の記録の更新の手順（要件4.1）: 後続の仕様は、自分の完了の変更で、`completed-specs.txt` への仕様名の追加と、文書の状態の更新を同じ変更に含め、その状態で標準検証とCIの全構成が通ってから完了とする。新たに必須となるシナリオが通らなければ、ランナーが必須の失敗として全体を失敗にするので、通らないまま記録すると検証で止まる
- 文書の照合: 文書 `docs/C_INTEROP_ACCEPTANCE.md` のシナリオの表と、全シナリオを1対1で照合する。比べる項目は、シナリオ名、有効化する仕様の集合、状態（記録から求めた必須・保留・退役）。表にないシナリオ、シナリオにない表の行、重複、いずれかの項目の食い違いがあれば、判定できない状態として1件のFAILに数える。`-Filter` は実行するシナリオだけを絞り、照合は常に全シナリオで行う

### 表示と集計

各判定を1行で表示する（例: `PASS required gcc-c11-O0 export_handwritten`、`PENDING gcc-c11-O0 double_scale waiting=c-float-boundary`、`FAIL pending-passed gcc-c11-O0 double_scale`、`FAIL indeterminate gcc-c11-O0 * compiler not found`）。最後に次の2行を出す。

```text
必須: 成功 n 失敗 n  保留: n  判定できない: n  退役: n
合計: N  PASS: n  FAIL: n  SKIP: 0
```

- 判定の単位はシナリオ×構成。PASSは必須の成功と保留の確認、FAILは必須の失敗・保留の成功・判定できない状態。構成全体が判定できない場合は、その構成の対象シナリオの数だけFAILに数える。文書の照合の食い違いは1件のFAILに数える
- `N = PASS + FAIL`。退役は含めない。SKIPは常に0
- FAILが1件でもあれば終了コード1。`-Filter` の結果などで判定の単位が0件なら、終了コード1とし理由を示す（集計の契約で合計0は失敗のため）

### log

`target/test-logs/c-interop/<構成>-<UTC時刻>-<PID>/` に、構成の準備とシナリオごとのdirectoryを作る。`Invoke-CapturedCommand` が保存するstdout・stderrに加え、ランナーが各段階の実行file・引数・作業directory・終了コード・打ち切りの有無・起動エラーと、シナリオの構成・判定・理由を `verdict.json` に保存する。保留のシナリオでも同じものを残す（要件4.8）。

## 自己検査（`test_runner.ps1`）

既存の `tests/e2e/test_runner.ps1` と同じく、契約テスト `tests/test_output_contract.ps1` から呼ぶ。一時directoryに小さなシナリオ・完了の記録・文書を作り、ランナーの判定だけを検査する。

- 必須の成功と、必須の失敗（期待する終了コードを変える）
- 保留のシナリオが成功しないときの保留の確認と、成功したときのFAIL
- 記録の行の不正、未知の仕様名、完了の記録の重複が判定できない状態になる
- 文書の表の欠落・余分・重複・依存仕様の食い違い・状態の食い違いがFAILになる
- `retired-by` の仕様を完了にすると判定から外れ、合計に入らない
- 起動できない実行fileを指したとき、保留のシナリオでも判定できない状態になる
- 判定の単位が0件のとき終了コード1
- 生成したヘッダーのシナリオで、ヘッダーを外してもコンパイルが通る場合にFAILになる

## 標準検証とCI

- `run_compact.ps1`:
  - `c-interop`: `-Compiler gcc,clang -Std c11 -Opt O0,O2`。`SummaryKind = 'Case'`
  - `msvc-c-interop`: `-Compiler msvc`。`NotRunReason` は既存の `Get-CompactMsvcUnavailableReason`
- `test_output_contract.ps1`: 段の一覧と `Case` の段の数を更新し、`msvc-c-interop` の `NotRunReason` を確かめる
- `ci.yml`:
  - `test` ジョブ（Ubuntu）: `-Compiler gcc,clang -Std c99,c11,c17,c23 -Opt O0,O2` のstep。logは既存の `test-logs` artifactに含まれる
  - `msvc-e2e` ジョブ（Windows）: `-Compiler msvc` のstepと、`if: failure()` で `target/test-logs/c-interop/**` をartifactにするstep
  - CIでC処理系がない構成は、ランナーが判定できない状態として失敗にする（要件5.4）

## Requirements Traceability

| 要件 | 担う箇所 |
|---|---|
| 1.1 | `tests/c_interop/library/`（ラッパーなし）、後続の仕様への求め |
| 1.2 | `cia.h` のAPI |
| 1.3 | `cia_export.h`・`cia_export.c`、`cytlus_transform` は `int32_t` |
| 1.4 | 振る舞いの表、`docs/C_INTEROP_ACCEPTANCE.md` |
| 1.5 | `cia.h` に可変長引数・公開のグローバル変数・マクロの定数・`user_data` 以外の `void*`・`const char*` の戻り値がない |
| 1.6 | 構成ごとのライブラリの事前コンパイル（`export-headers` の完了後の `cia_export.c` は `export_generated` の中） |
| 1.7 | Revalidation Triggers、固定した宣言 |
| 2.1〜2.4 | シナリオの一覧、各APIを使うシナリオ |
| 2.5 | 記録の書式 |
| 3.1〜3.3 | `export_handwritten`（`retired-by`）、`export_generated`、ヘッダーを外した対照 |
| 4.1 | `completed-specs.txt` と更新の手順 |
| 4.2〜4.5 | 判定の流れ |
| 4.6 | 判定できない状態（記録の不正、C処理系、ライブラリの事前コンパイル、実行基盤の異常、文書の食い違い） |
| 4.7 | 表示と集計 |
| 4.8 | log |
| 5.1〜5.3 | `run_compact.ps1` の2段 |
| 5.4 | `ci.yml` の `test` ジョブと `msvc-e2e` ジョブのstep |
| 5.5 | コンパイル（ライブラリを別の翻訳単位として同じ引数で） |
| 6.1 | `run_compact.ps1` の段、`test_output_contract.ps1` |
| 6.2 | `test-logs` artifact、`msvc-e2e` の失敗時のartifact |
| 7.1 | `docs/C_INTEROP_ACCEPTANCE.md` |
| 7.2 | 完了の記録の更新の手順、文書の照合 |

## Error Handling

| 状況 | 扱い |
|---|---|
| 記録の行の不正、未知の仕様名、完了の記録の重複 | 判定できない（FAIL） |
| C処理系がない・別の処理系・MSVCの初期化の例外 | その構成の全シナリオが判定できない（FAIL）。標準検証ではMSVCに限り段ごと未実行 |
| 合格用Cライブラリの事前コンパイルの失敗・警告 | その構成の全シナリオが判定できない（FAIL） |
| 起動エラー・logの保存の失敗 | 判定できない（FAIL） |
| 文書の表と記録の食い違い | 判定できない（1件のFAIL） |
| 変換・コンパイル・リンク・実行の失敗、出力の不一致、5秒の打ち切り | 必須なら失敗、保留なら保留の確認 |
| 判定の単位が0件 | 終了コード1 |

## Testing Strategy

- 判定: `test_runner.ps1` の自己検査（上記）を、契約テストから標準検証で回す
- 合格用Cライブラリ: 構成ごとの事前コンパイルで、gcc・clangの16構成とMSVCで警告なしにコンパイルできることを確かめる
- 実測: Windowsで `c-interop` と `msvc-c-interop`、WSL2で `c-interop` と16構成を回し、`export_handwritten` だけが必須の成功、ほかが保留になることを確かめる
- 標準検証: WindowsとWSL2で全段が成功する
- CI: pull requestで、Ubuntuの16構成とWindowsのMSVCのstepが成功する
