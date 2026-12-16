# io-print-float: task 1.1 compatibility baseline

Run from the repository root with Python 3. `float_baseline.py` freezes the exact
`84a3dbb228a7e65546b73c38133f190483a91a2f` Git archive, builds its CLI with
`cargo build --locked`, and saves its concrete inputs and raw C, diagnostics and
export header under a new directory. Existing baseline/output directories are
never overwritten. No worktree or branch is created.

```powershell
python3 -B tests/io_print/float_baseline.py freeze --baseline target/test-logs/io-print-float/start-84a3dbb
python3 -B tests/io_print/float_baseline.py selftest --baseline target/test-logs/io-print-float/start-84a3dbb --compiler target/test-logs/io-print-float/start-84a3dbb/start-build/debug/cytlusc.exe --output target/test-logs/io-print-float/start-selftest
cargo build --bin cytlusc
python3 -B tests/io_print/float_baseline.py compare --baseline target/test-logs/io-print-float/start-84a3dbb --compiler target/debug/cytlusc.exe --output target/test-logs/io-print-float/current-compare
```

Use `cytlusc` instead of `cytlusc.exe` on Linux. Select a fresh output path on
subsequent runs. Build and heavy validation runs must remain serial.

The frozen corpus contains seven existing `run.BASELINE_CASES`, the bytes, traits,
failure injection, trap and OS interop translation inputs, the existing
`pre_release.cyt` fixture with its public io prelude, and nine documentation
examples. These are read from the start archive only when freezing. Byte fixtures
cover integer widths, bool, strings and byte slices; aggregate inputs preserve all
exports used by their original runtime drivers. `io-unsupported` is excluded
because it reaches floating output and its rejection deliberately changes in
later task 3.2. These checks compare translation output, not C runtime execution.

Subsequent comparisons use the saved concrete inputs, regardless of later changes
to scripts or documentation. Manifest and input SHA-256 checks reject corruption
and missing/extra input files before compilation. Output hashes check the exact C,
diagnostics and header bytes, without whitespace or newline normalization; exit
codes are compared too. Success emits `summary.json` with zero differences.
`commands.jsonl` preserves each command, exit and raw streams as hex. The start
archive, build command/log, executable SHA-256, manifest and raw expected files
remain available for independent inspection.

`selftest` first requires an ordinary successful comparison, then proves that a
one-byte C change and a missing observation fail the same comparator. It also
removes a concrete input from a separate copy to check inventory detection.
Controls never modify the frozen baseline. Each control must report a difference,
otherwise the selftest exits unsuccessfully.
