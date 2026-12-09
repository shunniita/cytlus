# 公開後のCI確認

確認日: 2026-11-01 JST。利用者の「pushもよろしく」に基づき、`feat/extern-c-functions`をoriginへpushした。

- 公開・CI対象HEAD: `fa42a8ec6c203480057cd0bec7bf8e16421f28c3`。remote SHAとの一致を`git ls-remote --heads`で確認した。
- [GitHub Actions CI run 41259680470](https://github.com/shunniita/newlang_to_C/actions/runs/41259680470): push event、completed、success。
- jobs: Ubuntuの`test`、`evidence-contract (ubuntu-24.04)`、`evidence-contract (windows-latest)`の3件すべてsuccess。
- `test`はbuild、fmt、clippy、Rust、snapshot、算術、評価順序全16構成、gcc/clang×C11/C23×O0/O2のE2E、C99/C17の予約名検査、証拠archiveのpack/verify/uploadに成功した。
- archive失敗時のfallback uploadとfailure強制stepは条件不成立によるskipで、必須テストのskipではない。

これは`.github/workflows/ci.yml`の範囲の成功である。Windowsで実行済みの標準14段や、外部C全16構成のローカル証拠と区別する。
Ubuntu CIはWindows固有のfloat/float-release認定2段を実行せず、この成功をLinuxのfloat正式認定には使わない。

確認時点でこのhead branchのPRは未作成。正式承認・merge・releaseは未実施。
後続の進捗同期は文書・metadataだけで、上記SHAのCI結果を後続HEADのCI結果とは表現しない。
