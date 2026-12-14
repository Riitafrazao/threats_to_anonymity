#!/usr/bin/env bash
# Runs the Shadow traffic-correlation experiment end to end:
# generates shadow/shadow.yaml, runs the simulation, and cuts the captures
# into data/pcaps/shadow/client-NN/{client,exit}.pcap.
#
# Usage: scripts/run_shadow_experiment.sh [clients=20] [seed=1]
# Needs shadow, tor and tgen on PATH. Takes about 30 s.
set -euo pipefail

clients=${1:-20}
seed=${2:-1}
root=$(cd "$(dirname "$0")/.." && pwd)

python3 "$root/scripts/generate_shadow_experiment.py" --clients "$clients" --seed "$seed"

cd "$root/shadow"
rm -rf shadow.data
echo "Running Shadow (log in shadow/shadow.log)..."
shadow --template-directory shadow.data.template shadow.yaml > shadow.log 2> shadow.err
tail -1 shadow.err

for host in shadow.data/hosts/client-*; do
    ok=$(grep -c stream-success "$host"/tgen.*.stdout || true)
    [ "$ok" -eq 25 ] || { echo "$host: only $ok of 25 fetches succeeded" >&2; exit 1; }
done
echo "All $clients clients completed 25 fetches."

rm -rf "$root/data/pcaps/shadow"
python3 -B "$root/scripts/extract_shadow_flows.py" "$root/shadow/shadow.data" "$root/data/pcaps/shadow"
