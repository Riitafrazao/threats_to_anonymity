#!/usr/bin/env bash
# Runs the correlation experiment on a 1% Tor network built by tornettools from
# the real Tor network of October 2026, then cuts the captures into
# data/pcaps/tornet/client-NN/{client,exit}.pcap.
#
# Usage: scripts/run_tornet_experiment.sh [work_dir=~/src/tornet-data]
#
# Needs shadow, tor, tor-gencert, tgen and tornettools on PATH. Downloads about
# 500 MB, stages in about 20 min and simulates 10 minutes of the network in
# about 35 min. The simulation runs in a systemd scope capped at 4.5 GB, so on
# an 8 GB machine running out of memory stops the simulation and not the desktop.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=${1:-$HOME/src/tornet-data}
month=2026-10
period=2026-10-01--2026-10-31
python=$(dirname "$(readlink -f "$(command -v tornettools)")")/python3

mkdir -p "$work" && cd "$work"

# 1. Tor metrics data for the month, and the traffic models (CCS 2018)
fetch() { [ -e "$2" ] || curl -sSL -o "$2" "$1"; }
fetch "https://collector.torproject.org/archive/relay-descriptors/consensuses/consensuses-$month.tar.xz" "consensuses-$month.tar.xz"
fetch "https://collector.torproject.org/archive/relay-descriptors/server-descriptors/server-descriptors-$month.tar.xz" "server-descriptors-$month.tar.xz"
fetch "https://metrics.torproject.org/userstats-relay-country.csv" userstats-relay-country.csv
[ -d tmodel-ccs2018.github.io ] || git clone -q --depth 1 https://github.com/tmodel-ccs2018/tmodel-ccs2018.github.io.git
[ -d "consensuses-$month" ] || tar xaf "consensuses-$month.tar.xz"
[ -d "server-descriptors-$month" ] || tar xaf "server-descriptors-$month.tar.xz"

# 2. Stage: relay and user statistics. Only 2 workers, as 16 ran out of memory.
#    (We skip the OnionPerf data: it is only used to compare performance plots,
#    and two of its October files are truncated in the archive.)
if [ ! -e "relayinfo_staging_$period.json" ]; then
    tornettools stage "consensuses-$month" "server-descriptors-$month" \
        userstats-relay-country.csv tmodel-ccs2018.github.io \
        --geoip_path "$HOME/src/tor/src/config/geoip" --prefix "$work" -m 2
fi

# 3. Generate the 1% network: 91 relays + 3 authorities, 100 TGen clients that
#    stand for about 7,500 Tor users, 10 servers, 10 perf clients.
rm -rf tornet-0.01
tornettools --seed 1 generate "relayinfo_staging_$period.json" "userinfo_staging_$period.json" \
    networkinfo_staging.gml tmodel-ccs2018.github.io \
    --network_scale 0.01 --torperf_num_exit 10 --events None --prefix tornet-0.01

# 4. Add our 20 measured clients. They start at minute 7, 2 minutes after the
#    background traffic, and the simulation stops at minute 10 (memory).
"$python" -B "$root/scripts/add_measured_clients.py" tornet-0.01 --tgen-start 420 --stop-time 600

# 5. Simulate
cd tornet-0.01
systemd-run --user --scope -p MemoryMax=4500M -p MemorySwapMax=1G \
    shadow shadow.config.yaml > shadow.log 2> shadow.err

for host in shadow.data/hosts/client-*; do
    ok=$(grep -c stream-success "$host"/tgen.*.stdout || true)
    [ "$ok" -eq 25 ] || { echo "$host: only $ok of 25 fetches succeeded" >&2; exit 1; }
done

# 6. Cut the captures
rm -rf "$root/data/pcaps/tornet"
python3 -B "$root/scripts/extract_shadow_flows.py" "$work/tornet-0.01/shadow.data" "$root/data/pcaps/tornet"
