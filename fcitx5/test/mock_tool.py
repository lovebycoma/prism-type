#!/usr/bin/env python3
"""A stand-in CLI AI tool for tests: prints the text inside <text> tags of
the prompt (its last argument), upper-cased, so results are predictable."""

import sys

prompt = sys.argv[-1]
text = prompt.split("<text>\n")[-1].split("\n</text>")[0]
result = text.strip().upper()
# The Instruction preset: its instruction shows in the result.
if "instruction: " in prompt:
    marked = "[" + prompt.split("instruction: ")[1].split("\n")[0] + "]"
    result = (result + " " + marked).strip()
print(result)
