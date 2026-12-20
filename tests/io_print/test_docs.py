"""Check documented stdin bytes, fixture identity and byte-exact execution oracles."""
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import Mock

import docs


class InputDocsTests(unittest.TestCase):
    def examples(self):
        return {item["name"]: item for document in docs.DOCUMENTS for item in docs.read_examples(document)}

    def test_input_bytes_and_fixtures(self):
        examples = self.examples()
        for name, data, output in (("echo", "あ\r\nb\0c\n".encode(), "あ\r\nb\0c\n".encode()),
                                   ("sum", b"10\r\n -3 \n5", b"12")):
            example = examples["io-input-" + name]
            self.assertEqual(example["stdin"], data)
            self.assertEqual(example["stdout"], output)
            self.assertEqual(example["stderr"], b"")
            self.assertEqual(example["exit"], 0)
            self.assertEqual(example["source"].encode(),
                             (docs.ROOT / "tests/io_input" / (name + ".cyt")).read_bytes())
        self.assertEqual(examples["io-input-errors"]["stdin"], b"\n")
        self.assertEqual(examples["io-input-errors"]["exit"], 2)
        self.assertEqual(examples["io-input-errors"]["stdout"], b"parse error")
        self.assertEqual(len(examples), 26)
        self.assertEqual(docs.EXPECTED_ACCEPTED_EXAMPLES, 17)
        self.assertEqual(docs.EXPECTED_REJECTED_EXAMPLES, 9)
        self.assertTrue({"io-parse-float-line", "io-parse-float-errors",
                         "io-parse-float-readback"} <= examples.keys())
        self.assertEqual(sum("diagnostics" in example for example in examples.values()), 9)

    def test_stdin_is_sent_and_old_examples_receive_eof(self):
        for name in ("io-input-echo", "io-input-sum", "io-input-errors", "io-hello"):
            example = self.examples()[name]
            execute = Mock(return_value=SimpleNamespace(returncode=example["exit"],
                           stdout=example["stdout"], stderr=example["stderr"]))
            docs.check_example(example, "program", execute)
            self.assertEqual(execute.call_args.kwargs["input"], example.get("stdin", b""))

    def test_each_output_boundary_is_checked(self):
        example = self.examples()["io-input-sum"]
        for actual in ((1, b"12", b""), (0, b"13", b""), (0, b"12", b"x")):
            with self.subTest(actual=actual), self.assertRaises(ValueError):
                docs.check_example(example, "program", Mock(return_value=SimpleNamespace(
                    returncode=actual[0], stdout=actual[1], stderr=actual[2])))


if __name__ == "__main__":
    unittest.main()
