#!/usr/bin/env python3
"""
Part 3: runs the course's proxy and our unmodified Lab 8 attack server against
the defended mix (mixnet/defense/) and measures each defense.

Every component runs as its own process with its own log, under
logs/n1-defenses/. Results go to results/n1_defenses_*.csv and
results/n1_defenses.txt.

Experiments
  attack     : R rounds per configuration of the Lab 8 attack (victim alice,
               6 honest senders, random order). Outcome per round: the attack
               server's own verdict (ATTACK SUCCEEDED / ATTACK FAILED), or no
               batch at all (the mix held it). Also the heartbeat detection time.
  overhead   : no attacker; Poisson honest traffic straight to the mix; honest
               latency (send -> delivery) and extra messages per configuration.
  falsealarm : no attacker; honest traffic and heartbeats cross a slow link
               (log-normal delay); heartbeat alarms per timeout = false alarms.
  detection  : attack rounds with heartbeats at each timeout of the sweep.

Usage: python3 scripts/run_n1_defenses.py [--rounds 10] [--only attack,overhead,falsealarm,detection,summary]
"""

import argparse
import ast
import csv
import json
import os
import random
import re
import signal
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFENSE = ROOT / "mixnet" / "defense"
COURSE = ROOT / "mixnet" / "course"
ATTACK = ROOT / "mixnet" / "attack_server.py"
LOGS = ROOT / "logs" / "n1-defenses"
RESULTS = ROOT / "results"
sys.path.insert(0, str(DEFENSE))
from client import send  # noqa: E402
from sealed import load_keys, make_keys  # noqa: E402

THRESHOLD = 5
HONEST = ["bob", "carol", "dave", "eve", "frank", "grace"]
VICTIM, VICTIM_TO = "alice", "bob"
HB_INTERVAL = 0.5
HB_TIMEOUT = 0.5
TIMEOUTS = [0.25, 0.5, 1.0, 2.0]
CONFIGS = {
    "undefended": {},
    "dummies-1": {"dummies": 1},
    "dummies-2": {"dummies": 2},
    "dummies-4": {"dummies": 4},
    "heartbeat": {"heartbeat": HB_TIMEOUT},
    "combined": {"dummies": 2, "heartbeat": HB_TIMEOUT},
}


def stamp():
    t = time.time()
    return time.strftime("%H:%M:%S", time.localtime(t)) + f".{int(t * 1000) % 1000:03d}"


def seconds(hms):
    h, m, s = hms.split(":")
    return int(h) * 3600 + int(m) * 60 + float(s)


class Components:
    """Starts each component as its own process with its own log."""

    def __init__(self, directory):
        self.dir = directory
        self.dir.mkdir(parents=True, exist_ok=True)
        self.procs = []

    def start(self, name, script, *args):
        log = open(self.dir / f"{name}.log", "w")
        proc = subprocess.Popen([sys.executable, "-u", str(script), *map(str, args)],
                                stdout=log, stderr=subprocess.STDOUT, cwd=script.parent)
        self.procs.append((proc, log))
        return self.dir / f"{name}.log"

    def stop(self):
        for proc, _ in reversed(self.procs):
            if proc.poll() is None:
                proc.send_signal(signal.SIGTERM)
        for proc, log in self.procs:
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
            log.close()
        self.procs = []


def wait_for(path, pattern, timeout):
    end = time.monotonic() + timeout
    regex = re.compile(pattern)
    while time.monotonic() < end:
        try:
            if regex.search(path.read_text()):
                return True
        except FileNotFoundError:
            pass
        time.sleep(0.05)
    return False


def mix_args(keys, config, entry_port):
    if not config:
        return COURSE / "mix_server.py", ["--threshold", THRESHOLD]
    args = ["--keys", keys, "--threshold", THRESHOLD, "--dummies", config.get("dummies", 0)]
    if "heartbeat" in config:
        args += ["--heartbeat-interval", HB_INTERVAL, "--heartbeat-timeout", config["heartbeat"],
                 "--entry-port", entry_port]
    return DEFENSE / "mix_server.py", args


def final_stats(mix_log):
    stats = re.findall(r"STATS (\{.*\})", mix_log.read_text())
    return json.loads(stats[-1]) if stats else {}


# ---------------------------------------------------------------------------
# Attack rounds
# ---------------------------------------------------------------------------

def attack_round(directory, keys_path, keys, config, rng, wait_after=6.0):
    c = Components(directory)
    try:
        attack_log = c.start("attack_server", ATTACK, "--victim", VICTIM, "--threshold", THRESHOLD)
        assert wait_for(attack_log, "Attack server on", 5)
        proxy_log = c.start("proxy", COURSE / "proxy.py")
        assert wait_for(proxy_log, "Waiting for connections", 5)
        # The mix starts last: the attacker is already isolating it from its first second.
        script, args = mix_args(keys_path, config, 9001)
        mix_log = c.start("mix", script, *args)
        assert wait_for(mix_log, "listening", 5)
        assert wait_for(proxy_log, "Batch listener registered", 5)
        receiver_log = c.start("receiver_bob", DEFENSE / "receiver.py", "--name", "bob", "--keys", keys_path)
        assert wait_for(receiver_log, "connected", 5)

        order = HONEST + [VICTIM]
        rng.shuffle(order)
        victim_sent = None
        with open(directory / "clients.log", "w") as clients:
            for sender in order:
                to = VICTIM_TO if sender == VICTIM else rng.choice([u for u in HONEST if u != sender])
                text = f"hello from {sender}"
                when = stamp()
                reply = send("127.0.0.1", 9001, sender, to, text, keys)
                clients.write(f"{when} {sender} -> {to}: {text}  reply={reply}\n")
                if sender == VICTIM:
                    victim_sent = when
                time.sleep(rng.choice([0.0, 0.1, 0.2, 0.3]))
        wait_for(attack_log, r"ATTACK (SUCCEEDED|FAILED)", wait_after)
    finally:
        c.stop()

    text = attack_log.read_text()
    mix_text = mix_log.read_text()
    row = {"outcome": "no batch (held)", "unknown": "", "p_guess_recipient": "", "p_guess_with_from": "",
           "detection_s": "", "detection_after_victim_s": "", "mix_dummies": 0, "heartbeats_sent": 0,
           "suppressed": ""}
    if "ATTACK SUCCEEDED" in text:
        row.update(outcome="succeeded", unknown=1, p_guess_recipient=1.0, p_guess_with_from=1.0)
        row["suppressed"] = re.search(r"(\d+) honest messages suppressed", text).group(1)
    elif m := re.search(r"ATTACK FAILED for batch #\d+: \d+ messages, \d+ dummies, (\d+) unknown: (\[.*\])", text):
        unknown = ast.literal_eval(m.group(2))  # (from, to) pairs logged by the attack server
        to_bob = sum(1 for _, to in unknown if to == VICTIM_TO)
        from_alice = [to for frm, to in unknown if frm == VICTIM]
        row.update(outcome="failed (extra unknown messages)", unknown=len(unknown),
                   p_guess_recipient=round(to_bob / len(unknown), 3),
                   p_guess_with_from=round(from_alice.count(VICTIM_TO) / len(from_alice), 3))
    drops = re.findall(r"Dropping message from .* \((\d+) suppressed", text)
    if drops and not row["suppressed"]:
        row["suppressed"] = drops[-1]
    start = re.search(r"^(\S+)\s+\[MIX\].*listening", mix_text, re.M)
    alarm = re.search(r"^(\S+)\s+\[MIX\].*ALARM", mix_text, re.M)
    if start and alarm:
        row["detection_s"] = round(seconds(alarm.group(1)) - seconds(start.group(1)), 3)
        row["detection_after_victim_s"] = round(seconds(alarm.group(1)) - seconds(victim_sent), 3)
    stats = final_stats(mix_log)
    row["mix_dummies"] = stats.get("mix_dummies", 0)
    row["heartbeats_sent"] = stats.get("heartbeats_sent", 0)
    return row


def run_attacks(keys_path, keys, rounds, configs, name, out_csv):
    rows = []
    for config_name, config in configs.items():
        for r in range(1, rounds + 1):
            directory = LOGS / name / config_name / f"round-{r:02d}"
            row = attack_round(directory, keys_path, keys, config, random.Random(1000 * r + len(config_name)))
            row = {"config": config_name, "round": r, **row}
            rows.append(row)
            print(f"  {name} {config_name} round {r}: {row['outcome']}"
                  + (f", alarm after {row['detection_s']} s" if row["detection_s"] != "" else ""), flush=True)
    with open(out_csv, "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    return rows


# ---------------------------------------------------------------------------
# No-attack runs: overhead, latency, false alarms
# ---------------------------------------------------------------------------

def honest_run(directory, keys_path, config, duration, slow=None, seed=1):
    """Honest Poisson traffic, no attacker. slow = (median_ms, sigma) puts a slow link in front."""
    c = Components(directory)
    try:
        entry = 9000
        if slow:
            link_log = c.start("slow_link", DEFENSE / "slow_link.py", "--port", 9002, "--to-port", 9000,
                               "--median-ms", slow[0], "--sigma", slow[1], "--seed", seed)
            assert wait_for(link_log, "Slow link on", 5)
            entry = 9002
        script, args = mix_args(keys_path, config, entry)
        mix_log = c.start("mix", script, *args)
        assert wait_for(mix_log, "listening", 5)
        receivers = []
        for name in HONEST:
            log = c.start(f"receiver_{name}", DEFENSE / "receiver.py", "--name", name, "--keys", keys_path)
            assert wait_for(log, "connected", 5)
            receivers.append(log)
        users_log = c.start("honest_users", DEFENSE / "honest_users.py", "--keys", keys_path,
                            "--port", entry, "--rate", 2.0, "--duration", duration, "--seed", seed)
        assert wait_for(users_log, r"done: \d+ messages", duration + 20)
        time.sleep(3.0)   # let the last batch out
    finally:
        c.stop()

    sent = int(re.search(r"done: (\d+) messages", users_log.read_text()).group(1))
    latencies = [int(x) for log in receivers for x in re.findall(r"latency_ms=(\d+)", log.read_text())]
    stats = final_stats(mix_log) if config else {}
    extra = stats.get("mix_dummies", 0) + stats.get("heartbeats_sent", 0)
    mix_text = mix_log.read_text()
    batches = len(re.findall(r"BATCH #\d+ FIRED", mix_text))
    return {
        "honest_sent": sent,
        "delivered": len(latencies),
        "batches": batches,
        "mix_dummies": stats.get("mix_dummies", 0),
        "heartbeats_sent": stats.get("heartbeats_sent", 0),
        "extra_messages_per_honest": round(extra / sent, 3) if sent else "",
        "latency_mean_ms": round(statistics.mean(latencies)) if latencies else "",
        "latency_median_ms": round(statistics.median(latencies)) if latencies else "",
        "latency_p95_ms": round(sorted(latencies)[int(0.95 * (len(latencies) - 1))]) if latencies else "",
        "alarms": stats.get("alarms", 0),
        "late_heartbeats": stats.get("heartbeats_late", 0),
        "false_alarm_rate": round(stats["alarms"] / stats["heartbeats_sent"], 3)
        if stats.get("heartbeats_sent") else "",
    }


def write_csv(rows, path):
    with open(path, "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)


def read_csv(path):
    with open(path) as f:
        return list(csv.DictReader(f))


def mean(values):
    values = [float(v) for v in values if v != ""]
    return statistics.mean(values) if values else None


def summarize():
    """Writes results/n1_defenses.txt from the CSVs."""
    attack = read_csv(RESULTS / "n1_defenses_attack.csv")
    overhead = read_csv(RESULTS / "n1_defenses_overhead.csv")
    alarms = read_csv(RESULTS / "n1_defenses_false_alarms.csv")
    detection = read_csv(RESULTS / "n1_defenses_detection.csv")
    fmt = lambda v, f="{:.2f}": "-" if v is None else f.format(v)  # noqa: E731
    lines = [
        "Part 3: Lab 8 N-1 attack (course proxy + our unmodified attack server) against the defended mix",
        f"threshold {THRESHOLD}, victim {VICTIM} -> {VICTIM_TO}, 6 honest senders; heartbeats every "
        f"{HB_INTERVAL} s on average (exponential), timeout {HB_TIMEOUT} s unless stated",
        "",
        "Attack outcome per round (the attack server's own verdict)",
        f"{'config':<12} {'rounds':>6} {'succeeded':>9} {'extra unknown':>13} {'held':>5} "
        f"{'mean unknown':>12} {'P(guess) hidden':>15} {'P(guess) from':>13} {'detect s':>8}",
    ]
    for config in dict.fromkeys(r["config"] for r in attack):
        rows = [r for r in attack if r["config"] == config]
        count = lambda key: sum(r["outcome"] == key for r in rows)  # noqa: E731
        lines.append(
            f"{config:<12} {len(rows):>6} {count('succeeded'):>9} "
            f"{count('failed (extra unknown messages)'):>13} {count('no batch (held)'):>5} "
            f"{fmt(mean(r['unknown'] for r in rows)):>12} "
            f"{fmt(mean(r['p_guess_recipient'] for r in rows)):>15} "
            f"{fmt(mean(r['p_guess_with_from'] for r in rows)):>13} "
            f"{fmt(mean(r['detection_s'] for r in rows)):>8}")
    lines += [
        "P(guess) hidden: chance that an attacker who cannot read the sender of output messages picks",
        "  the victim's recipient among the unknown messages left in the batch (1.00 = attack succeeds).",
        "P(guess) from: the same for an attacker who reads the plaintext 'from' field of the output.",
        "detect s: seconds from the start of the isolation (the mix starts behind the attacker) to the",
        "  first heartbeat ALARM.",
        "",
        "Overhead without attacker (Poisson honest traffic, 2 msg/s, straight to the mix)",
        f"{'config':<12} {'sent':>5} {'delivered':>9} {'batches':>7} {'dummies':>7} {'heartbeats':>10} "
        f"{'extra/honest':>12} {'median ms':>9} {'mean ms':>7} {'p95 ms':>6}",
    ]
    for r in overhead:
        lines.append(
            f"{r['config']:<12} {r['honest_sent']:>5} {r['delivered']:>9} {r['batches']:>7} "
            f"{r['mix_dummies']:>7} {r['heartbeats_sent']:>10} {r['extra_messages_per_honest']:>12} "
            f"{r['latency_median_ms']:>9} {r['latency_mean_ms']:>7} {r['latency_p95_ms']:>6}")
    lines += [
        "",
        "Heartbeat false alarms without attacker: every message crosses a slow link with log-normal",
        "delay (median 100 ms, sigma 1.0); an alarm is a false alarm because nothing is dropped",
        f"{'timeout s':>9} {'heartbeats':>10} {'alarms':>6} {'false alarm rate':>16} {'late arrived':>12} "
        f"{'median ms':>9} {'p95 ms':>6} {'detect s (attack)':>17}",
    ]
    for r in alarms:
        rows = [d for d in detection if d["config"] == f"timeout-{r['heartbeat_timeout_s']}"]
        lines.append(
            f"{r['heartbeat_timeout_s']:>9} {r['heartbeats_sent']:>10} {r['alarms']:>6} "
            f"{r['false_alarm_rate']:>16} {r['late_heartbeats']:>12} {r['latency_median_ms']:>9} "
            f"{r['latency_p95_ms']:>6} {fmt(mean(d['detection_s'] for d in rows)):>17}")
    held = sum(d["outcome"] == "no batch (held)" for d in detection)
    lines.append(f"detection rounds: attack held in {held} of {len(detection)} rounds")
    text = "\n".join(lines) + "\n"
    (RESULTS / "n1_defenses.txt").write_text(text)
    print(text)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--rounds", type=int, default=10)
    parser.add_argument("--duration", type=float, default=30.0)
    parser.add_argument("--only", default="attack,overhead,falsealarm,detection,summary")
    args = parser.parse_args()
    only = set(args.only.split(","))

    LOGS.mkdir(parents=True, exist_ok=True)
    keys_path = LOGS / "keys.json"
    if not keys_path.exists():
        make_keys(keys_path)
    keys = load_keys(keys_path)

    if "attack" in only:
        print("Attack rounds", flush=True)
        run_attacks(keys_path, keys, args.rounds, CONFIGS, "attack", RESULTS / "n1_defenses_attack.csv")

    if "overhead" in only:
        print("Overhead without attacker", flush=True)
        rows = []
        for name, config in CONFIGS.items():
            row = {"config": name, **honest_run(LOGS / "overhead" / name, keys_path, config, args.duration)}
            rows.append(row)
            print(f"  {row}", flush=True)
        write_csv(rows, RESULTS / "n1_defenses_overhead.csv")

    if "falsealarm" in only:
        print("False alarms over a slow link (median 100 ms, sigma 1.0)", flush=True)
        rows = []
        for timeout in TIMEOUTS:
            row = {"heartbeat_timeout_s": timeout,
                   **honest_run(LOGS / "falsealarm" / f"timeout-{timeout}", keys_path,
                                {"heartbeat": timeout}, args.duration + 10, slow=(100, 1.0))}
            rows.append(row)
            print(f"  {row}", flush=True)
        write_csv(rows, RESULTS / "n1_defenses_false_alarms.csv")

    if "detection" in only:
        print("Detection time per timeout", flush=True)
        configs = {f"timeout-{t}": {"heartbeat": t} for t in TIMEOUTS}
        run_attacks(keys_path, keys, max(args.rounds // 2, 1), configs, "detection",
                    RESULTS / "n1_defenses_detection.csv")

    if "summary" in only:
        summarize()


if __name__ == "__main__":
    main()
