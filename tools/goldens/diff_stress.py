"""The stress pairs for tools/goldens/diffs.sh, written to the directory given: inputs
built to exercise libdiff's Myers where real config saves rarely go. Deterministic."""

import pathlib
import random
import sys

out = pathlib.Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)


def pair(name, old, new):
    (out / f"{name}.old").write_text(old)
    (out / f"{name}.new").write_text(new)


def text(lines, final_newline=True):
    return "\n".join(lines) + ("\n" if final_newline and lines else "")


lines = [f"line {i}" for i in range(1, 61)]
# A block of eleven lines moved to the end.
pair("stress_moved", text(lines), text(lines[:9] + lines[20:] + lines[9:20]))
# Repeated lines around the changes, as closing tags are.
tags = []
for i in range(40):
    tags += ["  <item>", f"    <name>n{i}</name>", "  </item>"]
edited = list(tags)
edited[4] = "    <name>changed</name>"
del edited[30:36]
edited[60:60] = ["  <item>", "    <name>added</name>", "  </item>"]
pair("stress_repeated", text(tags), text(edited))
pair("stress_empty_old", "", text(lines[:5]))
pair("stress_empty_new", text(lines[:5]), "")
# The last line without its newline, then with it.
pair("stress_no_newline", text(lines[:10], final_newline=False), text(lines[:9] + ["line ten"]))
pair("stress_newline_added", text(lines[:10], final_newline=False), text(lines[:10]))
# Large enough (over 511 lines on the two sides) for libdiff to divide first.
rng = random.Random(7)
big = [f"<entry id=\"{i}\">value {rng.randint(0, 9)}</entry>" for i in range(700)]
big_new = list(big)
for at in sorted(rng.sample(range(700), 25), reverse=True):
    choice = rng.randint(0, 2)
    if choice == 0:
        big_new[at] = big_new[at].replace("value", "VALUE")
    elif choice == 1:
        del big_new[at]
    else:
        big_new.insert(at, f"<entry id=\"new{at}\">inserted</entry>")
pair("stress_large", text(big), text(big_new))
# Small, every line different, then a mix with repeated short lines.
pair("stress_disjoint", text(["a", "b", "c", "d"]), text(["w", "x", "y", "z", "q"]))
pair("stress_short_repeats", text(list("abcabba")), text(list("cbabac")))
