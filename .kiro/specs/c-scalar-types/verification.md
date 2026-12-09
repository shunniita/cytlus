# 機能全体の検証

対象は `bad2bc8d`（タスク1.1〜6.3の実装後）。各タスクの実装とレビューの記録は tasks.md の Implementation Notes にある。ログは `target/test-logs/c-scalar-types-impl/` に置いた。

## Windowsの標準検証

`pwsh -NoProfile -File tests/run_compact.ps1` を回した（ログは `run-compact-bad2bc8d.log`）。`float`・`float-release`・`msvc-float` 以外の全段が成功した。

| 段 | 結果 |
|---|---|
| rust | 3,004件成功 |
| snapshot | 130件 |
| arith | 9,564件 |
| gcc-e2e・clang-e2e・-o2 | 各130件 |
| gcc-e2e-c23・clang-e2e-c23 | 各2件（6.2のケースを含む） |
| c-interop | 44件（`error_code_success`・`error_code_failure` を必須として） |
| c-scalar-types | 328件 |
| msvc-e2e・msvc-arith | 130件・4,782件 |
| msvc-c-interop | 11件 |
| msvc-c-scalar-types | 70件 |

`float` は時間切れ（終了 -1）、`float-release` はその候補がないため失敗、`msvc-float` は2件PASSの後に時間切れだった。同じ時間帯にccccの計測を並行して走らせていた。3段を単独で回し直すと、`float` 18件（368秒）、`float-release` 55件（146秒）、`msvc-float` 2件（41秒）がすべて成功した（`float-rerun.log`・`float-release-rerun.log`・`msvc-float-rerun.log`）。

`python3 tests/run_docs.py` は19件すべて成功した。

## WSL Ubuntuの標準検証

Ubuntu 26.04、CIと同じく gcc-14・clang-18 を `gcc`・`clang` の名前で使った（ログは `wsl-run-compact.log`）。`float`・`float-release` 以外の全段が成功した。`c-scalar-types` は328件、`c-interop` は44件。LP64の分岐（`cast_long_max_to_i32` がtrapし、`cast_i64_max_to_long` が成功する）が動いたことは、5.4の確認で記録した。`run_docs.py` は19件すべて成功した。

`float` は単独でも18件PASSを出した後に終わらず、`float-release` は「actual isolated release positive」で失敗する。実装前の `155a72e8` でも同じ結果になったので（`base-float.log`・`base-float-release.log`）、この機能による退行ではない。WSL環境で浮動小数点の段を通す作業は、この仕様の範囲外として残す。

## 複雑度

ccccで変更した21ファイル、2,942関数を測った。解析エラーは0。この機能で分岐を足した関数の変化（認知/循環）は次のとおり（`cccc-before-after.txt`）。

| 関数 | 変更前 | 変更後 |
|---|---|---|
| `apply_prefix` | 14/11 | 25/14 |
| `type_cast` | 5/6 | 10/11 |
| `type_array_literal` | 7/7 | 13/11 |
| `type_tuple_literal` | 9/9 | 12/11 |
| `type_struct_literal` | 35/21 | 40/22 |
| `type_compound_assign` | 40/33 | 41/34 |
| `plan_limits_names` | 5/5 | 8/7 |

いずれもCの整数型を拒否する分岐か、変換の分岐を足した分である。

## 未確認の範囲

- CIの全構成の成功は、pull requestで確かめる。
- 32ビットの処理系（`SIZE_MAX` が `UINT32_MAX` 以下）では回していない。
