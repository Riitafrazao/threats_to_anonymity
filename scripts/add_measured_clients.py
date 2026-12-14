#!/usr/bin/env python3
"""Adds the measured clients of the correlation experiment to a tornettools network.

tornettools generates a Shadow network scaled down from the real Tor network
(relays, their bandwidths and locations, and background users). This script
adds the same 20 clients as scripts/generate_shadow_experiment.py: client i
fetches a 1 KiB page from its own server-i 25 times with 0.2-1.0 s pauses.
Captures are enabled on these clients and on every exit relay, so
scripts/extract_shadow_flows.py can cut them the same way.

Needs PyYAML (it is in the tornettools venv).
Usage: add_measured_clients.py TORNET_DIR [--clients N] [--seed S] [--stop-time SECONDS]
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
    TGEN_CLIENT,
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
    args = parser.parse_args()
    rng = random.Random(args.seed)

    config_path = args.tornet_dir / "shadow.config.yaml"
    config = yaml.safe_load(config_path.read_text())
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

        graph = conf / f"tgen.{client}.graphml.xml"
        graph.write_text(
            TGEN_CLIENT.format(
                server=server,
                recv=PAGE_SIZE,
                send=REQUEST_SIZE,
                count=FETCHES,
                pauses=",".join(f"{ms} milliseconds" for ms in PAUSES_MS),
            )
        )

        like = rng.choice(markov)
        hosts[client] = {
            "network_node_id": like["network_node_id"],
            "ip_addr": f"100.0.3.{i}",
            "bandwidth_up": like["bandwidth_up"],
            "bandwidth_down": like["bandwidth_down"],
            "host_options": {"pcap_enabled": True, "pcap_capture_size": "100 B"},
            "processes": [
                dict(tor_proc),
                {
                    "path": tgen_path,
                    "args": f"../../../conf/{graph.name}",
                    "environment": {"OPENBLAS_NUM_THREADS": "1"},
                    "start_time": args.tgen_start + rng.randrange(TGEN_SPREAD),
                    "expected_final_state": {"exited": 0},
                },
            ],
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
    print(f"Added {args.clients} measured clients; captures on {len(exits)} exits: {', '.join(exits)}")


if __name__ == "__main__":
    main()
