#!/usr/bin/env bash
# Runs the Shadow traffic-correlation experiment end to end: generates the
# config, runs the simulation, checks the clients' traffic, and cuts the
# captures into <out_dir>/client-NN/{client,exit}.pcap (+ flows.csv, the ground truth).
#
# Usage: scripts/run_shadow_experiment.sh [clients=20] [seed=1] [traffic=pauses|markov] [out_dir]
#   pauses: 25 fetches of 1 KiB with 0.2-1.0 s pauses, like the Docker curl loop
#           (default out_dir data/pcaps/shadow; about 30 s)
#   markov: 90 s of TGen's CCS 2018 Markov traffic models (bursty, variable)
#           (default out_dir data/pcaps/shadow-markov; about 2 min)
# Needs shadow, tor and tgen on PATH. Same seed, same captures (byte for byte).
set -euo pipefail

clients=${1:-20}
seed=${2:-1}
traffic=${3:-pauses}
root=$(cd "$(dirname "$0")/.." && pwd)
case $traffic in
pauses) name=shadow; config=shadow.yaml ;;
markov) name=shadow-markov; config=shadow-markov.yaml ;;
*) echo "traffic must be pauses or markov" >&2; exit 1 ;;
esac
out=${4:-$root/data/pcaps/$name}

python3 -B "$root/scripts/generate_shadow_experiment.py" --clients "$clients" --seed "$seed" --traffic "$traffic"

cd "$root/shadow"
rm -rf "$name.data"
echo "Running Shadow (log in shadow/$name.log)..."
shadow --template-directory shadow.data.template --data-directory "$name.data" "$config" \
    > "$name.log" 2> "$name.err"
tail -1 "$name.err"

for host in "$name.data"/hosts/client-*; do
    ok=$(grep -c stream-success "$host"/tgen.*.stdout || true)
    err=$(grep -c stream-error "$host"/tgen.*.stdout || true)
    if [ "$traffic" = pauses ]; then
        [ "$ok" -eq 25 ] || { echo "$host: only $ok of 25 fetches succeeded" >&2; exit 1; }
    else
        [ "$ok" -gt 0 ] || { echo "$host: no stream succeeded" >&2; exit 1; }
    fi
    total_ok=$(( ${total_ok:-0} + ok )); total_err=$(( ${total_err:-0} + err ))
done
echo "Client streams: $total_ok succeeded, $total_err failed."

rm -rf "$out"
python3 -B "$root/scripts/extract_shadow_flows.py" "$root/shadow/$name.data" "$out"

# The full captures of every client and exit, compressed (RAW=0 to skip).
if [ "${RAW:-1}" = 1 ]; then
    mkdir -p "$out/raw"
    for host in "$name.data"/hosts/client-* "$name.data"/hosts/exit*; do
        xz -9 -c "$host/eth0.pcap" > "$out/raw/$(basename "$host").eth0.pcap.xz"
    done
fi
