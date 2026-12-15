#!/usr/bin/env python3
"""
honest_users.py — background honest traffic for the defended mix
=================================================================
Simulates the honest users of the directory sending sealed messages to each
other as a Poisson process (exponential gaps of mean 1/--rate seconds), for
--duration seconds. Used to measure the latency and message overhead of the
defenses when nobody is attacking.

Usage:
    python3 honest_users.py --keys KEYS [--port 9000] [--rate 2.0] [--duration 30] [--seed S]
"""

import argparse
import random
import threading
import time

from client import send
from sealed import HONEST_USERS, load_keys


def stamp():
    return time.strftime("%H:%M:%S") + f".{int(time.time() * 1000) % 1000:03d}"


def main():
    parser = argparse.ArgumentParser(description="Poisson honest traffic")
    parser.add_argument("--keys", required=True)
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=9000)
    parser.add_argument("--rate", type=float, default=2.0, help="messages per second, all users")
    parser.add_argument("--duration", type=float, default=30.0)
    parser.add_argument("--seed", type=int)
    args = parser.parse_args()

    keys = load_keys(args.keys)
    rng = random.Random(args.seed)
    users = [u for u in HONEST_USERS if u != "alice"]   # alice is the victim in the attack runs
    end = time.monotonic() + args.duration
    threads, count = [], 0

    def one(sender, recipient, text):
        try:
            send(args.host, args.port, sender, recipient, text, keys)
            print(f"{stamp()} SENT {sender} -> {recipient}: {text}", flush=True)
        except OSError as exc:
            print(f"{stamp()} FAILED {sender} -> {recipient}: {exc}", flush=True)

    while True:
        time.sleep(rng.expovariate(args.rate))
        if time.monotonic() >= end:
            break
        sender, recipient = rng.sample(users, 2)
        count += 1
        t = threading.Thread(target=one, args=(sender, recipient, f"msg {count} from {sender}"))
        t.start()
        threads.append(t)
    for t in threads:
        t.join()
    print(f"{stamp()} done: {count} messages", flush=True)


if __name__ == "__main__":
    main()
