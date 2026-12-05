"""The IDS lab's sections of a config.xml: <interfaces><opt1> and <OPNsense><IDS>.

    python3 -I ids_lab.py record CONFIG LAB   # CONFIG's sections written to LAB
    python3 -I ids_lab.py into CONFIG LAB     # LAB's sections put into CONFIG"""
import re
import sys

HEADER = """<?xml version="1.0"?>
<!-- The IDS lab (tools/goldens/ids_seed.sh): the sections the stock API wrote, recorded from
     the throwaway VM by `ids_seed.sh record`. -->
<opnsense>
"""
# Each section at config.xml's own indent, by its parent.
PATTERNS = {
    "interfaces": re.compile(r"\n    <opt1\b[^>]*?(?:/>|>.*?\n    </opt1>)", re.S),
    "OPNsense": re.compile(r"\n    <IDS\b[^>]*?(?:/>|>.*?\n    </IDS>)", re.S),
}


def main():
    mode, config_path, lab_path = sys.argv[1:4]
    config = open(config_path).read()
    if mode == "record":
        parts = [HEADER]
        for parent, pattern in PATTERNS.items():
            found = pattern.search(config)
            if not found:
                sys.exit(f"no {pattern.pattern[:12]} in {config_path}")
            parts.append(f"  <{parent}>{found.group(0)}\n  </{parent}>\n")
        parts.append("</opnsense>\n")
        open(lab_path, "w").write("".join(parts))
    elif mode == "into":
        lab = open(lab_path).read()
        for parent, pattern in PATTERNS.items():
            section = pattern.search(lab).group(0)
            if pattern.search(config):
                config = pattern.sub(lambda _: section, config, count=1)
            else:
                config = config.replace(f"\n  <{parent}>", f"\n  <{parent}>" + section, 1)
        open(config_path, "w").write(config)
    else:
        sys.exit(f"unknown mode {mode}")


if __name__ == "__main__":
    main()
