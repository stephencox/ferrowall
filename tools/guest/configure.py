# One-time config for the installed test VM (run as root on the guest).
import re
p = "/conf/config.xml"
t = open(p).read()
t = t.replace("<hostname>OPNsense</hostname>", "<hostname>labgate</hostname>", 1)
t = t.replace("<ipaddr>192.168.1.1</ipaddr>", "<ipaddr>10.0.2.15</ipaddr>", 1)
if "<enabled>enabled</enabled>" not in t.split("<ssh>", 1)[1].split("</ssh>", 1)[0]:
    t = t.replace("<ssh>\n      <group>admins</group>", "<ssh>\n      <group>admins</group>\n      <enabled>enabled</enabled>\n      <permitrootlogin>1</permitrootlogin>\n      <passwordauth>1</passwordauth>", 1)
t = re.sub(r"<webgui>\s*<protocol>https</protocol>", "<webgui>\n      <protocol>http</protocol>\n      <port>8441</port>", t, count=1)
open(p, "w").write(t)
print("ok", "labgate" in t, "10.0.2.15" in t, "<port>8441</port>" in t)
