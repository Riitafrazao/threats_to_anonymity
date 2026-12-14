#!/usr/bin/env bash
# The correlation experiment on a 1% Tor network built by tornettools from the
# real Tor network of October 2026.
#
# Usage: scripts/run_tornet_experiment.sh [--regenerate] [work_dir=~/src/tornet-data]
#
# By default it simulates the network committed in tornet/ (the one behind the
# results in results.md). With --regenerate it first rebuilds that network from
# the Tor metrics data (download about 500 MB, stage about 20 min), which gives a
# similar network with new relay keys, and copies it into tornet/.
#
# Then it simulates 10 minutes (about 35 min, 4 GB of RAM), checks that every
# measured client made its 25 fetches, cuts the captures into
# data/pcaps/tornet/client-NN/{client,exit}.pcap and copies the logs to logs/tornet/.
#
# Needs shadow, tor, tor-gencert, tgen and tornettools on PATH, and systemd-run
# (the simulation runs in a scope capped at 4.5 GB, so on an 8 GB machine running
# out of memory stops the simulation and not the desktop).
set -euo pipefail

regenerate=false
if [ "${1:-}" = "--regenerate" ]; then regenerate=true; shift; fi

root=$(cd "$(dirname "$0")/.." && pwd)
work=${1:-$HOME/src/tornet-data}
month=2026-10
period=2026-10-01--2026-10-31
atlas=atlas_v201801.shadow_v2.gml.xz

mkdir -p "$work" && cd "$work"

# The CCS 2018 Tor traffic models and the atlas network topology.
[ -d tmodel-ccs2018.github.io ] || git clone -q --depth 1 https://github.com/tmodel-ccs2018/tmodel-ccs2018.github.io.git

if $regenerate; then
    # 1. Tor metrics data for the month
    fetch() { [ -e "$2" ] || curl -sSL -o "$2" "$1"; }
    fetch "https://collector.torproject.org/archive/relay-descriptors/consensuses/consensuses-$month.tar.xz" "consensuses-$month.tar.xz"
    fetch "https://collector.torproject.org/archive/relay-descriptors/server-descriptors/server-descriptors-$month.tar.xz" "server-descriptors-$month.tar.xz"
    fetch "https://metrics.torproject.org/userstats-relay-country.csv" userstats-relay-country.csv
    [ -d "consensuses-$month" ] || tar xaf "consensuses-$month.tar.xz"
    [ -d "server-descriptors-$month" ] || tar xaf "server-descriptors-$month.tar.xz"

    # 2. Stage: relay and user statistics. Only 2 workers: 16 ran out of memory.
    #    The OnionPerf data is left out: it only feeds the performance plots,
    #    and two of October's files are truncated in the Tor archive.
    if [ ! -e "relayinfo_staging_$period.json" ]; then
        tornettools stage "consensuses-$month" "server-descriptors-$month" \
            userstats-relay-country.csv tmodel-ccs2018.github.io \
            --geoip_path "$HOME/src/tor/src/config/geoip" --prefix "$work" -m 2 > stage.log 2>&1
    fi

    # 3. Generate the 1% network: 91 relays + 3 authorities, 100 TGen clients
    #    standing for about 7,500 Tor users, 10 servers, 10 perf clients.
    rm -rf tornet-0.01
    tornettools --seed 1 generate "relayinfo_staging_$period.json" "userinfo_staging_$period.json" \
        networkinfo_staging.gml tmodel-ccs2018.github.io \
        --network_scale 0.01 --torperf_num_exit 10 --events None --prefix tornet-0.01 > generate.log 2>&1

    # 4. Add our 20 measured clients. They start at minute 7, 2 minutes after
    #    the background traffic, and the simulation stops at minute 10 (memory).
    python=$(dirname "$(readlink -f "$(command -v tornettools)")")/python3
    "$python" -B "$root/scripts/add_measured_clients.py" tornet-0.01 --tgen-start 420 --stop-time 600

    # Into the repo, with the atlas path made relative (the atlas is not committed).
    rm -rf "$root/tornet/conf" "$root/tornet/shadow.data.template"
    mkdir -p "$root/tornet"
    rsync -a --exclude "$atlas" tornet-0.01/conf "$root/tornet/"
    rsync -a --exclude lock tornet-0.01/shadow.data.template "$root/tornet/"
    sed "s#path: .*/conf/$atlas#path: conf/$atlas#" tornet-0.01/shadow.config.yaml > "$root/tornet/shadow.config.yaml"
fi

# 5. Simulate the network in tornet/
cd "$root/tornet"
cp "$work/tmodel-ccs2018.github.io/data/shadow/network/$atlas" conf/
rm -rf shadow.data
echo "Simulating (progress in tornet/shadow.err, about 35 min)..."
systemd-run --user --scope -p MemoryMax=4500M -p MemorySwapMax=1G \
    /usr/bin/time -v -o time.txt shadow shadow.config.yaml > shadow.log 2> shadow.err
tail -1 shadow.err

for host in shadow.data/hosts/client-*; do
    ok=$(grep -c stream-success "$host"/tgen.*.stdout || true)
    [ "$ok" -eq 25 ] || { echo "$host: only $ok of 25 fetches succeeded" >&2; exit 1; }
done
echo "All measured clients completed 25 fetches."

# 6. Cut the captures and keep the logs
rm -rf "$root/data/pcaps/tornet"
python3 -B "$root/scripts/extract_shadow_flows.py" "$root/tornet/shadow.data" "$root/data/pcaps/tornet"
mkdir -p "$root/data/pcaps/tornet/raw"
for host in shadow.data/hosts/client-*; do
    xz -9 -c "$host/eth0.pcap" > "$root/data/pcaps/tornet/raw/$(basename "$host").eth0.pcap.xz"
done
TORNET_WORK=$work "$root/scripts/collect_logs.sh" tornet
