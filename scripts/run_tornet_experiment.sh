#!/usr/bin/env bash
# The correlation experiment on a 1% Tor network built by tornettools from the
# real Tor network of October 2026.
#
# Usage: scripts/run_tornet_experiment.sh [--regenerate] [--traffic pauses|markov] [work_dir=~/src/tornet-data]
#
# By default it simulates the network committed in tornet/ (the one behind the
# results in results.md). With --regenerate it first rebuilds that network from
# the Tor metrics data (download about 500 MB, stage about 20 min), which gives a
# similar network with new relay keys, and copies it into tornet/.
#
# Then it simulates 10 minutes (about 35 min, 4 GB of RAM), checks the measured
# clients' traffic, cuts the captures into data/pcaps/tornet/client-NN/{client,exit}.pcap
# and copies the logs to logs/tornet/. With --traffic markov the measured clients
# run TGen's CCS 2018 Markov models for 90 s instead of the 25 curl-like fetches
# (tornet/shadow-markov.config.yaml -> data/pcaps/tornet-markov, logs/tornet-markov).
#
# Needs shadow, tor, tor-gencert, tgen and tornettools on PATH, and systemd-run
# (the simulation runs in a scope capped at 4.5 GB, so on an 8 GB machine running
# out of memory stops the simulation and not the desktop).
set -euo pipefail

regenerate=false
traffic=pauses
while [ $# -gt 0 ]; do
    case $1 in
    --regenerate) regenerate=true; shift ;;
    --traffic) traffic=$2; shift 2 ;;
    *) break ;;
    esac
done
case $traffic in
pauses) run=shadow; config=shadow.config.yaml; name=tornet ;;
markov) run=markov; config=shadow-markov.config.yaml; name=tornet-markov ;;
*) echo "traffic must be pauses or markov" >&2; exit 1 ;;
esac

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

# The Markov variant: the same network, with the measured clients' traffic changed.
if [ "$traffic" = markov ]; then
    python=$(dirname "$(readlink -f "$(command -v tornettools)")")/python3
    "$python" -B "$root/scripts/add_measured_clients.py" "$root/tornet" \
        --tgen-start 420 --stop-time 600 --traffic markov
fi

# 5. Simulate the network in tornet/
cd "$root/tornet"
cp "$work/tmodel-ccs2018.github.io/data/shadow/network/$atlas" conf/
rm -rf "$run.data"
echo "Simulating (progress in tornet/$run.err, about 35 min)..."
systemd-run --user --scope -p MemoryMax=4500M -p MemorySwapMax=1G \
    /usr/bin/time -v -o "$run-time.txt" shadow --data-directory "$run.data" "$config" \
    > "$run.log" 2> "$run.err"
tail -1 "$run.err"

for host in "$run.data"/hosts/client-*; do
    ok=$(grep -c stream-success "$host"/tgen.*.stdout || true)
    if [ "$traffic" = pauses ]; then
        [ "$ok" -eq 25 ] || { echo "$host: only $ok of 25 fetches succeeded" >&2; exit 1; }
    else
        [ "$ok" -gt 0 ] || { echo "$host: no stream succeeded" >&2; exit 1; }
    fi
done
echo "All measured clients made their traffic."

# 6. Cut the captures and keep the logs
rm -rf "$root/data/pcaps/$name"
python3 -B "$root/scripts/extract_shadow_flows.py" "$root/tornet/$run.data" "$root/data/pcaps/$name"
mkdir -p "$root/data/pcaps/$name/raw"
for host in "$run.data"/hosts/client-*; do
    xz -9 -c "$host/eth0.pcap" > "$root/data/pcaps/$name/raw/$(basename "$host").eth0.pcap.xz"
done
TORNET_WORK=$work "$root/scripts/collect_logs.sh" "$name"
