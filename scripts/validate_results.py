#!/usr/bin/env python3
"""Checks the Rust results independently, with SciPy and NumPy.

For each captured dataset (Docker, Shadow, tornettools) it
  1. checks that every packet in the PCAPs matches the capture filter,
     and that every exit trace holds exactly 25 fetches;
  2. recomputes Pearson (scipy.stats.pearsonr), cross-correlation (a loop of
     scipy.stats.pearsonr over lags -10..10) and DTW (a NumPy implementation)
     for every client/exit pair, and compares them with results/<name>_scores.csv;
  3. recomputes top-1 accuracy and the TPR/FPR at the percentile thresholds and
     compares them with results/<name>_flow_evaluation.txt;
  4. also runs cross-correlation over the PDF's full lag range 0..|exit|-|client|.

Needs NumPy and SciPy (both are in the tornettools venv):
  ~/.local/venvs/tornettools/bin/python scripts/validate_results.py
Exits with status 1 if any check fails.
"""

import csv
import re
import struct
import sys
from pathlib import Path

import numpy as np
from scipy.stats import pearsonr

ROOT = Path(__file__).resolve().parent.parent
MAX_LAG = 10
FETCHES = 25
TOLERANCE = 1e-9

DATASETS = {
    "docker": ROOT / "data" / "pcaps" / "docker",
    "shadow": ROOT / "data" / "pcaps" / "shadow",
    "tornet": ROOT / "data" / "pcaps" / "tornet",
}

failures = []


def check(ok, message):
    print(("  ok   " if ok else "  FAIL ") + message)
    if not ok:
        failures.append(message)


# ---------------------------------------------------------------- PCAP reading


def read_pcap(path):
    """Returns [(timestamp_us, src, dst, dport, tcp_flags, payload_start)]."""
    data = path.read_bytes()
    magic = struct.unpack("<I", data[:4])[0]
    nano = {0xA1B2C3D4: False, 0xA1B23C4D: True}[magic]
    link = struct.unpack("<I", data[20:24])[0]
    offset = {1: 14, 101: 0}[link]  # Ethernet or raw IP
    packets, pos = [], 24
    while pos + 16 <= len(data):
        sec, frac, incl, _ = struct.unpack("<IIII", data[pos : pos + 16])
        pkt = data[pos + 16 + offset : pos + 16 + incl]
        pos += 16 + incl
        ts = sec * 1_000_000 + (frac // 1000 if nano else frac)
        ihl = (pkt[0] & 0x0F) * 4
        tcp = pkt[ihl:]
        packets.append(
            (
                ts,
                ".".join(map(str, pkt[12:16])),
                ".".join(map(str, pkt[16:20])),
                struct.unpack(">H", tcp[2:4])[0],
                tcp[13],
                bytes(tcp[(tcp[12] >> 4) * 4 :][:3]),
                pkt[9],
            )
        )
    return packets


def ipats(packets):
    ts = np.array([p[0] for p in packets], dtype=np.int64)
    return np.diff(ts).astype(np.float64)


# ------------------------------------------------- independent implementations


def pearson(x, y):
    n = min(len(x), len(y))
    return pearsonr(x[:n], y[:n]).statistic


def cross_correlation(x, y, lags):
    """Best Pearson over the given lags (lag < 0 drops the start of x, lag > 0
    the start of y); at least 90% of the shorter flow must overlap."""
    min_overlap = max(-(-min(len(x), len(y)) * 9 // 10), 2)
    best = None
    for lag in lags:
        sx, sy = (-lag, 0) if lag < 0 else (0, lag)
        n = min(len(x) - sx, len(y) - sy)
        if n < min_overlap:
            continue
        r = pearsonr(x[sx : sx + n], y[sy : sy + n]).statistic
        if best is None or r > best[1] or (r == best[1] and abs(lag) < abs(best[0])):
            best = (lag, r)
    return best


def dtw(x, y):
    """DTW over relative differences |a-b|/max(a,b), as 1 / (1 + cost / max(n, m))."""
    cost = np.abs(x[:, None] - y[None, :]) / np.maximum(np.maximum(x[:, None], y[None, :]), 1)
    acc = np.full((len(x) + 1, len(y) + 1), np.inf)
    acc[0, 0] = 0.0
    for i in range(1, len(x) + 1):
        for j in range(1, len(y) + 1):
            acc[i, j] = cost[i - 1, j - 1] + min(acc[i - 1, j - 1], acc[i - 1, j], acc[i, j - 1])
    return 1.0 / (1.0 + acc[-1, -1] / max(len(x), len(y)))


# --------------------------------------------------------------------- checks


def ground_truth(directory):
    path = directory / "flows.csv"
    return {row["session"]: row for row in csv.DictReader(path.open())} if path.exists() else {}


def check_filters(name, directory, sessions):
    truth = ground_truth(directory)
    bad, fetch_counts = 0, set()
    for session in sessions:
        client = read_pcap(directory / session / "client.pcap")
        exit_ = read_pcap(directory / session / "exit.pcap")
        if name == "docker":
            guard, server = ("10.5.1.20", 9001), ("10.5.1.50", 80)
        else:
            row = truth[session]
            guard, server = (row["guard"], int(row["or_port"])), (row["server_ip"], 80)
            bad += sum(p[1] != row["client_ip"] for p in client)
        bad += sum((p[2], p[3]) != guard or p[6] != 6 for p in client)
        bad += sum((p[2], p[3]) != server or p[6] != 6 for p in exit_)
        syns = sum(1 for p in exit_ if p[4] & 0x02 and not p[4] & 0x10)
        gets = sum(1 for p in exit_ if p[5] == b"GET")
        fetch_counts.add(gets if name == "docker" else syns)
    check(bad == 0, f"{name}: all packets match the capture filters ({bad} outside)")
    check(
        fetch_counts == {FETCHES},
        f"{name}: every exit trace holds {FETCHES} fetches "
        f"({'HTTP GETs' if name == 'docker' else 'TCP connections'}: {sorted(fetch_counts)})",
    )


def percentile_thresholds(scores):
    s = np.sort(scores)
    return [s[int(round((len(s) - 1) * q))] for q in (0.1, 0.3, 0.5, 0.7, 0.9)]


def reported_rates(path):
    """Parses '=== ... Sessions ===' blocks of a *_flow_evaluation.txt file."""
    text = path.read_text().split("Network Sessions ===")[1]
    out = {}
    for block in re.split(r"\nMethod: ", text)[1:]:
        method = block.split("\n")[0].strip()
        top1 = float(re.search(r"Top-1 Accuracy: ([\d.]+)%", block).group(1))
        rates = [(float(t), float(p), float(f)) for t, p, f in re.findall(
            r"Threshold: (-?[\d.]+) \| TPR: ([\d.]+)% \| FPR: ([\d.]+)%", block)]
        out[method] = (top1, rates)
    return out


def main():
    for name, directory in DATASETS.items():
        print(f"\n== {name} ({directory.relative_to(ROOT)})")
        sessions = sorted(
            d.name for d in directory.iterdir()
            if (d / "client.pcap").exists() and (d / "exit.pcap").exists()
        )
        check_filters(name, directory, sessions)

        clients = [ipats(read_pcap(directory / s / "client.pcap")) for s in sessions]
        exits = [ipats(read_pcap(directory / s / "exit.pcap")) for s in sessions]
        n = len(sessions)

        ours = np.zeros((3, n, n))
        full_range = np.zeros((n, n))
        for i in range(n):
            for j in range(n):
                ours[0, i, j] = pearson(clients[i], exits[j])
                ours[1, i, j] = cross_correlation(clients[i], exits[j], range(-MAX_LAG, MAX_LAG + 1))[1]
                ours[2, i, j] = dtw(clients[i], exits[j])
                lags = range(0, len(exits[j]) - len(clients[i]) + 1)
                full_range[i, j] = cross_correlation(clients[i], exits[j], lags)[1]

        rust = np.zeros((3, n, n))
        for row in csv.DictReader((ROOT / "results" / f"{name}_scores.csv").open()):
            i, j = int(row["client"]), int(row["exit"])
            check_row = row["matching"] == ("true" if i == j else "false")
            if not check_row:
                check(False, f"{name}: matching flag of pair {i},{j}")
            for m, key in enumerate(["pearson", "cross_correlation", "dtw"]):
                rust[m, i, j] = float(row[key])

        reported = reported_rates(ROOT / "results" / f"{name}_flow_evaluation.txt")
        for m, method in enumerate(["Pearson", "Cross-Correlation", "DTW"]):
            diff = np.max(np.abs(ours[m] - rust[m]))
            check(diff < TOLERANCE, f"{name}: {method} matches Rust (max difference {diff:.1e})")

            top1 = 100 * np.mean([all(ours[m, i, i] > ours[m, i, j] for j in range(n) if j != i) for i in range(n)])
            match = np.eye(n, dtype=bool)
            rates = []
            for t in percentile_thresholds(ours[m].ravel()):
                pred = ours[m] >= t
                rates.append((100 * pred[match].mean(), 100 * pred[~match].mean()))
            rep_top1, rep_rates = reported[method]
            same = abs(top1 - rep_top1) < 0.01 and all(
                abs(a - c) < 0.01 and abs(b - d) < 0.01 for (a, b), (_, c, d) in zip(rates, rep_rates)
            )
            check(same, f"{name}: {method} top-1 {top1:.0f}% and TPR/FPR match the reported numbers")

        first = sum(all(full_range[i, i] > full_range[i, j] for j in range(n) if j != i) for i in range(n))
        print(f"  info cross-correlation over the PDF's full lag range: own exit first in {first}/{n}")

    print(f"\n{'All checks passed.' if not failures else f'{len(failures)} check(s) FAILED.'}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
