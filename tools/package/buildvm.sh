#!/bin/sh
# buildvm.sh start | stop | login | run <seconds> <command> | status: the FreeBSD 15.1 build
# VM on this laptop (qemu with KVM), driven through its serial console (tools/package/
# serial.mjs: no SSH, no key). Its disk is a copy of the FreeBSD VM image grown to 40 GB, kept
# in BUILDVM_DIR (~/vm/freebsd-build), and BUILDVM_DIR/share is its 9p share `share`, mounted
# at /share inside, for files in and out. It has the user-mode network (for pkg and
# poudriere's downloads). It refuses to start while an OPNsense VM runs (opn-qemu,
# opn-scratch) or below 8 GiB MemAvailable: it takes 6 GiB and six cores.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
DIR=${BUILDVM_DIR:-$HOME/vm/freebsd-build}
IMAGE=FreeBSD-15.1-RELEASE-amd64-ufs.qcow2
SOCKET=$DIR/serial.sock
MONITOR=$DIR/monitor.sock
PIDFILE=$DIR/qemu.pid
# The image's console is the VGA screen: on the first boot, root signs in there (no password,
# as the image ships) and turns the serial login on, for good.
FIRSTBOOT="sed -i '' -e '/^ttyu0/s/onifconsole/on/' /etc/ttys && printf 'console=\"comconsole,vidconsole\"\\nautoboot_delay=\"2\"\\n' >> /boot/loader.conf && kill -HUP 1
"

running() { [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; }

start() {
	if running; then
		echo "buildvm: already running" >&2
		exit 1
	fi
	for vm in opn-qemu opn-scratch; do
		if [ "$(docker inspect -f '{{.State.Running}}' "$vm" 2>/dev/null)" = true ]; then
			echo "buildvm: $vm is running: shut it down first" >&2
			exit 1
		fi
	done
	available=$(awk '/^MemAvailable:/ { print $2 }' /proc/meminfo)
	if [ "$available" -lt $((8 * 1024 * 1024)) ]; then
		echo "buildvm: under 8 GiB available" >&2
		exit 1
	fi
	if [ ! -f "$DIR/build.qcow2" ]; then
		[ -f "$DIR/$IMAGE" ] || { echo "buildvm: no $DIR/$IMAGE" >&2; exit 1; }
		cp "$DIR/$IMAGE" "$DIR/build.tmp.qcow2"
		# qemu-img as the lab gets it (scratch.sh): from Alpine, in Docker.
		docker run --rm -v "$DIR:/work" alpine:3.23 sh -c \
			'apk add --no-cache qemu-img >/dev/null && qemu-img resize -q /work/build.tmp.qcow2 40G'
		mv "$DIR/build.tmp.qcow2" "$DIR/build.qcow2"
	fi
	mkdir -p "$DIR/share"
	rm -f "$SOCKET"
	qemu-system-x86_64 -machine q35,accel=kvm -cpu host -m 6144 -smp 6 \
		-drive file="$DIR/build.qcow2",format=qcow2,if=virtio \
		-netdev user,id=n0 -device virtio-net-pci,netdev=n0 \
		-virtfs local,path="$DIR/share",mount_tag=share,security_model=none,id=share \
		-serial unix:"$SOCKET",server=on,wait=off \
		-monitor unix:"$MONITOR",server=on,wait=off \
		-display none -daemonize -pidfile "$PIDFILE"
	if [ ! -f "$DIR/serial-ready" ]; then
		sleep 90
		node "$HERE/serial.mjs" "$MONITOR" type "root
"
		sleep 5
		node "$HERE/serial.mjs" "$MONITOR" type "$FIRSTBOOT"
		sleep 5
	fi
	node "$HERE/serial.mjs" "$SOCKET" login
	touch "$DIR/serial-ready"
	echo "buildvm: up"
}

stop() {
	if running; then
		node "$HERE/serial.mjs" "$SOCKET" run 30 'shutdown -p now' >/dev/null 2>&1 || true
		tries=0
		while running && [ "$tries" -lt 60 ]; do
			sleep 2
			tries=$((tries + 1))
		done
		running && kill "$(cat "$PIDFILE")"
	fi
	rm -f "$PIDFILE" "$SOCKET" "$MONITOR"
	echo "buildvm: stopped"
}

case ${1:-} in
start) start ;;
stop) stop ;;
login) node "$HERE/serial.mjs" "$SOCKET" login ;;
run)
	shift
	exec node "$HERE/serial.mjs" "$SOCKET" run "$@"
	;;
status) running && echo "buildvm: running" || echo "buildvm: stopped" ;;
*)
	echo "usage: buildvm.sh start | stop | login | run <seconds> <command> | status" >&2
	exit 2
	;;
esac
