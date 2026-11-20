#!/bin/sh
# The authentication lab: OpenLDAP on 127.0.0.1:10389 (dc=lab,dc=internal, admin password
# "labadmin") and FreeRADIUS on 127.0.0.1:11812/udp (secret "labsecret"), seeded from this
# directory. `cargo test --offline --test lab` runs against them.
#   sh tools/lab/lab.sh start|stop
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
start)
	docker rm -f ferrowall-ldap ferrowall-radius >/dev/null 2>&1 || true
	docker run -d --name ferrowall-ldap -p 0.0.0.0:10389:389 \
		-e LDAP_DOMAIN=lab.internal -e LDAP_ADMIN_PASSWORD=labadmin -e LDAP_TLS=false \
		-v "$here/ldap.ldif:/container/service/slapd/assets/config/bootstrap/ldif/custom/50-lab.ldif:ro" \
		osixia/openldap:1.5.0 --copy-service >/dev/null
	docker run -d --name ferrowall-radius -p 0.0.0.0:11812:1812/udp \
		-v "$here/radius/clients.conf:/etc/raddb/clients.conf:ro" \
		-v "$here/radius/users:/etc/raddb/mods-config/files/authorize:ro" \
		freeradius/freeradius-server:3.2.10-alpine >/dev/null
	tries=0
	until docker exec ferrowall-ldap ldapsearch -x -H ldap://127.0.0.1 -b dc=lab,dc=internal \
		-D cn=admin,dc=lab,dc=internal -w labadmin uid=lisa memberOf 2>/dev/null | grep -q '^memberOf: cn=admins'; do
		tries=$((tries + 1))
		[ "$tries" -lt 60 ] || { echo "lab: ldap did not come up" >&2; exit 1; }
		sleep 1
	done
	echo "lab: ldap on :10389, radius on :11812/udp"
	;;
stop)
	docker rm -f ferrowall-ldap ferrowall-radius >/dev/null 2>&1 || true
	;;
*)
	echo "usage: $0 start|stop" >&2
	exit 2
	;;
esac
