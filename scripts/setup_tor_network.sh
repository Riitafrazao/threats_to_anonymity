#!/usr/bin/env bash
# Builds the private Tor test network images: three directory authorities,
# a guard, a middle, an exit, and a client. Each node is configured inside a
# temporary container from the base image and then committed as its own image.
#
# Usage: scripts/setup_tor_network.sh
# Afterwards: docker compose -f docker/compose.yml up -d
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
NETWORK=testing-tor
SUBNET=10.5.0.0/16
BASE_IMAGE=testing-tor
RUN_TOR='CMD ["sudo", "-u", "debian-tor", "tor"]'

DA_NAMES=(da1 da2 da3)
DA_IPS=(10.5.1.10 10.5.1.11 10.5.1.12)

GUARD_IP=10.5.1.20
MIDDLE_IP=10.5.1.21
EXIT_IP=10.5.1.30

log() { printf '\n==> %s\n' "$*"; }

# Settings shared by every relay (DAs included).
relay_torrc() {
  local nickname="$1" address="$2"
  cat <<EOF
TestingTorNetwork 1
AssumeReachable 1
AddressDisableIPv6 1
ControlPort 9051
CookieAuthentication 1
SocksPort 0
Nickname $nickname
Address $address
ContactInfo $nickname <$nickname AT localhost>
ORPort 9001 IPv4Only
EOF
}

da_torrc() {
  relay_torrc "$1" "$2"
  cat <<EOF
AuthoritativeDirectory 1
V3AuthoritativeDirectory 1
DirPort 80 IPv4Only
TestingDirAuthVoteGuard *
TestingDirAuthVoteHSDir *
EOF
}

exit_torrc() {
  relay_torrc "$1" "$2"
  cat <<EOF
ExitRelay 1
ExitPolicy accept *:*
EOF
}

# The DAs also get the Guard flag, so without pinning, the client could pick
# a DA as its entry and the capture filter on the guard's IP would see nothing.
# Pinning the path makes every circuit client -> guard1 -> middle1 -> exit1.
client_torrc() {
  cat <<EOF
TestingTorNetwork 1
SocksPort 0.0.0.0:9050
EntryNodes $GUARD_IP
MiddleNodes $MIDDLE_IP
ExitNodes $EXIT_IP
EOF
}

start_tmp() {
  local name="$1" ip="${2:-}"
  docker rm -f "$name" >/dev/null 2>&1 || true
  docker run -d --name "$name" --network "$NETWORK" ${ip:+--ip "$ip"} \
    "$BASE_IMAGE" sleep infinity >/dev/null
}

write_torrc() { docker exec -i "$1" sh -c 'cat > /etc/tor/torrc'; }
append_torrc() { docker exec -i "$1" sh -c 'cat >> /etc/tor/torrc'; }

commit_tmp() {
  local name="$1" image="$2"
  docker commit --change "$RUN_TOR" "$name" "$image" >/dev/null
  docker rm -f "$name" >/dev/null
  echo "    built image $image"
}

log "Creating Docker network $NETWORK ($SUBNET)"
docker network inspect "$NETWORK" >/dev/null 2>&1 \
  || docker network create "$NETWORK" --subnet "$SUBNET" >/dev/null

log "Building base image $BASE_IMAGE"
docker build -q -t "$BASE_IMAGE" "$ROOT/docker" >/dev/null

log "Generating directory authority keys"
DIR_AUTHORITIES=""
for i in "${!DA_NAMES[@]}"; do
  name="${DA_NAMES[$i]}" ip="${DA_IPS[$i]}" tmp="tmp-da-$((i + 1))"

  start_tmp "$tmp" "$ip"
  da_torrc "$name" "$ip" | write_torrc "$tmp"

  docker exec "$tmp" bash -c "
    mkdir -p /var/lib/tor/.tor/keys
    chown -R debian-tor:debian-tor /var/lib/tor/.tor
    cd /var/lib/tor/.tor/keys
    echo \$(tr -dc A-Za-z0-9 </dev/urandom | head -c 12) |
      sudo -u debian-tor tor-gencert --create-identity-key -m 12 \
        -a $ip:80 --passphrase-fd 0 >/dev/null
    cd /var/lib/tor/.tor
    sudo -u debian-tor tor --list-fingerprint \
      --dirauthority 'placeholder 127.0.0.1:80 0000000000000000000000000000000000000000' >/dev/null
  "

  v3ident=$(docker exec "$tmp" sh -c \
    "grep '^fingerprint' /var/lib/tor/.tor/keys/authority_certificate | cut -d ' ' -f 2")
  fingerprint=$(docker exec "$tmp" sh -c "cut -d ' ' -f 2 /var/lib/tor/.tor/fingerprint")

  line="DirAuthority $name orport=9001 no-v2 v3ident=$v3ident $ip:80 $fingerprint"
  echo "    $line"
  DIR_AUTHORITIES+="$line"$'\n'
done

log "Building directory authority images"
for i in "${!DA_NAMES[@]}"; do
  tmp="tmp-da-$((i + 1))"
  printf '%s' "$DIR_AUTHORITIES" | append_torrc "$tmp"
  commit_tmp "$tmp" "da-$((i + 1))"
done

log "Building relay and client images"
build_node() {
  local image="$1" ip="$2"; shift 2
  local tmp="tmp-$image"
  start_tmp "$tmp" "$ip"
  { "$@"; printf '%s' "$DIR_AUTHORITIES"; } | write_torrc "$tmp"
  commit_tmp "$tmp" "$image"
}

build_node guard-1  "$GUARD_IP"  relay_torrc guard1  "$GUARD_IP"
build_node middle-1 "$MIDDLE_IP" relay_torrc middle1 "$MIDDLE_IP"
build_node exit-1   "$EXIT_IP"   exit_torrc  exit1   "$EXIT_IP"
build_node client-1 ""           client_torrc

log "Done. Start the network with: docker compose -f docker/compose.yml up -d"
