#!/usr/bin/env python3
"""A stand-in CLI AI tool for tests: prints the text inside <text> tags of
the prompt (its last argument), upper-cased, so results are predictable."""

import sys

prompt = sys.argv[-1]
print(prompt.split("<text>\n")[-1].split("\n</text>")[0].upper())
