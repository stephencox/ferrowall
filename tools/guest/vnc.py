#!/usr/bin/env python3
"""Minimal RFB client for the QEMU VGA console: type keys, save a screenshot.

  vnc.py shot out.png
  vnc.py type "text" [--enter]
  vnc.py key Return|Escape|BackSpace|Tab|ctrl-c
"""
import socket
import struct
import sys
import time
import zlib

KEYSYM = {"Return": 0xFF0D, "Escape": 0xFF1B, "BackSpace": 0xFF08, "Tab": 0xFF09, "Up": 0xFF52, "Down": 0xFF54}
SHIFTED = '~!@#$%^&*()_+{}|:"<>?ABCDEFGHIJKLMNOPQRSTUVWXYZ'


def recvn(sock, n):
    buf = b""
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise EOFError("vnc closed")
        buf += chunk
    return buf


def connect():
    sock = socket.create_connection(("127.0.0.1", 5901), timeout=20)
    recvn(sock, 12)
    sock.sendall(b"RFB 003.008\n")
    count = recvn(sock, 1)[0]
    types = recvn(sock, count)
    if 1 not in types:
        raise SystemExit(f"no None auth: {list(types)}")
    sock.sendall(b"\x01")
    if struct.unpack(">I", recvn(sock, 4))[0] != 0:
        raise SystemExit("auth failed")
    sock.sendall(b"\x01")  # shared
    width, height = struct.unpack(">HH", recvn(sock, 4))
    recvn(sock, 16)  # pixel format
    name_len = struct.unpack(">I", recvn(sock, 4))[0]
    recvn(sock, name_len)
    # 32bpp little-endian true colour, Raw encoding only
    sock.sendall(struct.pack(">BxxxBBBBHHHBBBxxx", 0, 32, 24, 0, 1, 255, 255, 255, 16, 8, 0))
    sock.sendall(struct.pack(">BxH i", 2, 1, 0))
    return sock, width, height


def key(sock, sym):
    shift = False
    if isinstance(sym, str):
        shift = sym in SHIFTED
        sym = ord(sym)
    if shift:
        sock.sendall(struct.pack(">BBxxI", 4, 1, 0xFFE1))
    sock.sendall(struct.pack(">BBxxI", 4, 1, sym))
    sock.sendall(struct.pack(">BBxxI", 4, 0, sym))
    if shift:
        sock.sendall(struct.pack(">BBxxI", 4, 0, 0xFFE1))
    time.sleep(0.02)


def shot(sock, width, height, path):
    sock.sendall(struct.pack(">BBHHHH", 3, 0, 0, 0, width, height))
    pixels = bytearray(width * height * 4)
    while True:
        kind = recvn(sock, 1)[0]
        if kind != 0:
            # skip bell(2) / other small messages
            if kind == 2:
                continue
            raise SystemExit(f"unexpected message {kind}")
        recvn(sock, 1)
        rects = struct.unpack(">H", recvn(sock, 2))[0]
        for _ in range(rects):
            x, y, w, h, enc = struct.unpack(">HHHHi", recvn(sock, 12))
            if enc == -223:  # desktop size
                width, height = w, h
                pixels = bytearray(width * height * 4)
                continue
            data = recvn(sock, w * h * 4)
            for row in range(h):
                start = ((y + row) * width + x) * 4
                pixels[start:start + w * 4] = data[row * w * 4:(row + 1) * w * 4]
        break
    raw = bytearray()
    for row in range(height):
        raw.append(0)
        line = pixels[row * width * 4:(row + 1) * width * 4]
        for i in range(0, len(line), 4):
            raw += bytes((line[i + 2], line[i + 1], line[i]))
    def chunk(tag, body):
        return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body) & 0xFFFFFFFF)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 6)) + chunk(b"IEND", b"")
    open(path, "wb").write(png)


def main():
    sock, width, height = connect()
    cmd = sys.argv[1]
    if cmd == "shot":
        shot(sock, width, height, sys.argv[2])
    elif cmd == "type":
        for ch in sys.argv[2]:
            key(sock, ch)
        if "--enter" in sys.argv:
            key(sock, KEYSYM["Return"])
    elif cmd == "key":
        name = sys.argv[2]
        if name == "ctrl-c":
            sock.sendall(struct.pack(">BBxxI", 4, 1, 0xFFE3))
            key(sock, ord("c"))
            sock.sendall(struct.pack(">BBxxI", 4, 0, 0xFFE3))
        else:
            key(sock, KEYSYM[name])
    time.sleep(0.3)
    sock.close()


main()
