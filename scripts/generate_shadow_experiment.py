#!/usr/bin/env python3
"""Generates the Shadow traffic-correlation experiment in shadow/.

The Tor network (1 directory authority, 4 guard relays, 2 exits) comes from
Shadow's Tor example. On top of it this script adds N Tor clients that run at
the same time. Client i fetches a small page from its own web server
server-i, 25 times, with a random 0.2-1.0 s pause between fetches, as in the
Docker capture script. Because every client has its own server, the exit-side
traffic to server-i is known to belong to client i (ground truth).

With --traffic markov, each client instead runs TGen's Markov traffic models
from the CCS 2018 Tor traffic study (the models tornettools gives its
background users): flows about every 4 s, each with a realistic number of
streams and realistic packet timing, for 90 s. This is the bursty, variable
traffic the project asks for in Shadow; the default "pauses" traffic mimics
the Docker curl loop so the two networks can be compared directly.

Writes shadow/shadow.yaml (pauses) or shadow/shadow-markov.yaml (markov), and
the clients' TGen graphs conf/tgen.client-NN[.markov].graphml.xml.

Usage: generate_shadow_experiment.py [--clients N] [--seed S] [--traffic pauses|markov]
"""

import argparse
import random
import shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "shadow"
TEMPLATE_HOSTS = ROOT / "shadow.data.template" / "hosts"

FETCHES = 25
PAGE_SIZE = "1 KiB"  # about the size of the nginx page in the Docker network
REQUEST_SIZE = "100 bytes"
PAUSES_MS = range(200, 1001, 10)  # 0.2-1.0 s, uniform

TGEN_START = 900  # seconds; Tor clients have bootstrapped by then
MARKOV_SESSION = 90  # seconds of Markov traffic per client
TGEN_SPREAD = 30  # clients start within 30 s of each other, so they overlap
STOP_TIME = "25 min"

RELAYS = {
    # name: (ip, network node)
    "4uthority": ("100.0.0.1", 0),
    "relay1": ("100.0.1.1", 0),
    "relay2": ("100.0.1.2", 1),
    "relay3": ("100.0.1.3", 2),
    "relay4": ("100.0.1.4", 1),
    "exit1": ("100.0.2.1", 0),
    "exit2": ("100.0.2.2", 2),
}

# Three locations; latency in ms between each pair (and within each).
LATENCIES = {(0, 0): 10, (1, 1): 10, (2, 2): 10, (0, 1): 40, (0, 2): 80, (1, 2): 60}

TGEN_CLIENT = """<graphml xmlns="http://graphml.graphdrawing.org/xmlns">
  <key attr.name="socksproxy" attr.type="string" for="node" id="d7" />
  <key attr.name="peers" attr.type="string" for="node" id="d5" />
  <key attr.name="sendsize" attr.type="string" for="node" id="d3" />
  <key attr.name="recvsize" attr.type="string" for="node" id="d2" />
  <key attr.name="count" attr.type="string" for="node" id="d1" />
  <key attr.name="time" attr.type="string" for="node" id="d0" />
  <graph edgedefault="directed">
    <node id="start">
      <data key="d5">{server}:80</data>
      <data key="d7">localhost:9000</data>
    </node>
    <node id="stream">
      <data key="d2">{recv}</data>
      <data key="d3">{send}</data>
    </node>
    <node id="end">
      <data key="d1">{count}</data>
    </node>
    <node id="pause">
      <data key="d0">{pauses}</data>
    </node>
    <edge source="start" target="stream" />
    <edge source="stream" target="end" />
    <edge source="end" target="pause" />
    <edge source="pause" target="start" />
  </graph>
</graphml>
"""


# Markov traffic: the CCS 2018 flow, stream and packet models (copied from a
# tornettools-generated network). The traffic action never ends on its own, so
# Shadow stops TGen after MARKOV_SESSION seconds.
TGEN_MARKOV = """<graphml xmlns="http://graphml.graphdrawing.org/xmlns">
  <key attr.name="markovmodelseed" attr.type="string" for="node" id="d11" />
  <key attr.name="packetmodelmode" attr.type="string" for="node" id="d10" />
  <key attr.name="packetmodelpath" attr.type="string" for="node" id="d9" />
  <key attr.name="streammodelpath" attr.type="string" for="node" id="d8" />
  <key attr.name="flowmodelpath" attr.type="string" for="node" id="d7" />
  <key attr.name="socksauthseed" attr.type="string" for="node" id="d6" />
  <key attr.name="timeout" attr.type="string" for="node" id="d5" />
  <key attr.name="stallout" attr.type="string" for="node" id="d4" />
  <key attr.name="peers" attr.type="string" for="node" id="d3" />
  <key attr.name="socksproxy" attr.type="string" for="node" id="d2" />
  <graph edgedefault="directed">
    <node id="start">
      <data key="d2">localhost:9000</data>
      <data key="d3">{server}:80</data>
      <data key="d4">5 minutes</data>
      <data key="d5">10 minutes</data>
    </node>
    <node id="traffic">
      <data key="d6">{auth_seed}</data>
      <data key="d7">../../../conf/tgen.tor-flowmodel-4026846usec.graphml</data>
      <data key="d8">../../../conf/tgen.tor-streammodel-ccs2018.graphml</data>
      <data key="d9">../../../conf/tgen.tor-packetmodel-ccs2018.graphml</data>
      <data key="d10">path</data>
      <data key="d11">{model_seed}</data>
    </node>
    <edge source="start" target="traffic" />
  </graph>
</graphml>
"""


def network_graph():
    nodes = "".join(
        f'        node [\n          id {n}\n          host_bandwidth_down "100 Mbit"\n'
        f'          host_bandwidth_up "100 Mbit"\n        ]\n'
        for n in range(3)
    )
    edges = "".join(
        f'        edge [\n          source {a}\n          target {b}\n'
        f'          latency "{ms} ms"\n          packet_loss 0.0\n        ]\n'
        for (a, b), ms in LATENCIES.items()
    )
    return f"      graph [\n        directed 0\n{nodes}{edges}      ]\n"


def tor_host(name, ip, node, start, pcap=False):
    lines = [
        f"  {name}:",
        f"    network_node_id: {node}",
        f"    ip_addr: {ip}",
    ]
    if pcap:
        lines += ["    host_options:", "      pcap_enabled: true", "      pcap_capture_size: 100 B"]
    lines += [
        "    processes:",
        "    - path: tor",
        f"      args: --Address {name} --Nickname {name.replace('-', '')}",
        "            --defaults-torrc torrc-defaults -f torrc",
        f"      start_time: {start}",
        "      expected_final_state: running",
    ]
    return lines


def tgen(args, start, final, shutdown=None):
    lines = [
        "    - path: tgen",
        '      environment: { OPENBLAS_NUM_THREADS: "1" }',
        f"      args: {args}",
        f"      start_time: {start}",
    ]
    if shutdown is not None:
        lines += [f"      shutdown_time: {shutdown}", "      shutdown_signal: SIGTERM"]
    return lines + [f"      expected_final_state: {final}"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--clients", type=int, default=20)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--traffic", choices=["pauses", "markov"], default="pauses")
    args = parser.parse_args()
    rng = random.Random(args.seed)

    suffix = "" if args.traffic == "pauses" else ".markov"
    config = ROOT / ("shadow.yaml" if args.traffic == "pauses" else "shadow-markov.yaml")

    for old in TEMPLATE_HOSTS.glob("client-*"):
        shutil.rmtree(old)
    for old in (ROOT / "conf").glob(f"tgen.client-??{suffix}.graphml.xml"):
        old.unlink()

    out = [
        "# Generated by scripts/generate_shadow_experiment.py; do not edit by hand.",
        "general:",
        f"  stop_time: {STOP_TIME}",
        f"  seed: {args.seed}",
        "network:",
        "  graph:",
        "    type: gml",
        "    inline: |",
        network_graph().rstrip("\n"),
        "hosts:",
    ]

    for name, (ip, node) in RELAYS.items():
        start = 1 if name == "4uthority" else 60
        out += tor_host(name, ip, node, start, pcap=name.startswith("exit"))

    for i in range(1, args.clients + 1):
        client, server = f"client-{i:02}", f"server-{i:02}"

        host_dir = TEMPLATE_HOSTS / client
        host_dir.mkdir(parents=True)
        (host_dir / "torrc").write_text("")
        (host_dir / "torrc-defaults").write_text(
            "%include ../../../conf/tor.common.torrc\n%include ../../../conf/tor.client.torrc\n"
        )

        graph = ROOT / "conf" / f"tgen.{client}{suffix}.graphml.xml"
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

        out += tor_host(client, f"100.0.3.{i}", rng.randrange(3), 300, pcap=True)
        start = TGEN_START + rng.randrange(TGEN_SPREAD)
        if args.traffic == "pauses":
            out += tgen(f"../../../conf/{graph.name}", start, "{exited: 0}")
        else:
            out += tgen(
                f"../../../conf/{graph.name}",
                start,
                "{signaled: SIGTERM}",
                shutdown=start + MARKOV_SESSION,
            )

        out += [
            f"  {server}:",
            f"    network_node_id: {rng.randrange(3)}",
            f"    ip_addr: 100.0.4.{i}",
            "    processes:",
        ]
        out += tgen("../../../conf/tgen.server.graphml.xml", 1, "running")

    config.write_text("\n".join(out) + "\n")
    print(f"Wrote {config} with {args.clients} clients ({args.traffic} traffic, seed {args.seed})")


if __name__ == "__main__":
    main()
