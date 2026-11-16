#!/bin/sh
# Throwaway OPNsense VM for destructive tests (firmware update, reboot, factory reset, restore).
# It boots from an overlay over the read-only golden image, so nothing it does reaches the
# golden or the reference VM (opn-qemu). Ports: Rust UI 10543, SSH 10122, VNC 5902; open the
# PHP GUI with: ssh -f -N -L 127.0.0.1:10540:127.0.0.1:8441 -p 10122 root@127.0.0.1
#   sh scratch.sh start | stop | reset
set -eu
DIR=$(cd "$(dirname "$0")" && pwd)
GOLDEN=golden-2026-11-16.qcow2
NAME=opn-scratch
SSH_OPTS="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o PreferredAuthentications=password -o PubkeyAuthentication=no -o LogLevel=ERROR -o ConnectTimeout=5"

running() {
  [ "$(docker inspect -f '{{.State.Running}}' "$NAME" 2>/dev/null)" = true ]
}

start() {
  available_kib=$(awk '/^MemAvailable:/ { print $2 }' /proc/meminfo)
  if [ "$available_kib" -lt $((6 * 1024 * 1024)) ]; then
    echo "not enough memory: stop the reference VM first" >&2
    exit 1
  fi
  if running; then
    echo "$NAME is already running" >&2
    exit 1
  fi
  docker rm "$NAME" >/dev/null 2>&1 || true
  # The container's script creates the overlay on first start and copies fresh EFI vars.
  docker run -d --name "$NAME" --network host --device /dev/kvm -v "$DIR:/work" alpine:3.23 sh -c "
    set -eu
    apk add --no-cache qemu-system-x86_64 qemu-img >/dev/null
    [ -f /work/scratch.qcow2 ] || qemu-img create -q -f qcow2 -b $GOLDEN -F qcow2 /work/scratch.qcow2
    [ -f /work/scratch-vars.fd ] || cp /work/OVMF_VARS.fd /work/scratch-vars.fd
    exec qemu-system-x86_64 -machine q35,accel=kvm -cpu host -m 4096 -smp 2 \
      -drive if=pflash,format=raw,readonly=on,file=/work/OVMF_CODE.fd \
      -drive if=pflash,format=raw,file=/work/scratch-vars.fd \
      -drive file=/work/scratch.qcow2,format=qcow2,if=virtio \
      -netdev user,id=n0,hostfwd=tcp:127.0.0.1:10543-:443,hostfwd=tcp:127.0.0.1:10122-:22 \
      -device virtio-net-pci,netdev=n0 -vga std -vnc 127.0.0.1:2 -serial mon:stdio
  " >/dev/null
  echo "$NAME starting: ssh -p 10122 root@127.0.0.1"
}

stop() {
  if running; then
    sshpass -p opnsense ssh $SSH_OPTS -p 10122 root@127.0.0.1 'shutdown -p now' >/dev/null 2>&1 || true
    timeout 300 docker wait "$NAME" >/dev/null
  fi
  docker rm "$NAME" >/dev/null 2>&1 || true
}

reset() {
  stop
  rm -f "$DIR/scratch.qcow2" "$DIR/scratch-vars.fd"
}

case "${1:-}" in
  start) start ;;
  stop) stop ;;
  reset) reset ;;
  *) echo "usage: $0 start|stop|reset" >&2; exit 2 ;;
esac
