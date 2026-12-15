#!/usr/bin/env python3
"""
client.py — client for the defended mix
========================================
Sends one message, like the Lab 8 client (src/bin/client.rs), but the body is
sealed for the recipient (see sealed.py), so it is indistinguishable from the
mix's dummies and heartbeats. The send time goes inside the sealed body so
the receiver can measure latency.

Usage:
    python3 client.py --name alice --keys KEYS --send bob "hello" [--host 127.0.0.1] [--port 9001]
"""

import argparse
import json
import socket
import sys
import time

from sealed import load_keys, seal


def send(host, port, sender, recipient, text, keys):
    body = seal(keys["users"][recipient], f"{int(time.time() * 1000)} {text}")
    request = {"type": "send", "from": sender, "to": recipient, "body": body}
    with socket.create_connection((host, port), timeout=5) as conn:
        conn.sendall((json.dumps(request) + "\n").encode())
        reply = conn.makefile("r", encoding="utf-8").readline()
    if not reply:
        raise ConnectionError("server closed the connection")
    return json.loads(reply)


def main():
    parser = argparse.ArgumentParser(description="Client for the defended mix")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=9001)
    parser.add_argument("--name", required=True)
    parser.add_argument("--keys", required=True)
    parser.add_argument("--send", nargs=2, required=True, metavar=("RECIPIENT", "BODY"))
    args = parser.parse_args()

    reply = send(args.host, args.port, args.name, args.send[0], args.send[1], load_keys(args.keys))
    if reply.get("type") != "ok":
        sys.exit(f"Server error: {reply}")
    print("Message sent successfully.")


if __name__ == "__main__":
    main()
