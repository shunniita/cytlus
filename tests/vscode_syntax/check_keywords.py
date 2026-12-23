"""Compare lexer keywords with the VS Code grammar."""

import json
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[2]
EXTENSION = ROOT / "editors" / "vscode"


def main():
    manifest = json.loads((EXTENSION / "package.json").read_text(encoding="utf-8"))
    [language] = manifest["contributes"]["languages"]
    [contribution] = manifest["contributes"]["grammars"]
    grammar = json.loads((EXTENSION / contribution["path"]).read_text(encoding="utf-8"))
    assert language["id"] == contribution["language"] == "cytlus"
    assert language["extensions"] == [".cyt"]
    assert grammar["scopeName"] == contribution["scopeName"] == "source.cytlus"
    assert (EXTENSION / language["configuration"]).is_file()

    token_source = (ROOT / "src" / "token.rs").read_text(encoding="utf-8")
    lookup = re.search(r"(?ms)^pub fn lookup_ident\b.*?^}", token_source).group()
    expected = set(re.findall(r'^\s*"([a-z0-9_]+)" => TokenType::', lookup, re.M))
    assert expected, "lookup_ident has no keyword entries"

    repository = grammar["repository"]
    named_type = repository["named-built-in-types"]["match"]
    for name in ("str", "strview", "char"):
        assert re.fullmatch(named_type, name), f"Missing built-in type: {name}"
        assert not re.search(named_type, name + "_field"), f"Partial type match: {name}"

    keyword_rules = [
        *repository["keywords"]["patterns"], repository["types"], repository["constants"]
    ]
    actual = set()
    for rule in keyword_rules:
        pattern = rule["match"]
        alternatives = re.fullmatch(r"\\b(?:\(([a-z0-9_|]+)\)|([a-z0-9_]+))\\b", pattern)
        assert alternatives, f"Expected literal keyword alternatives: {pattern}"
        actual.update((alternatives[1] or alternatives[2]).split("|"))

    assert actual == expected, (
        f"Missing from grammar: {sorted(expected - actual)}; "
        f"extra in grammar: {sorted(actual - expected)}"
    )
    print(f"{len(expected)} lexer spellings match the VS Code grammar")


if __name__ == "__main__":
    main()
