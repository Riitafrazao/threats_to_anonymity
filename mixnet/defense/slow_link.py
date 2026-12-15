#!/usr/bin/env python3
"""
slow_link.py — a slow network path in front of the mix
=======================================================
A TCP relay that holds each incoming message for a random delay before
passing it on, so honest messages and heartbeats are "simply slow". Used to
measure how often the heartbeat defense raises a false alarm when nobody is
attacking. Delays are log-normal: median --median-ms, shape --sigma, which
gives a long tail like real network delays.

Usage:
    python3 slow_link.py [--port 9002] [--to-port 9000] [--median-ms 100] [--sigma 1.0] [--seed S]
"""

import argparse
import logging
import math
import random
import signal
import socket
import threading
import time

logging.basicConfig(format="%(asctime)s.%(msecs)03d  [LINK]  %(message)s",
                    datefmt="%H:%M:%S", level=logging.INFO)
log = logging.getLogger("link")


def _interrupt(signum, frame):
    raise KeyboardInterrupt


signal.signal(signal.SIGTERM, _interrupt)
signal.signal(signal.SIGINT, _interrupt)   # background jobs start with SIGINT ignored


def relay(conn, target, delay):
    try:
        data = b""
        while b"\n" not in data:
            chunk = conn.recv(65536)
            if not chunk:
                return
            data += chunk
        time.sleep(delay)
        with socket.create_connection(target, timeout=5) as upstream:
            upstream.sendall(data)
            reply = upstream.makefile("rb").readline()
        conn.sendall(reply)
        log.info("delayed a message by %.0f ms", delay * 1000)
    except OSError as exc:
        log.warning("relay error: %s", exc)
    finally:
        conn.close()


def main():
    parser = argparse.ArgumentParser(description="Delaying relay in front of the mix")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=9002)
    parser.add_argument("--to-host", default="127.0.0.1")
    parser.add_argument("--to-port", type=int, default=9000)
    parser.add_argument("--median-ms", type=float, default=100.0)
    parser.add_argument("--sigma", type=float, default=1.0)
    parser.add_argument("--seed", type=int)
    args = parser.parse_args()

    rng = random.Random(args.seed)
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind((args.host, args.port))
    server.listen(64)
    log.info("Slow link on %s:%d -> %s:%d, log-normal delay median %.0f ms sigma %.2f",
             args.host, args.port, args.to_host, args.to_port, args.median_ms, args.sigma)
    while True:
        conn, _ = server.accept()
        delay = rng.lognormvariate(math.log(args.median_ms / 1000), args.sigma)
        threading.Thread(target=relay, args=(conn, (args.to_host, args.to_port), delay),
                         daemon=True).start()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
