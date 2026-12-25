"""Fast matrix inventory/result contract checks; no compiler invocation."""
import copy
import unittest
from unittest.mock import Mock

import matrix


class MatrixContract(unittest.TestCase):
    def setUp(self):
        self.plan = [{"group": "runtime", "configuration": "gcc -std=c99 -O0",
                      "profile": "hosted", "case": "normal"}]
        self.rows = [{**self.plan[0], "exit": 0, "stdout": "", "stderr": "",
                      "timed_out": False, "error": ""}]
        self.groups = [{"group": "runtime", "passed": True, "exit": 0,
                        "timed_out": False, "error": ""}]

    def test_valid(self):
        matrix.validate(self.plan, self.rows, self.groups, ["runtime"])

    def test_missing_duplicate_unexpected(self):
        for rows in ([], self.rows * 2, [{**self.rows[0], "case": "extra"}]):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                matrix.validate(self.plan, rows, self.groups, ["runtime"])

    def test_configuration_omitted(self):
        plan = self.plan + [{**self.plan[0], "configuration": "clang -std=c23 -O2"}]
        with self.assertRaises(ValueError):
            matrix.validate(plan, self.rows, self.groups, ["runtime"])

    def test_duplicate_plan(self):
        with self.assertRaises(ValueError):
            matrix.validate(self.plan * 2, self.rows, self.groups, ["runtime"])

    def test_group_failure_cannot_be_counted(self):
        for field, value in (("passed", False), ("exit", 1), ("timed_out", True),
                             ("error", "startup failure")):
            groups = copy.deepcopy(self.groups)
            groups[0][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                matrix.validate(self.plan, self.rows, groups, ["runtime"])

    def test_group_missing_duplicate_extra(self):
        for groups in ([], self.groups * 2, [{**self.groups[0], "group": "extra"}]):
            with self.subTest(groups=groups), self.assertRaises(ValueError):
                matrix.validate(self.plan, self.rows, groups, ["runtime"])

    def test_failed_process_cannot_be_counted(self):
        for field, value in (("timed_out", True), ("error", "startup failure")):
            rows = copy.deepcopy(self.rows)
            rows[0][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                matrix.validate(self.plan, rows, self.groups, ["runtime"])

    def test_decoder_outcomes(self):
        rows = [{"configuration": "gcc", "profile": profile, "case": str(case),
                 "exit": 0 if case == -1 else 86 if profile == "hosted" else 87,
                 "stdout": "", "stderr": "", "timed_out": False, "error": ""}
                for profile in matrix.runtime.PROFILES for case in matrix.DECODE_CASES]
        matrix.validate_decode(rows, ["gcc"])
        for field, value in (("exit", 2), ("stdout", "78"), ("stderr", "78"),
                             ("timed_out", True), ("error", "startup failure")):
            changed = copy.deepcopy(rows)
            changed[1][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                matrix.validate_decode(changed, ["gcc"])
        for changed in (rows[1:], rows + rows[:1]):
            with self.assertRaises(ValueError):
                matrix.validate_decode(changed, ["gcc"])

    def test_generation_selection(self):
        parent = Mock()
        first, second = Mock(), Mock()
        first.is_dir.return_value = second.is_dir.return_value = True
        for found in ([], [first, second]):
            parent.glob.return_value = found
            with self.assertRaises(ValueError):
                matrix.only(parent, "runtime-*")
        parent.glob.return_value = [first]
        self.assertIs(matrix.only(parent, "runtime-*"), first)

    def test_decoder_oracle(self):
        # The supplied saved oracle must agree with independently encoded scalar boundaries.
        for raw in (b"", bytes(360), bytes(361)):
            with self.assertRaises(ValueError):
                matrix.validate_oracle(raw)

    def test_explicit_configurations(self):
        for requested in ([], [""], ["gcc", "gcc"]):
            with self.subTest(requested=requested), self.assertRaises(ValueError):
                matrix.configurations(requested)
        self.assertEqual(matrix.configurations(["gcc -std=c99 -O0"]), ["gcc -std=c99 -O0"])


if __name__ == "__main__":
    unittest.main()
