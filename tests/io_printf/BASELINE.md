# io-printf: task 1.1 compatibility baseline

`baseline.py` freezes the `23c932db64cb1af54378c0bfa007ec7f38f70fcb` Git archive. It builds the CLI with `cargo build --locked` and saves the raw C, diagnostics, exit status and export header for each input. Run it from the repository root with Python 3:

```powershell
python3 -B tests/io_printf/baseline.py freeze --baseline target/test-logs/io-printf/start-23c932d
python3 -B tests/io_printf/baseline.py selftest --baseline target/test-logs/io-printf/start-23c932d --compiler target/test-logs/io-printf/start-23c932d/start-build/debug/cytlusc.exe --output target/test-logs/io-printf/start-selftest
cargo build --bin cytlusc
python3 -B tests/io_printf/baseline.py compare --baseline target/test-logs/io-printf/start-23c932d --compiler target/debug/cytlusc.exe --output target/test-logs/io-printf/current-compare
```

The corpus has three parts:

- The io-print inputs that `tests/io_print/float_baseline.py` collects.
- The io-print-float runtime source.
- Four io-printf controls: an unused `import io`, the same with an export header, a local `io.cyt` that declares its own `printf`, and a freestanding `import io`.

It also contains every tracked `tests/**/*.cyt` at the start revision. Each one is compiled hosted from its own directory, so sibling modules resolve as they do in their tests.

The `io-unsupported` documentation example is not in the corpus, because the io-print-float collector skips it.

Rejected inputs are frozen as well, because their diagnostics must stay identical. Each run needs a new output directory. The baseline is never overwritten.
