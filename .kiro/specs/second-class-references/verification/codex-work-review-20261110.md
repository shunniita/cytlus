# Codex作業のレビュー（2026-11-10）

対象: 03beec8・7a016a2・マージ16d728e・6cc1d06・c957367（PR #60）。f574815〜e18c83aは対象外。読み取りのみのレビューで、指摘の修正は未着手。

## HEAD（c957367）での実測

- `cargo test --locked --test second_class_references`: 29件成功。
- `tests/references/run_matrix.ps1`: hosted 960・freestanding 960、失敗0、exit 0。ログ `target/test-logs/references/20261109T214159598Z-29732`。
- 空structの`&`/`&mut`（field・要素を含む）のprobe: gcc/clang × C99/C11/C23 × O0/O2の12構成で`-Werror`を通り期待値どおり。

## 指摘

1. 検証記録がmerge対象の版を指していない。`implementation-validation.md`はe18c83a＋fixtureの木を対象とし、d6188b2のsrc変更を含むHEADはrust・snapshot・fmt・clippyだけ（6cc1d06では参照テスト28件）。上の実測と、d6188b2版binaryとのE2E比較を記録へ足す（AC 8.4〜8.6、AGENTS.mdのログ再利用条件）。
2. `tests/references/cases.csv`の`index_type,length,access`列をrunnerが検査していない。task 2.1どおり5列へ戻す。
3. `.kiro/steering/tech.md`のCI記述（C99/C17は予約名fixtureのみ）がci.yml（4版とも全case）と食い違う。以前からの差異。
4. LANGUAGE_SPECの「`&T`は値の仮引数からも作れる」にテストがない（probeでは受理・実行とも正しい）。
5. AC 7.3の受理例が`write(&mut number, number)`だけ。4.2（重ならないfield）と4.3（`&`どうし）の受理例を足す。
6. module越しのcaseは値だけを記録し、実行順序を記録しない（AC 8.3）。
7. 負対照・文書例のscript（`negative.py`・`docs.py`）が`target/`にしかなく、repositoryから再実行できない。
8. 7a016a2がroadmap L436（参照と無関係のCI lane）を書き換え、c957367の題「completed validation on updated PR base」は記録内容より強い。

## 未確認

HEADでの標準検証14段、E2Eのbaseline比較、defer・bounds・modules・freestanding・repr_cのmatrix、Linux。prep/pr51〜59のCodex作業は対象外。
