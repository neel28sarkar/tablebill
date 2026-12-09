#!/usr/bin/env bash
# TableBill security check — attacks a running TableBill the way someone on
# the same Wi-Fi (or the internet) might, and reports PASS/FAIL for each.
#
#   tools/security-check.sh <wifi-ip> [port] [internet-facing-ip-of-this-machine]
#
# Needs: TableBill running with "Allow phones and tablets" on, curl, openssl.
# Run it from another computer on the Wi-Fi, or from the same one (it then
# counts as a "phone" because it uses the Wi-Fi address, not 127.0.0.1).
set -u
IP=${1:?usage: security-check.sh <wifi-ip> [port] [public-source-ip]}
PORT=${2:-8765}
PUB=${3:-}
H="$IP:$PORT"
T=$(mktemp -d)
pass=0; fail=0
ok()  { echo "PASS  $1"; pass=$((pass+1)); }
bad() { echo "FAIL  $1"; fail=$((fail+1)); }
check() { if [ "$2" = "$3" ]; then ok "$1"; else bad "$1 (got $2, want $3)"; fi; }

curl -s "http://$H/TableBill-certificate.crt" -o "$T/ca.der"
openssl x509 -inform der -in "$T/ca.der" -out "$T/ca.pem" 2>/dev/null || { echo "Could not download the certificate from http://$H/"; exit 2; }
S="curl -s --cacert $T/ca.pem"

echo "== Encryption"
check "plain visit gets only the set-up page" "$(curl -s -o /dev/null -w '%{http_code}' http://$H/)" 200
check "plain API request refused (426)" "$(curl -s -o /dev/null -w '%{http_code}' http://$H/api/status)" 426
check "plain app page redirected to https (301)" "$(curl -s -o /dev/null -w '%{http_code}' http://$H/bills)" 301
code=$(curl -s -o /dev/null -w '%{http_code}' https://$H/api/status); [ "$code" = 000 ] && ok "https without the certificate refused" || bad "https without the certificate answered $code"
check "https with the certificate works" "$($S -o /dev/null -w '%{http_code}' https://$H/api/status)" 200
v=$(echo | openssl s_client -connect $H -CAfile $T/ca.pem 2>/dev/null | grep -c 'Verify return code: 0 (ok)'); check "server certificate verifies" "$v" 1
for old in tls1 tls1_1; do
  echo | openssl s_client -connect $H -$old >/dev/null 2>&1 && bad "old $old accepted" || ok "old $old refused"
done
nc=$(openssl x509 -in $T/ca.pem -noout -ext nameConstraints 2>/dev/null | grep -c 'DNS:tablebill.invalid'); check "certificate cannot vouch for internet names" "$nc" 1
p1=$(curl -s --http1.1 --cacert $T/ca.pem -o /dev/null -w '%{http_version}' https://$H/api/status); p2=$($S -o /dev/null -w '%{http_version}' https://$H/api/status)
echo "INFO  protocols: http/$p1 and http/$p2"

echo "== Phones must be approved"
check "unknown phone cannot list people" "$($S -o /dev/null -w '%{http_code}' https://$H/api/login-users)" 401
check "fake device key refused" "$($S -o /dev/null -w '%{http_code}' -H 'x-tablebill-device: tbd_00' https://$H/api/floor)" 401
nm=$($S https://$H/api/status | grep -o '"business_name":"[^"]*"'); check "status hides the restaurant name from unknown phones" "$nm" '"business_name":""'

echo "== Address and cross-site tricks"
check "wrong Host (HTTP/1.1) refused" "$(curl -s --http1.1 --cacert $T/ca.pem -o /dev/null -w '%{http_code}' -H 'Host: evil.example' https://$H/api/status)" 421
check "wrong Host on the plain page refused" "$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: evil.example' http://$H/)" 421
check "other website's POST refused" "$($S -o /dev/null -w '%{http_code}' -X POST -H 'origin: https://evil.example' -H 'content-type: application/json' -d '{}' https://$H/api/devices/request)" 403
head -c 5000000 /dev/zero | tr '\0' 'a' > $T/big
check "oversized request refused (413)" "$($S -o /dev/null -w '%{http_code}' -X POST -H 'content-type: application/json' --data-binary @$T/big https://$H/api/devices/request)" 413

echo "== Slow and flood attacks"
took=$(python3 - "$IP" "$PORT" "$T/ca.pem" <<'PY'
import socket, ssl, sys, time
ip, port, ca = sys.argv[1], int(sys.argv[2]), sys.argv[3]
ctx = ssl.create_default_context(cafile=ca)
s = ctx.wrap_socket(socket.create_connection((ip, port)), server_hostname=ip)
s.sendall(f"GET / HTTP/1.1\r\nHost: {ip}:{port}\r\n".encode())   # never finished
t = time.time(); s.settimeout(60)
try:
    while s.recv(1024): pass
except Exception: pass
print(int(time.time() - t))
PY
)
[ "${took:-99}" -lt 35 ] && ok "half-sent request dropped after ${took}s" || bad "half-sent request kept open ${took}s"
codes=$(for i in $(seq 1 30); do $S -o /dev/null -w '%{http_code}\n' -X POST -H 'content-type: application/json' -d '{"name":"flood"}' https://$H/api/devices/request; done | sort | uniq -c | tr '\n' ' ')
echo "$codes" | grep -q ' 409\| 429' && ok "approval-request flood is capped ($codes)" || bad "approval-request flood not capped ($codes)"

if [ -n "$PUB" ]; then
  echo "== Internet"
  c=$(curl -s --interface "$PUB" -m 5 -o /dev/null -w '%{http_code}' http://$H/); [ "$c" = 000 ] && ok "connection from an internet address dropped" || bad "internet address answered $c"
fi

echo
echo "$pass passed, $fail failed"
rm -rf "$T"
[ $fail -eq 0 ]
