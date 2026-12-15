#!/usr/bin/env bash
# Repeats the Shadow experiment with other seeds, to measure how much the
# results vary between runs. Seed 1 is the main run (data/pcaps/shadow and
# data/pcaps/shadow-markov); seeds 2..N go to data/pcaps/shadow-seeds/<traffic>/seed-S.
# A different seed changes the clients' locations and start times, Tor's path
# choices and the random pauses or Markov draws.
#
# Usage: scripts/run_shadow_seeds.sh [last_seed=5] [clients=20]   (about 12 min for 5 seeds)
set -euo pipefail

last=${1:-5}
clients=${2:-20}
root=$(cd "$(dirname "$0")/.." && pwd)

for traffic in pauses markov; do
    for seed in $(seq 2 "$last"); do
        echo "== $traffic, seed $seed"
        RAW=0 "$root/scripts/run_shadow_experiment.sh" "$clients" "$seed" "$traffic" \
            "$root/data/pcaps/shadow-seeds/$traffic/seed-$seed" | grep -E "Shadow|streams|only|no stream"
    done
done

# Put the committed seed-1 configurations back.
python3 -B "$root/scripts/generate_shadow_experiment.py" --clients "$clients" --seed 1 --traffic pauses
python3 -B "$root/scripts/generate_shadow_experiment.py" --clients "$clients" --seed 1 --traffic markov
