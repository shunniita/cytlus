# allocator 検証記録

## 1.1 検証環境と開始版（2026-12-24）

開始版は `c744bdf`。PR #20 の統合 `e540ef5` と、その後の診断の重複の修正 `f3aeb93` を含む。Windows は作業ツリーで、WSL は `git archive c744bdf` を展開した `~/src/alloc-start2` で、それぞれ `cargo build --locked --bin cytlusc` を実行した。

証拠は `%USERPROFILE%/AI-Temp/work/allocator-impl-1798065489886/t11/` にあり、後続タスクでも使う。

| 保存物 | SHA-256 |
|---|---|
| `windows/cytlusc-start.exe` | `bc1083419727d395b838aeffb578bb6b8fbe9e0e85ed32d806a5bfe0bcdb2f77` |
| `wsl-ubuntu/archive/cytlusc-start` | `dc23af16fea41a8c66feda3ac49afcfcb156fd9723694c8a8efc4413a4b64c2c` |

WSL の版は2回続けて作り直し、同じハッシュになることを確かめた。`wsl-ubuntu/` 直下の `cytlusc-start` は、別の処理が作業ツリーから作った版で上書きされたため使わない。

| ツール | Windows 11 | WSL Ubuntu 26.04.1 |
|---|---|---|
| Rust / Cargo | 1.100.1 | 1.100.1 |
| Python | 3.14.7 | 3.14.4 |
| PowerShell | 7.7.1 | 7.7.0 |
| GCC | ucrt64 16.2.0 | 14.3.0 |
| Clang | ucrt64・clang64 23.1.6 | 18.1.8 |
| MSVC | 19.44.35230 | 対象外 |

正しい入力と、意図的に違反する入力の両方で検出器を確かめた。

| 構成 | AddressSanitizer | UndefinedBehaviorSanitizer |
|---|---|---|
| Windows clang64 Clang | 使える | 使える |
| Windows ucrt64 GCC・Clang | 使えない（ライブラリ不足） | GCC は使えない。Clang は正しい入力だけ動き、違反の検出には使えない |
| Windows MSVC | 使えない（`clang_rt.asan_static_runtime_thunk-x86_64.lib` がない） | 対象外 |
| WSL GCC・Clang | 使える | 使える |

両環境と両プロファイルで次を確かめた。

- 範囲の開始・終了で所有元を移動する式は、関数とメソッド、共有と可変の8通りすべてで `use of moved value` になる。
- 要素の可変借用と `.len` を同じ式に書いた3通りは受理され、hosted 版を GCC・Clang でビルドして終了値0になる。

Windows の `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --all-targets` は終了値0。試験が呼ぶ `python` には実体のある Python を PATH の先頭に置く必要がある。

## 1.2 既存入力の比較範囲（2026-12-24）

[固定比較](../../../tests/allocator/README.md)を追加した。開始版の記録 `tests/allocator/compat/start.json.gz` は `51c7ff0` の入力を Windows の開始版に渡して作り、比較の前に SHA-256 を照合する。値は `735a040ac39f6c3d7c3705922dfe0b5a33e5a329cb562b23944bc1058ec1b4f3`。

| 実行 | 結果 |
|---|---|
| 開始版との比較（Windows） | 13,590観測、差分0 |
| 開始版との比較（WSL、Linux 用の開始版） | 13,590観測、差分0 |
| 自己試験 | 追加した記録に45,350件、固定済みの記録に9,847件の欠測・終了値の変更・1バイトの変更を与え、すべて検出 |

固定済みの比較は `STD/007.cyt` の2観測だけを一部の文字列で判定する。この入力は開始版の全バイトも追加の記録に入れた。ログは `t12/` にある。

## 段階ごとの標準検証

`tests/run_compact.ps1` を単独で実行し、全32段が成功した。

| 段階 | 対象 | ログ |
|---|---|---|
| 2.4 | `dd1b5dd` | `t24/run_compact.log` |
| 3.3 | `fe7965f` | `t33/run_compact.log` |
| 4.6 | `acb95c0` | `t46/run_compact.log` |
| 6.3 | `30a9700` | `t63/run_compact.log` |

6.3 の1回目（`t63/run_compact-attempt1.log`）は、`rust` 段で `tests/move_types.rs` の2件がファイルの書き込み時に `PermissionDenied` になり失敗した。この試験は変更していない。原因は特定できていない。ほかの処理を止めて全体をやり直し、成功した。

各タスクは、実装とは別のエージェントが差分と証拠を確かめて承認した。差し戻しは5件で、すべて直して再確認した。内訳は、6.3 の標準検証の失敗、固定比較の2観測の見落としと開始版の記録、freestanding でのヒープ参照の重複診断、未使用になった試験用関数、秘密の消し方の説明。

## 6.2 既存プログラムとの比較（2026-12-24）

対象は `db0a99f`。`--published` を付け、同梱版の公開で意味が変わる2入力（4観測）だけを除いて比べた。

| 環境 | コンパイラの SHA-256 | 結果 |
|---|---|---|
| Windows | `fe372b4d67af221e7f6f3732257113535475c7a343ee4e7bc54238b5e831d232` | 13,590観測の実行、差分0 |
| WSL Ubuntu | `f89ecfbefa96934f75e03cf13a878105deafea561405333c0900ada173178515` | 13,590観測の実行、差分0 |

ローカルの `alloc.cyt` と、同梱版と同じ名前の型・関数・メソッド・変数を使う入力も一致した。自己試験の負の対照もすべて検出した。ログは `t62/` にある。

`import alloc;` を書いて使わない場合、生成 C に `alloc` の型や関数は現れない。ただし、利用者の汎用構造体に付く通し番号は変わることがある。

## 6.3 全構成（2026-12-24）

`tests/allocator/run.py` は、C を実行する試験21件と文書の例を構成ごとに動かす。試験や生成した C の数がほかの構成より少なければ失敗とし、使えない構成は成功に数えない。

| 構成 | Windows | WSL Ubuntu |
|---|---|---|
| GCC（C99・C11・C17・C23 × O0・O2） | 8構成成功 | 8構成成功 |
| Clang（同上） | 8構成成功 | 8構成成功 |
| MSVC（C11・C17 × `/Od`・`/O2`） | 4構成成功 | 対象外 |
| Clang の AddressSanitizer・UndefinedBehaviorSanitizer（O0・O2） | 4構成成功 | 4構成成功 |
| GCC の AddressSanitizer・UndefinedBehaviorSanitizer（O0・O2） | 使えない（ライブラリ不足） | 4構成成功 |
| MSVC の AddressSanitizer | 使えない（ライブラリ不足） | 対象外 |

- サニタイザーの負の対照は、Windows の4件と WSL の8件をすべて検出した。
- 生成 C から、範囲・確保元・使用中・生存数・負の長さ・容量・`size_t` の各検査とゼロ初期化を1つずつ外した。どれを外しても試験が失敗した。
- 自分でサニタイザーを設定する試験は、どの構成でも除き、`cargo test` で動かす。サニタイザーを付けた構成では、シンボル一覧を調べる試験も除く。

ログは `t63/windows/` と `t63/wsl/` にある。

### 要件ごとの証拠

試験は `tests/allocator.rs` と `tests/allocator/`（以下「統合」）、`src/semantic/allocator/tests*`（「意味解析」）、`src/codegen/allocator/`（「生成」）にある。

| 要件 | 証拠 |
|---|---|
| 1.1、1.2 | 統合 `one_generic_body_serves_every_allocator_and_forwards_it`、`wrappers_forward_each_call_once_to_the_same_source` |
| 1.3、1.5、6.1、6.3 | 統合 `wrappers_forward_each_call_once_to_the_same_source`（呼び出し回数、同じ確保元、切り替えなし） |
| 1.4、5.4、7.16 | 統合 `c_returns_and_raw_addresses_cannot_become_blocks`、`sealed_values_*` の3件 |
| 1.6 | 統合 `allocator_arguments_cannot_be_omitted` |
| 2.1〜2.4、3.1、3.2、3.4〜3.7 | 生成 `every_operation_agrees_with_the_reference_model`（固定領域）、`recorded_memory_functions_see_only_the_required_calls`（ヒープ） |
| 3.3 | 統合 `blocks_and_fixed_values_move_and_leak_like_other_owned_values` |
| 3.8 | 生成 `recorded_memory_functions_see_only_the_required_calls`（縮小の失敗を注入） |
| 4.1、4.2、4.9、4.10 | 意味解析 `slices.rs`、生成 `bytes_are_read_and_written_in_order_through_every_path`、統合 `borrowed_bytes_and_bounds_stops_behave_in_whole_programs` |
| 4.3、4.4、4.13 | 意味解析 `conflicts.rs` |
| 4.5〜4.8、4.14〜4.16 | 意味解析 `access.rs`、`slices.rs`、生成 `bytes.rs` |
| 4.11、4.12 | 生成 `an_index_or_endpoint_outside_the_block_stops_before_anything_else_runs`、`a_whole_block_is_lent_from_one_captured_place`、意味解析 `places_and_endpoints_are_planned_once_from_the_left` |
| 5.1〜5.3、5.6、5.7、7.17、7.23 | 統合 `ownership.rs`、`cleanup_runs_in_order_and_every_call_from_c_gets_the_whole_region` |
| 5.5、7.20〜7.22、7.24、7.25 | 統合 `cleanup_runs_in_order_and_every_call_from_c_gets_the_whole_region` |
| 5.8 | 統合 `documented_examples_run_and_release_every_block` |
| 5.9 | 統合 `the_heap_alone_and_beside_a_fixed_region_runs_without_extra_c` |
| 6.2 | 統合 `a_mismatched_source_stops_before_either_side_changes`、生成 `the_shared_prologue_stops_once_before_any_state_changes` |
| 6.4〜6.6 | 生成 `every_operation_agrees_with_the_reference_model`、統合 `a_fixed_region_behaves_the_same_in_both_profiles` |
| 7.1 | 統合 `the_heap_alone_and_beside_a_fixed_region_runs_without_extra_c`、`the_cli_and_the_library_generate_the_same_c_and_header` |
| 7.2 | 統合 `freestanding_reports_each_heap_reference_where_it_appears`、`rejected_programs_report_the_same_diagnostics_and_write_nothing` |
| 7.3 | 統合 `a_fixed_region_behaves_the_same_in_both_profiles`、`a_fixed_region_alone_needs_no_heap_or_library` |
| 7.4〜7.6、7.10〜7.12、7.14、7.15、7.19 | 生成 `every_operation_agrees_with_the_reference_model`（設計 T2 の5つの操作列と、小容量で到達できる全状態） |
| 7.7、7.13 | 統合 `capacities_outside_the_array_length_range_are_rejected_once`、`the_storage_has_no_name_and_the_allocator_is_not_an_array` |
| 7.8 | 統合 `a_fixed_region_behaves_the_same_in_both_profiles`（移動後の継続使用） |
| 7.9 | 統合 `lifetime.rs`（ループ、再帰、具体化、C からの再入）、`a_returning_trap_handler_is_called_once_and_nothing_follows` |
| 7.18 | 統合 `capacities_outside_the_array_length_range_are_rejected_once` |
| 8.1 | 6.2 の固定比較 |
| 8.2 | 6.2 の固定比較、統合 `a_local_file_wins_over_the_bundled_module_whatever_its_display_path`、`unrelated_types_with_the_same_names_stay_ordinary` |

### 確かめていないこと

- 狭い `size_t` は `SIZE_MAX` を置き換えて動かした。32ビット向けは警告なしで翻訳できることだけを確かめ、実行はしていない。
- MSVC の freestanding 出力は、相当するオプションがないため `/GS-` だけを付けて翻訳した。
- AddressSanitizer の漏れ検出は使っていない。停止の試験が意図してブロックを残すためで、漏れは `malloc` と `free` の回数で確かめた。
