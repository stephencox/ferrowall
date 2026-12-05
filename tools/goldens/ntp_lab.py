"""The Network Time lab's sections of a config.xml: <system><timeservers> and the root <ntpd>.

    python3 -I ntp_lab.py record CONFIG LAB   # CONFIG's sections written to LAB
    python3 -I ntp_lab.py into CONFIG LAB     # LAB's sections put into CONFIG (added if missing)

legacy.sh's "lab": "ntp" uses `into_config()` on the config text it posts from."""
import re
import sys

HEADER = """<?xml version="1.0"?>
<!-- The Network Time lab (tools/goldens/ntp_seed.sh): the sections the stock pages wrote,
     recorded from the throwaway VM by `ntp_seed.sh record`. -->
<opnsense>
"""
# One-line or multi-line, at the indent config.xml gives them.
PATTERNS = {
    "timeservers": re.compile(r"\n    <timeservers\b[^>]*?(?:/>|>[^\n]*?</timeservers>)"),
    "ntpd": re.compile(r"\n  <ntpd\b[^>]*?(?:/>|>.*?\n  </ntpd>)", re.S),
}


def sections(config):
    return {tag: (found.group(0) if (found := pattern.search(config)) else None)
            for tag, pattern in PATTERNS.items()}


def into_config(config, lab):
    found = sections(lab)
    for tag, section in found.items():
        pattern = PATTERNS[tag]
        if pattern.search(config):
            config = pattern.sub(lambda _: section, config, count=1)
        elif tag == "timeservers":
            config = config.replace("\n  <system>", "\n  <system>" + section, 1)
        else:
            config = config.replace("\n</opnsense>", section + "\n</opnsense>", 1)
    return config


def main():
    mode, config_path, lab_path = sys.argv[1:4]
    config = open(config_path).read()
    if mode == "record":
        found = sections(config)
        if None in found.values():
            sys.exit(f"missing in {config_path}: {[tag for tag, s in found.items() if s is None]}")
        open(lab_path, "w").write(HEADER + "  <system>" + found["timeservers"] + "\n  </system>"
                                  + found["ntpd"] + "\n</opnsense>\n")
    elif mode == "into":
        open(config_path, "w").write(into_config(config, open(lab_path).read()))
    else:
        sys.exit(f"unknown mode {mode}")


if __name__ == "__main__":
    main()
