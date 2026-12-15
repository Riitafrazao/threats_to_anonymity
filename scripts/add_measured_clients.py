#!/usr/bin/env python3
"""Adds the measured clients of the correlation experiment to a tornettools network.

tornettools generates a Shadow network scaled down from the real Tor network
(relays, their bandwidths and locations, and background users). This script
adds the same 20 clients as scripts/generate_shadow_experiment.py: client i
fetches a 1 KiB page from its own server-i 25 times with 0.2-1.0 s pauses.
Captures are enabled on these clients and on every exit relay, so
scripts/extract_shadow_flows.py can cut them the same way.

With --traffic markov the clients run TGen's CCS 2018 Markov traffic models
for 90 s instead (as in generate_shadow_experiment.py --traffic markov), and
the result goes to shadow-markov.config.yaml.

Needs PyYAML (it is in the tornettools venv).
Usage: add_measured_clients.py TORNET_DIR [--clients N] [--seed S] [--stop-time SECONDS]
                               [--tgen-start SECONDS] [--traffic pauses|markov]
"""

import argparse
import random
from pathlib import Path

import yaml

from generate_shadow_experiment import (
    FETCHES,
    PAGE_SIZE,
    PAUSES_MS,
    REQUEST_SIZE,
    MARKOV_SESSION,
    TGEN_CLIENT,
    TGEN_MARKOV,
    TGEN_SPREAD,
)

SERVER_GRAPH = """<graphml xmlns="http://graphml.graphdrawing.org/xmlns">
  <key attr.name="serverport" attr.type="string" for="node" id="d0" />
  <graph edgedefault="directed">
    <node id="start">
      <data key="d0">80</data>
    </node>
  </graph>
</graphml>
"""


def is_exit(template_hosts, name):
    defaults = template_hosts / name / "torrc-defaults"
    return defaults.exists() and "exit" in defaults.read_text()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("tornet_dir", type=Path)
    parser.add_argument("--clients", type=int, default=20)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--tgen-start", type=int, default=900)
    parser.add_argument("--stop-time", type=int, default=1200)
    parser.add_argument("--traffic", choices=["pauses", "markov"], default="pauses")
    args = parser.parse_args()
    rng = random.Random(args.seed)

    # The pauses config is edited in place; the markov one is derived from it.
    config = yaml.safe_load((args.tornet_dir / "shadow.config.yaml").read_text())
    suffix = "" if args.traffic == "pauses" else ".markov"
    config_path = args.tornet_dir / (
        "shadow.config.yaml" if args.traffic == "pauses" else "shadow-markov.config.yaml"
    )
    hosts = config["hosts"]
    template_hosts = args.tornet_dir / "shadow.data.template" / "hosts"
    conf = args.tornet_dir / "conf"

    for name in [h for h in hosts if h.startswith(("client-", "server-"))]:
        del hosts[name]

    # Captures on every exit relay.
    exits = [name for name in hosts if is_exit(template_hosts, name)]
    for name in exits:
        hosts[name].setdefault("host_options", {}).update(
            {"pcap_enabled": True, "pcap_capture_size": "100 B"}
        )

    # Put the measured clients and servers where tornettools puts its own.
    markov = [h for name, h in hosts.items() if name.startswith("markovclient")]
    servers = [h for name, h in hosts.items() if name.startswith("server") and "-" not in name]
    tor_proc = next(p for p in markov[0]["processes"] if p["path"].endswith("/tor"))
    tgen_path = next(p for p in markov[0]["processes"] if p["path"].endswith("/tgen"))["path"]

    (conf / "tgen.server-measured.graphml.xml").write_text(SERVER_GRAPH)

    for i in range(1, args.clients + 1):
        client, server = f"client-{i:02}", f"server-{i:02}"

        host_dir = template_hosts / client
        host_dir.mkdir(parents=True, exist_ok=True)
        # tornettools' background clients run with UseEntryGuards 0; the measured
        # clients behave like real Tor clients and keep a guard.
        (host_dir / "torrc").write_text("SocksPort 9000\nUseEntryGuards 1\n")
        (host_dir / "torrc-defaults").write_text(
            "%include ../../../conf/tor.common.torrc\n%include ../../../conf/tor.client.torrc\n"
        )

        graph = conf / f"tgen.{client}{suffix}.graphml.xml"
        if args.traffic == "pauses":
            graph.write_text(
                TGEN_CLIENT.format(
                    server=server,
                    recv=PAGE_SIZE,
                    send=REQUEST_SIZE,
                    count=FETCHES,
                    pauses=",".join(f"{ms} milliseconds" for ms in PAUSES_MS),
                )
            )
        else:
            graph.write_text(
                TGEN_MARKOV.format(
                    server=server,
                    auth_seed=args.seed * 1000 + i,
                    model_seed=args.seed * 100000 + i,
                )
            )

        like = rng.choice(markov)
        start = args.tgen_start + rng.randrange(TGEN_SPREAD)
        tgen_proc = {
            "path": tgen_path,
            "args": f"../../../conf/{graph.name}",
            "environment": {"OPENBLAS_NUM_THREADS": "1"},
            "start_time": start,
            "expected_final_state": {"exited": 0},
        }
        if args.traffic == "markov":
            tgen_proc["shutdown_time"] = start + MARKOV_SESSION
            tgen_proc["shutdown_signal"] = "SIGTERM"
            tgen_proc["expected_final_state"] = {"signaled": "SIGTERM"}
        hosts[client] = {
            "network_node_id": like["network_node_id"],
            "ip_addr": f"100.0.3.{i}",
            "bandwidth_up": like["bandwidth_up"],
            "bandwidth_down": like["bandwidth_down"],
            "host_options": {"pcap_enabled": True, "pcap_capture_size": "100 B"},
            "processes": [dict(tor_proc), tgen_proc],
        }

        like = rng.choice(servers)
        hosts[server] = {
            "network_node_id": like["network_node_id"],
            "ip_addr": f"100.0.4.{i}",
            "bandwidth_up": like["bandwidth_up"],
            "bandwidth_down": like["bandwidth_down"],
            "processes": [
                {
                    "path": tgen_path,
                    "args": "../../../conf/tgen.server-measured.graphml.xml",
                    "environment": {"OPENBLAS_NUM_THREADS": "1"},
                    "start_time": 1,
                    "expected_final_state": "running",
                }
            ],
        }

    config["general"]["stop_time"] = args.stop_time
    config["general"]["seed"] = args.seed
    config_path.write_text(yaml.dump(config, sort_keys=False))
    print(
        f"Wrote {config_path.name}: {args.clients} measured clients ({args.traffic} traffic); "
        f"captures on {len(exits)} exits: {', '.join(exits)}"
    )


if __name__ == "__main__":
    main()
