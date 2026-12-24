# 公開前の生成 C 実行試験

試験専用の入口から `src/stdlib/string.cyt` 本体に `declarations.cyt` の試験用コードを加えて読み込み、型検査・C生成・実行を行う。`entry.cyt` の固定領域の操作、`driver.c`、`expectations.json` は公開後も共用する。String の各操作の追加時には入力・ドライバー・期待を明示して拡張する。

```powershell
$env:CYTLUS_OWNED_STRING_RUN_ROOT = '<新しい証拠保存先の親>'
cargo test --lib generated_c_executes_with_fixed_oracles_before_publication -- --nocapture
python3 tests/owned_string/runtime.py --self-test-only --output <未作成の出力先>
```

Rust 試験は実行ごとに PID・時刻で一意のディレクトリを作り、入力・試験宣言・Cドライバー・固定期待を保存する。`resolve_with_test_string` と `compile_loaded` で両プロファイルを生成し、Python ランナーで C の翻訳と実行を行う。Python は `CYTLUS_TEST_PYTHON`、未指定時は `python3` を使う。標準ライブラリ以外の依存はない。

既定構成は利用可能な GCC・Clang の C99 × O0/O2。`CYTLUS_ALLOCATOR_CC` または繰り返し指定できる `--cc` で変更する（例: `--cc "gcc -std=c17 -O2"`、`--cc "cl /std:c11 /O2"`）。指定構成の失敗は省略せず失敗として記録する。CLI と同様、各 profile の生成Cは別ファイルに保存する。

```powershell
python3 tests/owned_string/runtime.py --generated <Rust試験が保存したディレクトリ> --output <未作成の出力先> --self-test
# Task 6.2 で同梱 string を公開した後:
python3 tests/owned_string/runtime.py --compiler <cytlusc> --output <未作成の出力先> --self-test
```

公開後のライブラリ試験でも同じ `entry.cyt` を `InMemoryModuleSource` の `main.cyt` として読み、`compile_program("main.cyt", &sources, profile)` の戻り値を `hosted.c` / `freestanding.c` に保存すれば `--generated` を使える。`driver.c` と `expectations.json` も同じディレクトリに置く。`declarations.cyt` は公開前専用で、通常入口では配置しない。現在の CLI に `--compiler` を使うと、未配置の string の診断により失敗する。

正常例は4バイトを A〜D にして添字2（67）を読み、free・finish 後に同一プロセスで再度確保して添字0（65）を読む。各回の長さ4・後始末後の印9も C の `note` から出力する。終了値は7、stdout は `4 67 9 4 65 9 `、stderr は空で固定する。生成Cから期待を作らない。

範囲外例は外部から添字4を渡し、長さ4を出力した後に停止する。hosted は実際の `abort()` から発生する SIGABRT を C ドライバーで印 `hosted-abort` と終了98へ変換する。freestanding は `cytlus_trap_handler` の印 `freestanding-handler` と終了99を検査する。終了値・stdout・stderr の全バイトが一致しなければ失敗する。任意の非ゼロ終了、シグナル、起動失敗、時間切れを停止成功としない。C翻訳は120秒、各実行は10秒で打ち切る。

出力先は既存の場合拒否する。各構成・profile・case の入力C、ドライバー、翻訳/実行コマンド、時間切れ、終了値、stdout/stderr は個別のフォルダーに残し、失敗時も `builds.json` / `observations.json` / `summary.json` へ保存する。元のCytlus入力は Rust 試験の親ディレクトリ、CLI 入力は `cli-input` に保存する。

`--self-test` は exit0、任意のexit2、印なしのexit98、時間切れ、起動失敗を実際に実行して拒否を確認する。さらに観測の欠落・追加と終了値/出力/診断の期待改変を拒否し、固定期待ファイルの1バイト変更も SHA-256 の固定値で検出する。全構成×2 profile×2 case の直積と照合するため、試験が実行を欠落させても成功しない。負対照の入力・結果も保存する。Python の最適化モードでも検査を省略しない。
