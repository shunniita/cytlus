"""Verify the frozen comparison oracle from input UTF-8 bytes, without generated C."""
import json
from pathlib import Path

VALUES = ("", "A", "A\0", "A\0B", "AB", "B", "e\u0301", "\u00e9", "\U0001f600")

def bits(left, right):
    return [int(left == right), int(left != right), int(left < right),
            int(left <= right), int(left > right), int(left >= right)]

expected = []
for left in VALUES:
    for right in VALUES:
        # 3 x 3 operand types in matrix(), followed by the six self comparisons.
        expected += bits(left.encode(), right.encode()) * 9
        expected += bits(left.encode(), left.encode())
# Shared, mutable, shared field and mutable field self comparisons, clear, release.
expected += bits(b"", b"") * 4 + [1, 1, 91, 1, 91, 1]
assert len(expected) == 4890
frozen = json.loads(Path(__file__).with_name("expectations.json").read_text(encoding="utf-8"))
for profile in ("hosted", "freestanding"):
    assert frozen["normal"][profile] == {"exit": 7, "stdout": "".join(f"{n} " for n in expected), "stderr": ""}
assert frozen["heap"]["hosted"] == {"exit": 8, "stdout": "91 1 91 1 ", "stderr": ""}
print("comparison oracle: 4890 observations per normal execution; both profiles verified")
