#!/usr/bin/env python3
import socket, sys
event = sys.argv[1]
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(60)
sock.connect("/var/run/configd.socket")
sock.sendall(event.encode())
buf = b""
while b"\0\0\0" not in buf:
    chunk = sock.recv(4096)
    if not chunk:
        break
    buf += chunk
text = buf.replace(b"\0", b"").decode("utf-8", "replace")
sys.stdout.write(text if text.endswith("\n") else text + "\n")
