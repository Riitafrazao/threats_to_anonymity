#!/usr/bin/env python3
"""Cuts the Shadow experiment's captures into one client/exit PCAP pair per client.

Same observation points as the Docker capture (Lab 7):
  client side: tcp from client-i to its guard's ORPort
               (like `tcp and dst host <guard> and dst port 9001`)
  exit side:   tcp from any exit to server-i port 80, merged over all exits
               (like `tcp and dst host <server> and dst port 80`)

Only packets from client-i's TGen start until 1 s after it exits are kept, as
tcpdump in the Docker script runs only around the 25 fetches. The guard is the relay that
client-i sends the most packets to in that window, and the ORPort is the port it
sends them to. Exits are all non-client hosts that have a capture (eth0.pcap):
the experiment generators enable captures only on clients and exits.

Usage: extract_shadow_flows.py [shadow_data_dir] [output_dir]
Writes <output_dir>/client-NN/{client,exit}.pcap and the ground truth
<output_dir>/flows.csv (which client, guard, server and exits each pair is).
"""

import struct
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LINKTYPE_RAW = 101


def read_pcap(path):
    """Yields (timestamp_us, src_ip, dst_ip, dst_port, raw) for TCP/IPv4 packets."""
    data = path.read_bytes()
    magic = struct.unpack("<I", data[:4])[0]
    if magic != 0xA1B2C3D4:
        raise ValueError(f"{path}: unsupported pcap format")
    if struct.unpack("<I", data[20:24])[0] != LINKTYPE_RAW:
        raise ValueError(f"{path}: expected raw IP link type")
    pos = 24
    while pos + 16 <= len(data):
        sec, usec, incl, orig = struct.unpack("<IIII", data[pos : pos + 16])
        raw = data[pos : pos + 16 + incl]
        pkt = data[pos + 16 : pos + 16 + incl]
        pos += 16 + incl
        if len(pkt) < 24 or pkt[0] >> 4 != 4 or pkt[9] != 6:
            continue
        ihl = (pkt[0] & 0x0F) * 4
        src = ".".join(map(str, pkt[12:16]))
        dst = ".".join(map(str, pkt[16:20]))
        dport = struct.unpack(">H", pkt[ihl + 2 : ihl + 4])[0]
        yield sec * 1_000_000 + usec, src, dst, dport, raw


def write_pcap(path, packets):
    header = struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, LINKTYPE_RAW)
    path.write_bytes(header + b"".join(raw for *_, raw in packets))


SIM_EPOCH = 946684800  # Shadow's clock starts at 2000-01-01; its pcaps start at 0
GRACE_US = 1_000_000  # keep 1 s after TGen exits, so the last fetch's teardown is in


def tgen_window(host_dir):
    """Returns the TGen process's (start, end) in microseconds of simulated time."""
    lines = next(host_dir.glob("tgen.*.stdout")).read_text().splitlines()
    stamp = lambda line: round((float(line.split()[2]) - SIM_EPOCH) * 1_000_000)
    return stamp(lines[0]), stamp(lines[-1]) + GRACE_US


def main():
    data_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "shadow" / "shadow.data"
    out_dir = Path(sys.argv[2]) if len(sys.argv) > 2 else ROOT / "data" / "pcaps" / "shadow"
    hosts = data_dir / "hosts"

    client_dirs = sorted(hosts.glob("client-*"))
    server_ips = {f"100.0.4.{int(d.name.split('-')[1])}" for d in client_dirs}

    # Packets from the exits to the measured servers, as (packet, exit name) in
    # time order over all exits. Other exit traffic is dropped while reading, as
    # the exits of a tornettools network carry a lot of background traffic.
    exit_dirs = sorted(
        d for d in hosts.iterdir() if (d / "eth0.pcap").exists() and not d.name.startswith("client-")
    )
    exit_packets = sorted(
        (p, exit_dir.name)
        for exit_dir in exit_dirs
        for p in read_pcap(exit_dir / "eth0.pcap")
        if p[2] in server_ips and p[3] == 80
    )

    out_dir.mkdir(parents=True, exist_ok=True)
    # Ground truth: client-i's traffic enters at `guard` and leaves the exits
    # in `exits` towards server-i; the two traces of a row are the same session.
    rows = [
        "session,client_ip,guard,or_port,server,server_ip,exits,"
        "client_packets,exit_packets,start_s,end_s"
    ]
    for client_dir in client_dirs:
        n = int(client_dir.name.split("-")[1])
        client_ip, server_ip = f"100.0.3.{n}", f"100.0.4.{n}"
        start, end = tgen_window(client_dir)
        in_window = lambda t: start <= t <= end

        sent = [
            p for p in read_pcap(client_dir / "eth0.pcap") if in_window(p[0]) and p[1] == client_ip
        ]
        guard, or_port = Counter((p[2], p[3]) for p in sent).most_common(1)[0][0]
        client = [p for p in sent if p[2] == guard and p[3] == or_port]

        to_server = [
            (p, name)
            for p, name in exit_packets
            if in_window(p[0]) and p[2] == server_ip and p[3] == 80
        ]
        exit_side = [p for p, _ in to_server]
        exits = sorted({name for _, name in to_server})

        session = out_dir / client_dir.name
        session.mkdir(exist_ok=True)
        write_pcap(session / "client.pcap", client)
        write_pcap(session / "exit.pcap", exit_side)
        rows.append(
            f"{client_dir.name},{client_ip},{guard},{or_port},server-{n:02},{server_ip},"
            f"{'+'.join(exits)},{len(client)},{len(exit_side)},"
            f"{start / 1e6:.3f},{(end - GRACE_US) / 1e6:.3f}"
        )
        print(rows[-1])

    (out_dir / "flows.csv").write_text("\n".join(rows) + "\n")


if __name__ == "__main__":
    main()
