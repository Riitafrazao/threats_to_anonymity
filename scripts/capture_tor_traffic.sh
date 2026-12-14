#!/usr/bin/env bash
# Captures client-side and exit-side traces from the running Docker Tor
# network while fetching the web server through Tor. Each session is a
# separate run of fetches with random pauses, saved as
#   <output_dir>/session-NN/{client,exit}.pcap
#
# Usage: scripts/capture_tor_traffic.sh [sessions] [requests] [output_dir]
# Requires: docker compose -f docker/compose.yml up -d
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SESSIONS="${1:-10}"
REQUESTS="${2:-25}"
OUT="${3:-$ROOT/data/pcaps/docker}"

GUARD_IP=10.5.1.20
WEB_IP=10.5.1.50
SOCKS=socks5h://localhost:9055

log() { printf '==> %s\n' "$*"; }

count_packets() {
  docker run --rm -v "$1:/pcaps:ro" testing-tor \
    tcpdump -nr "/pcaps/$2" 2>/dev/null | wc -l
}

log "Waiting for the client to bootstrap"
until docker logs client-1 2>&1 | grep -q 'Bootstrapped 100%'; do sleep 5; done

# Builds the circuit before capturing, so the traces hold only the page fetches.
log "Warming up the circuit"
curl -sf -m 60 -x "$SOCKS" "http://$WEB_IP/" >/dev/null

for session in $(seq -f '%02g' 1 "$SESSIONS"); do
  dir="$OUT/session-$session"
  log "Session $session: $REQUESTS fetches -> $dir"

  # tcpdump drops to its own user, which cannot overwrite an earlier trace
  # left in /tmp, so each capture starts from a fresh file.
  for node in exit-1 client-1; do
    docker exec "$node" sh -c 'pkill tcpdump; rm -f /tmp/*.pcap' 2>/dev/null || true
  done
  docker exec -d exit-1 \
    tcpdump -p -i eth0 -s 0 -w /tmp/exit.pcap "tcp and dst host $WEB_IP and dst port 80"
  docker exec -d client-1 \
    tcpdump -p -i eth0 -s 0 -w /tmp/client.pcap "tcp and dst host $GUARD_IP and dst port 9001"
  sleep 2
  for node in exit-1 client-1; do
    docker exec "$node" pgrep tcpdump >/dev/null \
      || { echo "tcpdump failed to start on $node" >&2; exit 1; }
  done

  for _ in $(seq 1 "$REQUESTS"); do
    curl -s -x "$SOCKS" "http://$WEB_IP/" >/dev/null
    sleep "$(awk -v s=$RANDOM 'BEGIN{srand(s); printf "%.2f", 0.2+rand()*0.8}')"
  done
  sleep 2

  docker exec exit-1 pkill -INT tcpdump
  docker exec client-1 pkill -INT tcpdump
  sleep 1

  mkdir -p "$dir"
  docker cp -q client-1:/tmp/client.pcap "$dir/client.pcap"
  docker cp -q exit-1:/tmp/exit.pcap "$dir/exit.pcap"
  printf '    packets: client %s, exit %s\n' \
    "$(count_packets "$dir" client.pcap)" "$(count_packets "$dir" exit.pcap)"
done
