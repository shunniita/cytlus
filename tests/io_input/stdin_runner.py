"""Check a native program's byte streams and exit status."""

from concurrent.futures import ThreadPoolExecutor, TimeoutError
import os
from pathlib import Path
import subprocess
import tempfile


def _unreadable(cmd, cwd, timeout):
    if os.name == "nt":
        with tempfile.TemporaryDirectory(prefix="io-input-") as tmp:
            with (Path(tmp) / "stdin").open("wb") as stream:
                return subprocess.run(cmd, cwd=cwd, stdin=stream, capture_output=True, timeout=timeout)
    return subprocess.run(['sh', '-c', 'exec 0<&-; exec "$@"', 'sh', *cmd],
                          cwd=cwd, capture_output=True, timeout=timeout)


def _exchange(proc, data, prompt, pool):
    stderr = pool.submit(proc.stderr.read)
    prefix = bytearray()
    while prompt and prompt not in prefix:
        chunk = proc.stdout.read1(4096)
        if not chunk:
            raise AssertionError(f"stdout closed before {prompt!r}: {bytes(prefix)!r}")
        prefix.extend(chunk)

    # Drain both pipes during the write, even when the child echoes more than a pipe holds.
    stdout = pool.submit(proc.stdout.read)
    with proc.stdin:
        proc.stdin.write(data)
    code = proc.wait()
    return subprocess.CompletedProcess(proc.args, code, bytes(prefix) + stdout.result(), stderr.result())


def _pipe(cmd, cwd, data, prompt, timeout):
    with subprocess.Popen(cmd, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as proc, ThreadPoolExecutor(max_workers=3) as pool:
        # A blocking pipe write on Windows must also be covered by the deadline.
        exchange = pool.submit(_exchange, proc, data, prompt, pool)
        try:
            return exchange.result(timeout)
        except TimeoutError:
            raise subprocess.TimeoutExpired(cmd, timeout) from None
        finally:
            proc.kill()


def check_file(exe, data, expected, *, timeout=30):
    """Use a regular file as stdin, preserving embedded NUL, Ctrl+Z and CRLF."""
    exe = Path(exe).resolve()
    with tempfile.TemporaryFile() as stream:
        stream.write(data)
        stream.seek(0)
        result = subprocess.run([exe], cwd=exe.parent, stdin=stream, capture_output=True, timeout=timeout)
    if (result.stdout, result.stderr, result.returncode) != (expected, b"", 0):
        raise AssertionError((exe, expected, result))


def check(exe, data=b"", expected=b"", *, args=(), code=0, stderr=b"", prompt=None,
          unreadable=False, timeout=30):
    """Send data verbatim, optionally waiting for prompt before sending one LF-terminated line."""
    exe = Path(exe).resolve()
    cmd = [exe, *map(str, args)]
    if unreadable:
        if data or prompt is not None:
            raise ValueError("unreadable stdin cannot receive input")
        result = _unreadable(cmd, exe.parent, timeout)
    else:
        if prompt is not None and (not prompt or not data.endswith(b"\n") or data.count(b"\n") != 1):
            raise ValueError("interactive input requires a prompt and one LF-terminated line")
        result = _pipe(cmd, exe.parent, data, prompt, timeout)
    if (result.stdout, result.stderr, result.returncode) != (expected, stderr, code):
        raise AssertionError((cmd, expected, stderr, code, result))
    return result
