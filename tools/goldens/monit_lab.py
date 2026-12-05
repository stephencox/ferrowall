"""The Monit lab's section of a config.xml: <OPNsense><monit>.

    python3 -I monit_lab.py record CONFIG LAB PRIVATE SECRET  # CONFIG's section to PRIVATE, and
                                                              # to LAB with SECRET masked
    python3 -I monit_lab.py into CONFIG LAB                   # LAB's section put into CONFIG"""
import re
import sys

HEADER = """<?xml version="1.0"?>
<!-- The Monit lab (tools/goldens/monit_seed.sh): the section the stock API wrote, recorded
     from the throwaway VM by `monit_seed.sh record`, the httpd password as masked-password. -->
<opnsense>
  <OPNsense>
"""
PATTERN = re.compile(r"\n    <monit\b[^>]*?(?:/>|>.*?\n    </monit>)", re.S)


def main():
    mode, config_path, lab_path = sys.argv[1:4]
    config = open(config_path).read()
    if mode == "record":
        private_path, secret = sys.argv[4:6]
        found = PATTERN.search(config)
        if not found:
            sys.exit(f"no <monit> in {config_path}")
        # The section at config.xml's own indent, so `into` finds it the same way.
        whole = HEADER + found.group(0).lstrip("\n") + "\n  </OPNsense>\n</opnsense>\n"
        open(private_path, "w").write(whole)
        masked = whole.replace(secret, "masked-password")
        if secret in masked:
            sys.exit("the lab password is still in the masked section")
        open(lab_path, "w").write(masked)
    elif mode == "into":
        lab = PATTERN.search(open(lab_path).read())
        if lab is None:
            sys.exit(f"no <monit> in {lab_path}")
        section = lab.group(0)
        if PATTERN.search(config):
            config = PATTERN.sub(lambda _: section, config, count=1)
        else:
            config = config.replace("\n  <OPNsense>", "\n  <OPNsense>" + section, 1)
        open(config_path, "w").write(config)
    else:
        sys.exit(f"unknown mode {mode}")


if __name__ == "__main__":
    main()
