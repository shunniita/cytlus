# 所有文字列の固定比較

`compat.py` は Task 1.1 の開始版 `758979c42997a46e91f40262dbc8abe68c2ca2d9` と比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/owned_string/compat.py <compiler> --through 1.2 --scratch <新しい作業フォルダー>
python3 tests/owned_string/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

作業先は未作成のパスを指定する。既存の作業先は上書きせずエラーにする。WSL では Linux 側の作業先も使える。`--jobs` の既定値は8。将来の受理例の実行と自己試験には `gcc` を使い、`--cc` で変更できる。

## 比較する記録

| 群 | 入力数 | hosted / freestanding の観測数 | ヘッダーあり |
|---|---:|---:|---:|
| `frozen` | 1,191 | 2,382 | 319 |
| `allocator` | 5,604 | 11,208 | 512 |
| `owned` | 494 | 988 | 81 |
| 合計 | 7,289 | 14,578 | 912 |

入力数は群ごとの数であり、全群を通した一意パス数ではない。同じパスでも過去の内容が違うため、既存2群は別々に復元・実行する。探索用の既存ファイル集合を併合しても、実行用の過去の内容には混ぜない。

既存の `tests/allocator/compat.py`、`tests/str_operations/compat.py` の復元・実行・バイト比較を再利用する。既存データは変更しない。`--published` が照合から外した allocator 未配置2入力×2プロファイルと、従来一部の文字列で判定した `STD/007.cyt` の2観測も、今回の開始版の全バイトで固定して照合する。今回の比較に除外観測はない。

追加494入力は次の内訳である。

- 既存の `collect` で見つけた231入力。現在の `.cyt`、`docs/` と README の Cytlus コードブロック、Rust に埋め込まれたリテラルを含む。
- allocator の既存26試験が実際に組み立てた227入力。試験用の一時コピーの `sources()` から443回の入力を採取し、入力と依存の内容で重複を除いた。残る2種類・4回は仮想名や絶対パスを使うライブラリ専用例で、CLI のファイルとして復元しない。同名モジュールの通常ファイルでの優先順位は別の固定例にもある。
- 明示した36入力。直接渡し、同梱版未配置、ローカルの `string`・`alloc`・型・関数、allocator の設計例・ヒープ差し替え・ラッパー合成・確保元不一致・バイト列操作・CLI 拒否例・文書試験の解放削除などを含む。

Rust の `format!` の文字列断片には、未展開の波括弧や補間が残るものもある。これらを完成した生成例として数えず、実際の生成入力と明示展開したプログラムを別途保持する。各入力の採取元は `start.json.gz` の `origins` にある。

## 変更を許す段階

段階は入力・プロファイルごとの `transitions` に固定する。ファイル名の部分一致などで広く除外しない。

| `--through` | 開始版から変更を許す記録 | 変更後の判定 |
|---|---|---|
| `1.2` | なし | 全記録の完全一致 |
| `2.1` | `owned/direct-*` の8入力×2プロファイル | 診断なしで受理し、生成Cをビルド・実行。長さ・値渡し・評価順を検査し、終了値0、出力なし |
| `6.2` | 上記に加え `owned/missing-*` の3入力×2プロファイル | 未使用 import/型は `owned/plain` の開始版出力と全バイト一致。使用例は固定領域で作成・追加・長さ・容量・添字・解放を検査して実行 |

2.1 完了後から6.1までは `--through 2.1` を使い、6.2以降は `--through 6.2` を使う。それぞれの切替以前の差と、一覧にない入力の差は失敗する。全段階で観測の欠落・追加、終了値、標準出力、診断、ヘッダーを検査する。ヘッダーなしと空のヘッダーも区別する。診断は位置・件数・順序を含めてバイト比較する。

直接渡しの固定例では、渡したバイト列の長さを調べる。バイト列そのものの一致はタスク2.1の実行試験で確認する。開始版で直接渡し例は型不一致1件のみ、公開候補は未配置1件のみになることを確認した。評価順の例は独立したCの `mark` が `1→12→123` を記録し、既存の完全式の可変参照競合には依存しない。実行の期待値は元ソースとこの観測関数から定め、生成Cの測定から作らない。

## 固定物と結果

`start.json.gz` と `start.sha256` が追加の固定物である。入力・依存・観測・段階別台帳・採取元を含み、既存2群の固定物とあわせてハッシュを検証する。標準出力・標準エラー・ヘッダーは16進数で保存し、ヘッダーなしは `null` とする。以後の測定で期待値や段階を更新しない。

実行結果は `<群>.observations.json` に全バイト、`summary.json` に版のハッシュ・段階・観測数・全差分を保存する。将来の受理例と自己試験のCビルド・実行ログは `oracles/`、`oracle-controls/` 以下にある。時間切れは成功にしない。

自己試験は全記録の欠落・終了値・出力の1バイト変更・ヘッダーの有無を破壊し、群/観測の追加、段階外の変更、許可された入力とは別の入力の変更も検出する。実行 oracle には正常なCと、誤った終了値・余分な出力を返すCを通す。Python の `-O` は検査を無効にするため、既存比較器のガードにより拒否する。

初期採取と実測の証拠は `.kiro/specs/owned-string/verification.md` の1.2に記録する。

## 通常の CLI・ライブラリ（Task 6.2）

`cargo test --test owned_string -- --nocapture` は通常の `compile_program`・
`compile_program_with_header` と CLI（header の有無の両方）を検査する。
T1 の全保護境界を受理・拒否し、診断の文言・位置・件数・順序を両profileで固定する。
ローカルの同名型・関数、`string.cyt` の優先、読込失敗も再検査する。
単一入力の `compile_with_profile`、反復構文の再解析と内部I/O差替え経路も検査する。

固定領域・同梱ヒープ・固定領域ラッパーを同じ汎用関数に渡し、全6操作、
移動・返却・外側の構造体分解・defer・errdefer、読み出し・全体/部分文字列・
バイト列のC境界・走査・比較を両入口で実行する。固定領域は両profileで同じ
値と終了値になることを固定oracleで確認し、freestandingの生成Cに
ヒープ・標準入出力・ロケールへの依存を追加しない。

文書は `docs/LANGUAGE_SPEC.md` の4例、`docs/STD.md` の1例、README 両言語の各1例を
`owned-string-example` と `owned-string-result` から抽出する。固定した7つの識別子と
独立した出力・終了値・profile表を照合し、欠落・重複・未標識の例・結果改変を拒否する。
CLI・ライブラリそれぞれから全例を生成・実行する。出力例だけは hosted 専用で、
他は両profile。同一プロセスで各例を2回実行する。
各 `string.free` を1箇所ずつ除去し、残した `alloc.finish` で検出する変異版により、
通常例の解放（容量0、defer、errdeferを含む）を確かめる。停止は専用marker付きの
終了98だけを認め、任意の失敗やtimeoutを解放漏れ検出と取り違えない。

生成物は `CYTLUS_OWNED_STRING_RUN_ROOT`（未指定時は両OSとも
`target/owned-string-runtime`）以下の `public-docs-<pid>-<stamp>/` と
`public-operations-<pid>-<stamp>/` に保存する。`inputs/` に文書抽出元とmanifest、
`compilation/` に入力、CLI command・stdout・stderr・exit と library C/header/診断、
`cli/`・`library/` に入口ごとの再利用C、`execution-cli/`・`execution-library/` に
C構成ごとのcommand・build・run・負対照を残す。

```powershell
python tests/owned_string/docs.py --generated PUBLIC_DOCS/cli --output NEW_OUTPUT --cc "gcc -std=c99 -O0" --cc "clang -std=c23 -O2"
python tests/owned_string/docs.py --generated PUBLIC_DOCS/library --output NEW_OUTPUT_LIBRARY --cc "gcc -std=c11 -O2"
python tests/owned_string/run.py --generated PUBLIC_OPERATIONS/cli --output NEW_OPERATIONS --cc "gcc -std=c99 -O0"
python tests/owned_string/run.py --generated PUBLIC_OPERATIONS/library --output NEW_OPERATIONS_LIBRARY --cc "clang -std=c23 -O2"
```

既定のC構成は既存 `runtime.py` と同じ。`CYTLUS_ALLOCATOR_CC` も同じく使える。
既存の `tests/allocator/docs.py` のmarkerと試験対象は変えない。
内部の同梱ソース差替えは異常系・内部観測試験に残し、有効/無効の切替には使わない。

## 全構成の明示実行（Task 6.3）

標準検証とCIの `cargo test` は、既存の内部試験と `tests/owned_string.rs` を実行する。
全構成のC行列は別に直列実行し、compactの成功と区別する。軽量な集約契約試験だけを
同じRust統合試験から呼ぶため、標準検証のC構成数は増やさない。

`matrix.py` は `CYTLUS_OWNED_STRING_RUN_ROOT` に保存した生成物を再利用する。
内部14群、文書と公開操作のCLI・library各1群、復号1群の計19群について、
入力×profile×明示したC構成を実行前に `plan.json` へ書き出す。
1構成あたり、内部303、文書56、公開操作6、復号54の合計419実行。
復号は各profileで正常10境界をまとめた1実行と不正26入力を別々に実行し、
終了0、hostedの停止86、freestandingのhandler停止87を区別する。
既存の復号harnessと固定したバイト列を使い、各読み取りを保護ページの直前で試す。

```powershell
python3 tests/owned_string/matrix.py --generated SAVED_GENERATION_ROOT --output NEW_OUTPUT --cc "gcc -std=c99 -O0" --cc "clang -std=c23 -O2"
python3 -B tests/owned_string/test_matrix.py
```

`--cc` は必須で、各構成を1回ずつ指定する。同じ構成の重複、生成群の欠落・重複、
入力ファイルの欠落を拒否し、構成の自動検出や失敗した構成の除外は行わない。
親ディレクトリには各群の生成を1組だけ置く。再採取した世代を混ぜず、
複数世代があるときは採用する生成物だけを別の親ディレクトリへコピーする。
出力先は未作成のパスを指定し、失敗時の証拠も上書きしない。

実行側でPATHと必要なMSVC環境を設定し、次の各環境を分けて呼ぶ。

| 環境 | 明示する構成 |
|---|---|
| Windows ucrt64 | GCC・Clangそれぞれ `-std=c99/c11/c17/c23` × `-O0/-O2`（16） |
| Windows clang64 | Clangの同じ8構成 |
| Windows MSVC | `cl /std:c11/c17 /Od` と `/O2`（4） |
| Windows clang64 sanitizer | Clangの `-std=c99` × `-O0/-O2` × ASan/UBSan（4） |
| WSL Ubuntu | GCC・Clangの同じ16構成と、両方のC99 × O0/O2 × ASan/UBSan（8構成） |

表中の `/` は選択肢を表す。たとえばMSVCは `--cc "cl /std:c11 /Od"`、
ASanは `--cc "clang -std=c99 -O0 -fsanitize=address -fno-omit-frame-pointer"`、
UBSanは `--cc "clang -std=c99 -O2 -fsanitize=undefined -fno-sanitize-recover=all"`。
全56構成は23,464実行となる。sanitizerの報告は標準エラーの不一致として失敗する。

`groups.json` は各runnerのcommand・終了値・timeout・成否を、
`observations.json` は入力・profile・構成・全出力を記録する。
各群の下にビルドと実行の完全ログが残る。内部14群の負対照は通常のRust試験で、文書・公開操作の負対照は各runnerで実行する。
`summary.json` が `passed: true` になるには、予定した組が過不足なく1回ずつ揃い、
各群の固定oracleによる検査が成功し、起動失敗とtimeoutがないことが必要。
集約失敗時は成功実行数を0に保ち、取得済みの行数を `observed`、成功群数を
`successful_groups` に分けて残す。結果が欠けた群や失敗は成功件数に含めない。

固定比較は両OSで `compat.py <compiler> --through 6.2 --scratch NEW_SCRATCH` を使う。
6.3は新たな挙動切替を追加しないため、比較器の最新段階6.2を指定する。
標準検証は `pwsh -NoProfile -File tests/run_compact.ps1` を単独で実行する。
版、コンパイラ・runner・入力のハッシュ、環境、コマンドと終了値は実行記録に結び付ける。
