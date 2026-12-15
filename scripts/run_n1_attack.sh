#!/usr/bin/env bash
# Lab 8: runs the course's threshold mix, proxy and receiver with our attack
# server and client, each as its own process with its own log, and checks
# whether the N-1 attack identified the victim's recipient.
#
# Usage: scripts/run_n1_attack.sh [rounds=10] [threshold=5]
#   round 0 is a baseline without attacker: 5 clients send straight to the mix.
#   rounds 1..R: 6 honest clients and the victim alice send through the proxy,
#   in a random order; the attack server isolates alice.
# Logs: logs/n1-attack/round-NN/{mix,proxy,attack_server,receiver,clients}.log
set -euo pipefail

rounds=${1:-10}
threshold=${2:-5}
root=$(cd "$(dirname "$0")/.." && pwd)
out=$root/logs/n1-attack
course=$root/mixnet/course
client=$root/target/release/client

cargo build --release --quiet --bin client --manifest-path "$root/Cargo.toml"
rm -rf "$out" && mkdir -p "$out"

pids=()
start() { # log, command...
    local log=$1; shift
    python3 -u "$@" > "$log" 2>&1 &
    pids+=($!)
}
stop_all() {
    for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
    wait "${pids[@]}" 2>/dev/null || true
    pids=()
}
trap stop_all EXIT
wait_for() { # file, pattern, seconds
    for _ in $(seq 1 $(( $3 * 10 ))); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.1; done
    return 1
}
send() { # log, port, from, to, body
    echo "$(date +%T.%3N) $3 -> $4: $5" >> "$1"
    "$client" --port "$2" --name "$3" --send "$4" "$5" >> "$1" 2>&1
}

# Round 0: the mix works (Lab 8: "run the client to send 5 messages").
dir=$out/round-00-baseline && mkdir -p "$dir"
start "$dir/mix.log" "$course/mix_server.py" --threshold "$threshold"
wait_for "$dir/mix.log" "listening" 5
start "$dir/receiver.log" "$course/receiver.py" --name bob --show-all
sleep 0.5
for from in alice carol dave eve frank; do send "$dir/clients.log" 9000 "$from" bob "hello from $from"; done
wait_for "$dir/receiver.log" "Batch arrived" 5 && echo "round 0 (baseline, no attacker): batch delivered"
stop_all

honest=(bob carol dave eve frank grace)
succeeded=0
for round in $(seq 1 "$rounds"); do
    dir=$out/$(printf "round-%02d" "$round") && mkdir -p "$dir"
    start "$dir/mix.log" "$course/mix_server.py" --threshold "$threshold"
    wait_for "$dir/mix.log" "listening" 5
    start "$dir/attack_server.log" "$root/mixnet/attack_server.py" --victim alice --threshold "$threshold"
    wait_for "$dir/attack_server.log" "Attack server on" 5
    start "$dir/proxy.log" "$course/proxy.py"
    wait_for "$dir/proxy.log" "Waiting for connections" 5
    wait_for "$dir/proxy.log" "Batch listener registered" 5
    start "$dir/receiver.log" "$course/receiver.py" --name bob --show-all
    sleep 0.5

    # The victim's message goes in at a random position among the honest ones.
    order=("${honest[@]}" alice)
    mapfile -t order < <(printf "%s\n" "${order[@]}" | shuf)
    for from in "${order[@]}"; do
        if [ "$from" = alice ]; then to=bob; else to=$(printf "%s\n" "${honest[@]}" | grep -vx "$from" | shuf -n1); fi
        send "$dir/clients.log" 9001 "$from" "$to" "round $round: hello from $from"
        sleep "0.$((RANDOM % 4))"
    done

    if wait_for "$dir/attack_server.log" "ATTACK SUCCEEDED" 15; then
        succeeded=$((succeeded + 1))
        echo "round $round: attack succeeded — $(grep -o "ATTACK SUCCEEDED.*" "$dir/attack_server.log")"
    else
        echo "round $round: attack did NOT succeed"
    fi
    stop_all
done

echo "N-1 attack succeeded in $succeeded of $rounds rounds (threshold $threshold)" | tee "$out/summary.txt"
