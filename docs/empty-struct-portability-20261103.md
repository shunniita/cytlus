# 空構造体の標準C出力を修正

本書は検証・バックアップ作成時点の履歴である。「未コミット」「push未実施」は当時の状態を指す。
以後のcommit、push、CIの状態はGitとGitHub Actionsの記録で確認する。

確認日: 2026-11-03 UTC。基点はmainの
`0796f251d5f5eaf497f1e576a072fbcc78f70e08`。開始時の作業ツリーはcleanだった。
GitHubではPR #41のmergeと、open PRが0件であることを確認した。
成果はローカルの未コミット差分として残している。

## 問題と修正

既存のCytlusは`struct Empty {}`と`Empty {}`を受理するが、空のC structと
空の初期化子を生成していた。GCCの`-std=c99 -pedantic-errors`では
`struct has no members`と`ISO C forbids empty initializer braces before C23`で失敗する。
既存117ケースをGCCの厳密なC99構文チェックに通したところ、この境界を検出するケースはなかった。

新機能の仕様を進める前に、既存の受理範囲を標準Cで表せるように修正した。

- 空構造体だけに、内部表現として名前付きの`unsigned char` memberを追加する。
  名前は`CNames`の既存レジストリで確保し、ソースの宣言名や他の導入名との衝突を避ける。
  割当ては既存名の確定後に行う。
- 空の構造体リテラルは`(Empty){ 0 }`として初期化する。
  内部memberをCytlusの意味解析上のfield集合へ追加しない。
- E2EのCコンパイルへ`-pedantic-errors`を追加し、GNU拡張だけで成功する出力を検出する。
- Rustの回帰テスト2件、E2E入力2件、別translation unitのC caller、対応snapshotを追加した。
  配列・多次元配列・構造体field・コピー・代入・関数引数と戻り値・名前衝突を検査する。
  Cから公開関数を呼ぶケースでは、空構造体を返す呼び出しを含む評価順序を
  外部Cのtrace `1234567`で照合する。

これはC互換layoutや空構造体のゼロサイズを規定する変更ではない。
現在の公開C ABIは引き続きscalarのみで、空構造体をABIへ渡す機能を追加していない。
言語名・拡張子・コマンド、spec本文・承認記録は変更していない。

空構造体を含む生成Cのサイズ、配列のstride、通常関数のaggregate引数・戻り値のABIは
従来の拡張出力から変わり得る。旧生成Cやそのobjectと混在させず、関係するtranslation unitを
再生成・再コンパイルする。Debian x86_64のGCC 14 / Clang 19で独立確認したところ、
旧拡張の空構造体は`sizeof = 0`、修正後の`Empty`は`sizeof = 1`、内部storageは0だった。
この実測は他targetのlayoutを規定するものではない。

## 検証環境と証拠

Debian 13 x86_64、Rust 1.99.1、GCC 14.2.0、Clang 19.1.7、PowerShell 7.5.4を使用した。
不足していたツールは`/tmp/cytlus-toolchain/`に展開し、OSのインストール先や
ユーザー設定を変更していない。このセッションで同じ環境を使う場合は
`source /tmp/cytlus-toolchain/env.sh`でPATHと書込可能なキャッシュ先を設定できる。
CIのClang 18と今回のClang 19は区別する。

証拠の入口は`target/test-logs/empty-struct-fix/`。
`tested-inputs.json`は検証対象ファイルとコンパイラのSHA-256を持つ。
`red-rust.*`は修正前のRust 2件の失敗（exit 101）、`red-e2e.*`は厳密C99での失敗（exit 1）。
`green-rust.*`と`green-e2e.*`は同じ回帰の修正後の成功（exit 0）。
標準検証の親ログは`compact.stdout.log`、`compact.stderr.log`、`compact.exit`。
各段の完全ログの保存先は親ログ末尾に記録される。

今回の実測結果は次のとおり。過去のfeature検証やCIの結果を流用した集計ではない。

| 検証 | 結果 |
| --- | --- |
| `cargo fmt --check` | 成功、exit 0 |
| `cargo clippy --all-targets -- -D warnings` | 成功、exit 0 |
| Rust（標準検証のrust段） | 1,015件成功、失敗・ignoredなし |
| Snapshot | 119件成功。既存117件の期待Cは変更なし |
| 算術harness | 9,564件成功 |
| E2E、C11、gcc/clang × O0/O2 | 各119件成功、計476実行 |
| C23予約名のE2E | gcc/clangで各1件成功 |
| 出力契約、評価順序matrix契約 | 成功（後者140件） |
| 評価順序harness、C11 | gcc/clang × O0/O2の4構成成功 |
| 新規2ケースの専用matrix | gcc/clang × C99/C11/C17/C23 × O0/O2の16構成、32実行すべて成功、exit 0 |
| 標準検証セット全体 | 14段中12段成功、`float`と`float-release`が失敗、exit 1 |
| Windowsでの標準検証、GitHub CI、正式float認定 | 今回未実行 |

新規matrixの各commandと終了コードは`empty-matrix.json`、完全な出力は
`empty-matrix.stdout.log`と`empty-matrix.stderr.log`にある。
標準検証の段別完全ログは
`target/test-logs/20261103T095320919Z-fa4deb6876734b17889928caba5a45be/`にある。
修正対象の検証済み成果と、標準検証セット全体の成功は区別する。

`float`の16候補は、括弧suiteが`target/debug/cytlusc.exe`を固定起動し、
Linuxにそのファイルがないため`transpile failed: exit=-1`になった。
2校正構成は`C runtime identification currently observed only on Windows PE; other hosts unverified`
で未検証となった。`float-release`は完全なcandidateがないため
`complete candidate available`というassertionで失敗した。
これらは[roadmapの既存のLinux float課題](../.kiro/steering/roadmap.md#deferred-decisions)に対応する。
該当scriptは今回変更していない。実際のrecordは
`target/test-logs/float/candidate-20261103T095615936Z-22634/`に保存されている。
Windowsでの正式な再検証、または別仕様でのLinux認定対応が必要である。

## 再現手順

Rust、PowerShell、GCC、ClangをPATHに置き、repository rootから実行する。

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
pwsh -NoProfile -File tests/run_compact.ps1
```

新規2ケースの全16構成はPowerShellで実行する。

```powershell
foreach ($compiler in @('gcc', 'clang')) {
    foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
        foreach ($optimization in @('O0', 'O2')) {
            ./tests/e2e/run_e2e.ps1 -Compiler $compiler -Std $standard -Opt $optimization -Filter '*empty_structs'
            if ($LASTEXITCODE -ne 0) { throw "Failed: $compiler $standard $optimization" }
        }
    }
}
```

最小の標準C確認は次のとおり。

```sh
cargo run --quiet --bin cytlusc -- tests/e2e/cases/empty_structs.cyt > target/empty_structs.c
gcc -std=c99 -pedantic-errors target/empty_structs.c -o target/empty_structs
./target/empty_structs
```

## 作業範囲と残る確認

`hosted` / `freestanding`、C互換layout、pointer/参照、module/importは別の後続仕様のまま。
専用仕様の承認がない状態でこれらの機能やCLIフラグを実装していない。
既存specの`human_reviewed: false`も保持している。
push、PR公開、merge、deploy、release認定は実施していない。

コード構造用MCPツールは公開されず、`codex mcp list`にも登録がなかったため、
`docs/codebase-memory-mcp.md`を確認して実ソースを直接調査した。
