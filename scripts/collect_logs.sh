#!/usr/bin/env bash
# Copies the logs that show each Tor network worked into logs/, with a
# summary.txt per network. Large logs are compressed with xz.
#
# Usage: scripts/collect_logs.sh [docker|shadow|shadow-markov|tornet|tornet-markov ...]
#        (default: all)
#   docker:  the containers of docker/compose.yml must exist (running or stopped)
#   shadow, shadow-markov: need shadow/<name>.data from scripts/run_shadow_experiment.sh
#   tornet, tornet-markov: need tornet/shadow.data or tornet/markov.data from
#            scripts/run_tornet_experiment.sh (or TORNET_DIR=<dir> for a run made
#            elsewhere), and the stage/generate logs in ~/src/tornet-data (if regenerated)
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
work=${TORNET_WORK:-$HOME/src/tornet-data}   # stage/generate logs
tornet=${TORNET_DIR:-$root/tornet}           # where the simulation ran
targets=("$@")
[ ${#targets[@]} -gt 0 ] || targets=(docker shadow shadow-markov tornet tornet-markov)

# Per-client TGen and Tor results of a Shadow run, one line per client.
shadow_summary() {
    local data=$1
    printf "%-10s %-22s %10s %8s\n" host tor_bootstrapped_100% streams_ok errors
    for host in "$data"/hosts/client-*; do
        printf "%-10s %-22s %10s %8s\n" "$(basename "$host")" \
            "$(grep -m1 'Bootstrapped 100%' "$host"/tor.*.stdout | awk '{print $1, $2, $3}')" \
            "$(grep -c stream-success "$host"/tgen.*.stdout || true)" \
            "$(grep -c stream-error "$host"/tgen.*.stdout || true)"
    done
}

copy_client_logs() {
    local data=$1 out=$2
    mkdir -p "$out/tgen" "$out/tor"
    for host in "$data"/hosts/client-*; do
        name=$(basename "$host")
        xz -c "$host"/tgen.*.stdout > "$out/tgen/$name.tgen.log.xz"
        xz -c "$host"/tor.*.stdout > "$out/tor/$name.tor.log.xz"
    done
}

for target in "${targets[@]}"; do
    out=$root/logs/$target
    rm -rf "$out" && mkdir -p "$out"
    case $target in
    docker)
        for c in da-1 da-2 da-3 guard-1 middle-1 exit-1 client-1 web; do
            docker logs "$c" > "$out/$c.log" 2>&1
        done
        # The consensus the client used: every relay and its flags.
        docker cp client-1:/var/lib/tor/.tor/cached-microdesc-consensus "$out/client-1-consensus.txt"
        {
            echo "Docker Tor network (docker/compose.yml), logs from docker logs."
            echo
            echo "Relays in the client's consensus (r line, then flags):"
            awk '/^r /{name=$2} /^s /{print "  " name ": " substr($0, 3)}' "$out/client-1-consensus.txt"
            echo
            echo "Bootstrap of each Tor process:"
            for c in da-1 da-2 da-3 guard-1 middle-1 exit-1 client-1; do
                echo "  $c: $(grep -m1 'Bootstrapped 100%' "$out/$c.log" | cut -c1-80 || echo 'not in log')"
            done
            echo
            echo "HTTP requests nginx served through Tor: $(grep -c 'GET / ' "$out/web.log" || true)"
        } > "$out/summary.txt"
        ;;
    shadow | shadow-markov)
        data=$root/shadow/$target.data
        config=$([ "$target" = shadow ] && echo shadow.yaml || echo shadow-markov.yaml)
        xz -c "$root/shadow/$target.log" > "$out/shadow.log.xz"
        copy_client_logs "$data" "$out"
        for host in 4uthority exit1 exit2; do
            xz -c "$data"/hosts/$host/tor.*.stdout > "$out/tor/$host.tor.log.xz"
        done
        {
            echo "Shadow experiment (shadow/$config), seed 1."
            # Shadow fails the run if any process does not end in its expected_final_state.
            echo "Shadow: $(tail -1 "$root/shadow/$target.err")"
            echo
            shadow_summary "$data"
        } > "$out/summary.txt"
        ;;
    tornet | tornet-markov)
        run=$([ "$target" = tornet ] && echo shadow || echo markov)
        config=$([ "$target" = tornet ] && echo shadow.config.yaml || echo shadow-markov.config.yaml)
        data=$tornet/$run.data
        cp "$tornet/$run.err" "$out/shadow-progress.txt"
        cp "$tornet/$run-time.txt" "$out/shadow-time.txt"
        xz -c "$tornet/$run.log" > "$out/shadow.log.xz"
        for f in stage.log generate.log; do
            [ -f "$work/$f" ] && cp "$work/$f" "$out/tornettools-$f"
        done
        copy_client_logs "$data" "$out"
        {
            echo "tornettools 1% network (tornet/$config), October 2026 Tor data."
            tail -2 "$out/shadow-progress.txt" | tr '\r' '\n' | grep -E 'completed|Progress' | tail -2
            grep -E 'Elapsed|Maximum resident|Exit status' "$out/shadow-time.txt"
            echo
            echo "Background traffic (tornettools' markov and perf clients):"
            for kind in markovclient perfclient; do
                ok=$(cat "$data"/hosts/$kind*/tgen.*.stdout | grep -c stream-success || true)
                err=$(cat "$data"/hosts/$kind*/tgen.*.stdout | grep -c stream-error || true)
                echo "  $kind: $ok streams completed, $err failed"
            done
            echo
            echo "Measured clients:"
            shadow_summary "$data"
        } > "$out/summary.txt"
        ;;
    esac
    echo "logs/$target: $(du -sh "$out" | cut -f1)"
done
