# 読み取り専用スライス引数の検証記録

## 機能全体の判定

2026-11-28、`5a7842e075f1f87182bed118d0d7124d35bf00e8` の独立レビューでローカルの `FEATURE_GO` を確認した。全7タスクが完了し、4節19項目について型検査・借用元・評価順・生成Cを実装と実行結果に照合した。未解決の阻害事項は0件。要件・設計・タスクの人間による正式承認とリリースは保留中である。

標準検証は14群すべて成功した。両プロファイルとGCC・Clangを組み合わせた専用テスト68実行、文書例8実行、開始版とのCLI比較620組の保存結果が対象版と一致した。freestandingの実行結果は、生成したオブジェクトをホスト側の観測プログラムとリンクして取得した。

## Task 7の検証時点

検証対象は`spec/readonly-array-slices`の`66f0f7001363570823d8b3304c7fcac85b5cb0ac`と、Task 7の未コミットの文書・文書例検証器である。実装開始版は`4afe3f5273c423cea2320e55651f42321edf42e5`。作業場所は`target/wt-readonly-array-slices`。

Task 7はコンパイラの振る舞いを変更しないため、実装前のREDは対象外。文書から実際に抽出した例のコンパイル・実行、既存例の回帰確認、開始版とのCLI比較、標準検証を行う。

Task 7の作業者による検証完了時点の記録であり、feature全体の独立レビュー・完了記録に先立つ。この記録自体は`FEATURE_GO`や人間の正式承認を付与しない。この時点の`spec.json`のrequirements・design・tasksは仮承認で、`human_reviewed`はすべて`false`だった。Task 7の作業者はチェックボックスと承認状態を変更していない。

Task 7の引渡し時点では差分は未コミット・未push。PR、merge、release、配布物はこの作業では作成していない。2026-11-28の親controllerによる`git ls-remote --heads origin refs/heads/main refs/heads/spec/readonly-array-slices refs/heads/spec/let-else`の照会時点では、mainは`4afe3f5`、let-elseは`d6dca0c`で、スライス用のremote headは存在しなかった。この照会結果は引渡し時点の公開状態を示し、その後の更新を表すものではない。

## 再現手順と証拠

Windows、PowerShell、Python、Cargoを使用。今回のCコンパイラはGCC 16.2.0とClang 23.1.3、`cccc`は1.8.0。文書例はC11、`-pedantic-errors -Wall -Wextra -Werror -O2`で検証する。freestandingの生成Cは`-ffreestanding -fno-builtin`を付けてobject化し、停止を観測するCハーネスとリンクする。OSなしの実機起動を検証したものではない。

worktree rootから実行する。`pwsh`、Python 3、Cargo、GCC、Clang、`cccc`がPATHから解決できることを前提とする。各検証群は直列に実行する。文書例の出力先と互換比較のrun出力先には未作成のディレクトリを指定する。

今回の比較はTask 1で構築した開始版binaryと、同じ入力・binaryのハッシュに対応する`compat-baseline`キャッシュを再利用した。クリーンcheckoutでは、開始版commitがローカルGitに存在する状態で次の手順でbinaryを用意できる。比較器はキャッシュがなければ作成し、あれば入力・binary・検証器の同一性を検証して再利用する。

```powershell
$sliceBaseline = 'target/test-logs/readonly-array-slices-task1'
if (!(Test-Path "$sliceBaseline/start-source/target/debug/cytlusc.exe")) {
    New-Item -ItemType Directory -Force "$sliceBaseline/start-source" | Out-Null
    git archive --format=tar --output="$sliceBaseline/start.tar" 4afe3f5273c423cea2320e55651f42321edf42e5
    tar -xf "$sliceBaseline/start.tar" -C "$sliceBaseline/start-source"
    cargo build --locked --manifest-path "$sliceBaseline/start-source/Cargo.toml" --target-dir "$sliceBaseline/start-source/target" --bin cytlusc
}
cargo build --locked --target-dir target --bin cytlusc
python tests/readonly_array_slices/docs.py target/debug/cytlusc.exe target/test-logs/readonly-array-slices-task7/docs-final-hash
python tests/references/docs.py
cccc --no-cache tests/readonly_array_slices/docs.py tests/readonly_array_slices/docs-harness.c
cccc --no-cache --table tests/readonly_array_slices/docs.py tests/readonly_array_slices/docs-harness.c
pwsh -NoProfile -File tests/run_compact.ps1
python tests/readonly_array_slices/compat.py target/test-logs/readonly-array-slices-task1/start-source/target/debug/cytlusc.exe target/debug/cytlusc.exe target/test-logs/readonly-array-slices-task1 target/test-logs/readonly-array-slices-task7/compatibility --negative-controls
```

Task 7のログは`target/test-logs/readonly-array-slices-task7/`。`checks.json`に実行コマンドと終了コード、`source-before.json`と`source-after.json`に対象revisionとRustソース・既存テスト・Cargo入力のSHA-256を残す。文書例検証器は文書・検証器・ハーネス・コンパイラのSHA-256、抽出した`.cyt`、生成C、各コマンドの引数・終了コード・stdout・stderrを保存し、検証中に入力が変化していないことも確認する。

### 今回の実測

- build: 終了コード0。
- 文書例: 最終文書ハッシュで成功1例、拒否4例、停止1例。両プロファイルで12回コンパイルし、GCC/Clangで8回実行して失敗0、終了コード0。証拠は`docs-final-hash/`。各例の直後から次のマーカーまでの説明と診断文を照合し、作業用文書で診断文2件を交換すると検出できた。診断文字列1文字の改変と診断列の改変もそれぞれ検出した。証拠は`docs-swap-negative-control.json`と`docs-negative-controls.json`。
- 既存の`tests/references/docs.py`: 終了コード0。成功1例をGCC/Clangで実行し、拒否2例を確認。従来の参照節のCytlusブロック3個は保持した。
- 複雑度: 最終版は終了コード0、2ファイル・8関数、parse error 0。最大は`docs.py::check`の認知的複雑度16、循環的複雑度11。新規ファイルのためTask 7開始前の値は存在しない。例ごとの診断対応を追加したレビュー修正では、同じファイル・設定・cccc 1.8.0で`extract`が認知3→9、循環4→7となった。証拠は`cccc.stdout.log`と`cccc-final.stdout.log`、tableも保存した。数値のみを理由に処理を分割していない。
- 最終互換比較: 終了コード0、620組すべてで終了コード・生成C/stdout・stderrが開始版と一致。開始版で受理558、拒否62。生成C改変・入力欠落・入力ハッシュ不一致のnegative controlは3/3検出。証拠は`compatibility/summary.json`と`compatibility.stdout.log`。
- 標準検証: 1回実行し14/14群成功、全群の終了コード0、失敗・ignored・skipは0。内訳は次表。証拠は`compact.stdout.log`と`target/test-logs/20261127T174641460Z-6f5bf09e1f3b4d4d987e23b6b01f7680/`内の完全な各群ログ。

| 群 | 成功数 | 失敗 / ignored・skip | 終了コード |
|---|---:|---:|---:|
| rust | 1948 | 0 / 0 | 0 |
| snapshot | 124 | 0 / 0 | 0 |
| arith | 9564 | 0 / 0 | 0 |
| gcc-e2e | 124 | 0 / 0 | 0 |
| clang-e2e | 124 | 0 / 0 | 0 |
| gcc-e2e-o2 | 124 | 0 / 0 | 0 |
| clang-e2e-o2 | 124 | 0 / 0 | 0 |
| gcc-e2e-c23 | 1 | 0 / 0 | 0 |
| clang-e2e-c23 | 1 | 0 / 0 | 0 |
| contract | 1 | 0 / 0 | 0 |
| order-contract | 142 | 0 / 0 | 0 |
| order | 4 | 0 / 0 | 0 |
| float | 18 | 0 / 0 | 0 |
| float-release | 55 | 0 / 0 | 0 |

標準検証のC23 E2E群は既存の`25_*`だけを対象とする名前衝突の確認で、全corpusのC23実行ではない。文書例の実行はC11。floatの18件は16構成と独立した2件のFMA校正である。

最終`docs/LANGUAGE_SPEC.md`のSHA-256は`d87a959a8a52ccf9bc6454f4a9b6132f306f4f31c641487a76be559f1f034005`。実行コンパイラは`517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。`source-after.json`の`unchanged: true`で、標準検証・互換比較の前後にRustソース・既存テスト・Cargo入力が一致したことを確認した。文書の読者レビューと例検証器の修正はコンパイラ入力を変更しないため、標準検証は重複実行していない。

標準検証のRust群で動く専用runtime検証は、既存の固定出力先`readonly-array-slices-task6/runtime/`を使う。今回の実行結果を`readonly-array-slices-task7/runtime-from-compact/`にも保存した。Task 6の以前の結果と混同しない。

### 文書例の期待値

期待値は生成Cから作らず、Cytlusの式と境界条件から決めた。

| 例のID | 期待する観測 |
|---|---|
| `lengths` | 末尾7と5を足し、呼び出し後に更新した9を足して21を引く。終了0、出力なし。`len`を`i64`へ代入でき、`&xs`で転送できる。 |
| `value` | 終了1、C出力なし、実引数の4行17列に`reference parameter requires an explicit reference argument with matching access`を1件。 |
| `write` | 終了1、C出力なし、1行25列に``cannot assign to a field or element of parameter `xs`; parameters are immutable``を1件。 |
| `negative` | 終了1、C出力なし、1行41列に``slice index `-1` cannot be negative``を1件。 |
| `save` | 終了1、C出力なし、1行35列に`a slice parameter cannot be used as a value`を1件。 |
| `bounds` | 長さ2に対する添字2はコンパイル成功後に停止。hostedはSIGABRTの観測ハーネスが`CYTLUS_ABORT`を1回出し終了43、freestandingはhandlerが`CYTLUS_TRAP`を1回出し終了42。これは観測用ハーネスの終了値であり、言語の固定終了値ではない。 |

## 全19受入基準との対応

以下のRustテストは今回の標準検証の`rust`群で実行した。`S`は`src/semantic/readonly_array_slices.rs`、`I`は`tests/readonly_array_slices.rs`、`R`は`tests/readonly_array_slices/runtime.cyt`と`runtime.py`、`D`は`tests/readonly_array_slices/docs.py`を指す。番号は`requirements.md`の元の節番号である。

| 要件 | 具体的なfixture・assertion・実行 |
|---|---|
| 1.1 | Sの`slice_signatures_preserve_concrete_elements_and_shared_passing`で配列・タプル・struct・enumを含む要素型を照合。Iの`slice_declarations_compile_through_the_public_entry`、`invalid_slice_declarations_report_at_the_declaration`、`concrete_calls_cannot_erase_slice_element_parameter_dependencies`で具体型を受理し、型仮引数依存・不正な要素型を宣言位置で拒否。`slice_element_visibility_is_checked_inside_aggregates_and_type_arguments`で公開型も検査。`src/codegen/slice_type_tests.rs::slice_type_definitions_follow_complete_elements_and_share_value_signatures`でGCC/Clangの構文検査も実行。 |
| 1.2 | Rの`values`で長さ2/3、値・共有/可変固定長参照・構造体の配列型field・行を渡して結果103。Dの`lengths`でも異なる長さを同じ関数へ渡す。 |
| 1.3 | Rの`forward`の再帰、`slice_module.relay`、具体化した`generic`を`values`の結果103に含める。Dの`relay`も同じ範囲の末尾7/5を読む。 |
| 1.4 | Sの`slice_use_errors_do_not_cascade_in_unused_or_generic_bodies`で値・`&mut`・一時配列/関数結果・文字列・要素不一致を1件の位置付き診断にする。Iで公開compile失敗、Dの`value`で両CLIプロファイルのC出力なしを確認。 |
| 1.5 | Iの`slice_borrows_capture_descriptors_and_original_storage`で元配列への型付きアドレス、長さ2、記述子の一時領域を確認し、配列全体の一時コピー・`malloc`・`memcpy`を禁止。Rでも両生成Cに動的確保/コピー関数がないことを検査。 |
| 2.1 | Sの`slice_element_fields_are_shared_and_length_is_i64`で`len`を`i32`に代入すると型不一致。Dの`lengths`で`i64`へ代入し、呼び出し別の長さを使って末尾を読む。 |
| 2.2 | Rの`projections`でstructのfield、内側固定長配列、具体型`Box<str>`、`str`要素の連鎖を読み結果163。`bound_values`は定数/符号付き/符号なしで末尾を読み結果9。 |
| 2.3 | Iの`invalid_slice_uses_report_source_errors_in_both_profiles`で負定数・boolを拒否。Dの`negative`でCLIの行列・正確なメッセージ・終了1・C出力なしも照合。 |
| 2.4 | Rの`trap_signed`、`trap_unsigned`、`trap_equal`、`trap_huge_constant`、`trap_reference_huge`で動的負数・長さと等しい定数・最大u64を停止させる。Dの`bounds`も非負定数の呼び出し別検査を実行。 |
| 2.5 | Rの`effects`が`O1`から`O5`の順に各1回、結果22。`trap_outer`と`trap_argument`は`O1`だけを出して停止し後続の印を出さない。`trap_projection`、`trap_constant_nested`、`trap_deferred`、`trap_generic`も専用oracleで検査。評価計画テストは`src/semantic/evaluation.rs`の`slice_plan_*`3件。 |
| 3.1 | Sの`slice_element_fields_are_shared_and_length_is_i64`と`slice_use_errors_do_not_cascade_in_unused_or_generic_bodies`で本体・長さ・要素・fieldの代入/可変借用を拒否。IとDの`write`でも公開入口/CLIの失敗を確認。 |
| 3.2 | Rの`projected`、`trap_shared`、`reference_huge`で`&xs[i]`とfield/内側要素の共有借用を元の場所から行い、借用前の境界停止も検査。 |
| 3.3 | Sの`slice_borrows_obey_original_path_overlap_rules`で全配列と要素の共有/可変の重なり、異なる行、呼び出し終了後の更新を検査。Rの`overlap`とDの`lengths`で共有読取りと終了後更新を実行。 |
| 3.4 | Sの`slice_use_errors_do_not_cascade_in_unused_or_generic_bodies`でlet/tuple/struct/return/値引数を未使用通常・汎用本体の両方で拒否。Iで誤りがC生成へ進まないことを確認、Dの`save`で両CLI診断を照合。 |
| 3.5 | Iの`invalid_slice_declarations_report_at_the_declaration`、`bare_nested_and_malformed_arrays_keep_the_old_syntax_diagnostics`で`&mut [T]`、裸の`[T]`、extern/export、保存/返却位置を拒否。 |
| 4.1 | `compat.py`が開始版と現行版へ同じ620入力/profile組を渡し、終了コード・生成C/stdout・stderrをバイト比較。固定長参照の長さ不一致、値引数、ジェネリック、評価順、文字列、型構文エラーを含む。受理/拒否と作業用入力改変のnegative controlも実行する。 |
| 4.2 | Rの4成功/13停止caseをhosted/freestanding×GCC/Clangで計68回実行。hostedのabortとfreestandingのhandlerを別マーカー/終了値で観測。Dも両プロファイルで実行。 |
| 4.3 | `docs/LANGUAGE_SPEC.md`のマーカー付き6ブロックをDが直接抽出。ブロック数/ID、記載診断、正確な位置、成功・停止・拒否を確認。受理と停止はGCC/Clangで実行。 |
| 4.4 | R・D・S・Iを上記の境界ごとに併用。runtimeの期待値はCytlusの演算と副作用の順序から独立に固定し、最大u64/二段添字/転送/重なり/持ち出しの拒否も含める。 |

## 設計の変更対象と実際の配置

`design.md`の「要件との対応と検証」を上表へ展開した。設計のFile Structure Planからの配置差は次のとおり。

- 型構文・型・通常/汎用シグネチャは計画どおり`types.rs`、parser群、`semantic.rs`、`semantic/generic_types*`群へ反映した。具体要素の再帰走査では追加で`generic_types/growth.rs`、汎用本体の評価計画では`generic_types/functions/worklist.rs`とそのテストも変更した。
- 借用・使用文脈は既存の`semantic.rs`、`semantic/typing.rs`に統合し、専用テストを`semantic/readonly_array_slices.rs`へ置いた。計画に挙げた`references.rs`、`scopes.rs`、`moves/flow.rs`、`semantic/tagged_unions.rs`は変更せず、既存の場所と共有借用の経路を利用した。
- 評価計画と整合検査は`semantic/evaluation.rs`、`types.rs`に加え、`validated.rs`も変更した。誤ったcapture形式・storage型・境界検査欠落を`slice_plan_validation_rejects_wrong_capture_kind_storage_and_missing_checks`で拒否する。
- 完全型・到達可能性・生成名は`struct_graph.rs`、`reachability.rs`、`cnames.rs`。C描画は`codegen.rs`、`codegen/sequencing.rs`、`codegen/bounds.rs`。専用テストは追加の`codegen/slice_type_tests.rs`。`runtime.rs`は変更せず、停止入口を再利用した。
- 利用例・CLI・runtime検証は予定の`docs/LANGUAGE_SPEC.md`、`tests/readonly_array_slices.rs`、`tests/readonly_array_slices/`に配置した。文書検証器は`docs.py`と`docs-harness.c`を追加した。

## 文書と実装の食い違いへの対応

- `docs/LANGUAGE_SPEC.md`の固定長配列境界検査の対象外に「スライス」が残っていた。可変長の所有配列を対象外として残し、読み取り専用スライス引数の節へ誘導した。for-eachのスライス除外は現在も正しいため維持した。
- `.kiro/steering/tech.md`の「sliceは未実装」、`product.md`の「sliceは未定」を、通常関数で固定長配列全体を借りる読み取り専用引数と境界検査の実装済み範囲へ更新し、正式承認保留を明記した。
- `.kiro/steering/roadmap.md`のslice寿命の未決定事項を、再確保があり得る将来の所有配列に限定した。過去の検討記録`ownership-review.md`は変更していない。
- 日本語の読者レビューに基づき「配列のfield」を構造体の配列型フィールドと明示し、要素型の列挙には`i32`・`str`などの具体型も含むことを明示した。コード・診断・承認対象文書は変更していない。
