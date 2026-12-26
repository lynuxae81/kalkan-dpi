#!/usr/bin/env bash
# Sahte SNI'yi gerçek Linux çekirdeğinde dener: istemci -> yönlendirici -> sunucu.
# Tuzak paketin TTL'i 1 olduğundan yönlendiricide ölmeli; sunucuya yalnızca gerçek
# ClientHello ulaşmalı. root, iproute2, tcpdump ve python3 gerekir.
set -euo pipefail
cd "$(dirname "$0")/../rust"
cargo build -q -p dpi-core --example fake_sni_client
BIN="${CARGO_TARGET_DIR:-target}/debug/examples/fake_sni_client"
TMP=$(mktemp -d)
cleanup() {
  sudo pkill -F "$TMP/server.pid" 2>/dev/null || true
  for n in kc kr ks; do sudo ip netns del $n 2>/dev/null || true; done
}
trap cleanup EXIT

for n in kc kr ks; do sudo ip netns add $n; sudo ip -n $n link set lo up; done
sudo ip -n kc link add c0 type veth peer name r0 netns kr
sudo ip -n ks link add s0 type veth peer name r1 netns kr
sudo ip -n kc addr add 198.18.1.2/24 dev c0
sudo ip -n kr addr add 198.18.1.1/24 dev r0
sudo ip -n kr addr add 198.18.2.1/24 dev r1
sudo ip -n ks addr add 198.18.2.2/24 dev s0
sudo ip -n kc link set c0 up; sudo ip -n kr link set r0 up
sudo ip -n kr link set r1 up; sudo ip -n ks link set s0 up
sudo ip -n kc route add default via 198.18.1.1
sudo ip -n ks route add default via 198.18.2.1
sudo ip netns exec kr sysctl -qw net.ipv4.ip_forward=1

cat > "$TMP/echo.py" <<'PY'
import os, socketserver, sys
open(sys.argv[1], "w").write(str(os.getpid()))
class H(socketserver.BaseRequestHandler):
    def handle(self):
        while d := self.request.recv(65536):
            self.request.sendall(d)
class S(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
S(("0.0.0.0", 4433), H).serve_forever()
PY
sudo ip netns exec ks python3 "$TMP/echo.py" "$TMP/server.pid" &
# İki yönlendirici ucunu dinle: r0 istemci (DPI) tarafı, r1 sunucu tarafı.
for i in r0 r1; do sudo ip netns exec kr tcpdump -i $i -s0 -U -Z root -w "$TMP/$i.pcap" 'dst port 4433' 2>/dev/null & done
sleep 2
sudo ip netns exec kc "$BIN" 198.18.2.2:4433 1
sleep 1
sudo pkill tcpdump || true
sleep 1

sudo chmod a+r "$TMP"/*.pcap
grep -aq 'decoy.example' "$TMP/r0.pcap" || { echo "HATA: tuzak SNI hatta görünmedi"; exit 1; }
if grep -aq 'decoy.example' "$TMP/r1.pcap"; then echo "HATA: tuzak SNI sunucuya ulaştı"; exit 1; fi
echo "Tamam: DPI tarafı tuzak SNI'yi gördü, sunucu yalnızca gerçek veriyi aldı."
