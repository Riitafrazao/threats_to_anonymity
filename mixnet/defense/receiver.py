#!/usr/bin/env python3
"""
receiver.py — receiver for the defended mix
============================================
Like the course's receiver.py, but it stays connected and receives every
batch, opens the sealed bodies addressed to it, and silently discards the
ones it cannot authenticate: those are mix dummies (cover traffic).

Each delivered message prints the latency from the moment the sender sealed
it (the client puts its send time inside the sealed body).

Usage:
    python3 receiver.py --name bob --keys KEYS [--host 127.0.0.1] [--port 9000]
"""

import argparse
import json
import signal
import socket
import sys
import time

from sealed import load_keys, open_sealed


def _interrupt(signum, frame):
    raise KeyboardInterrupt


signal.signal(signal.SIGTERM, _interrupt)
signal.signal(signal.SIGINT, _interrupt)   # background jobs start with SIGINT ignored


def stamp():
    return time.strftime("%H:%M:%S") + f".{int(time.time() * 1000) % 1000:03d}"


def main():
    parser = argparse.ArgumentParser(description="Receiver for the defended mix")
    parser.add_argument("--name", required=True)
    parser.add_argument("--keys", required=True)
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=9000)
    args = parser.parse_args()

    key = load_keys(args.keys)["users"][args.name]
    sock = socket.create_connection((args.host, args.port))
    sock.sendall((json.dumps({"type": "recv", "recipient": args.name}) + "\n").encode())
    print(f"{stamp()} [{args.name}] connected to the mix at {args.host}:{args.port}", flush=True)

    delivered = cover = 0
    reader = sock.makefile("r", encoding="utf-8")
    try:
        for line in reader:
            batch = json.loads(line)
            if batch.get("type") != "batch":
                continue
            now = time.time()
            mine = [m for m in batch["messages"] if m.get("to") == args.name]
            for message in mine:
                plaintext = open_sealed(key, message.get("body", ""))
                if plaintext is None:
                    cover += 1
                    continue
                delivered += 1
                sent_ms, _, text = plaintext.partition(" ")
                latency = now - int(sent_ms) / 1000
                print(f"{stamp()} [{args.name}] DELIVERED from={message['from']!r} "
                      f"latency_ms={latency * 1000:.0f} body={text!r}", flush=True)
            print(f"{stamp()} [{args.name}] batch of {len(batch['messages'])}: "
                  f"{len(mine)} addressed to me, {delivered} delivered and {cover} cover "
                  f"discarded so far", flush=True)
    except KeyboardInterrupt:
        pass
    print(f"{stamp()} [{args.name}] done: {delivered} delivered, {cover} cover discarded",
          file=sys.stderr, flush=True)


if __name__ == "__main__":
    main()
