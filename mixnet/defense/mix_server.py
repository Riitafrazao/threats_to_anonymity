#!/usr/bin/env python3
"""
mix_server.py — threshold mix with N-1 defenses based on false traffic
=======================================================================
The course's mix_server.py (mixnet/course/) with two defenses added. The
wire protocol is unchanged, so the course's proxy.py and our attack server
run against it unmodified.

Defense 1 — mix dummies (--dummies K [--dummies-max M]):
    When a batch fires the mix adds K (or a uniform random number in K..M)
    dummy messages of its own. They are added inside the mix, after the
    proxy, so the attacker cannot drop them. Each dummy has a "from" and a
    "to" drawn from the user directory and a random body the size of a
    sealed body, so it looks like an honest message. The N-1 attacker
    subtracts its own N-1 dummies and is left with 1 + K unknown messages.

Defense 2 — heartbeats (--heartbeat-interval S --heartbeat-timeout T):
    The mix sends itself heartbeat messages through the same entry point
    honest clients use (the proxy in Lab 8), at exponential intervals of
    mean S. A heartbeat is an ordinary sealed message between two of the
    mix's pseudonyms, which are listed in the directory among the real
    users. It joins the pool and leaves in a batch like any message.
    - A heartbeat that has not arrived T seconds after it was sent raises
      an ALARM: someone between the clients and the mix is dropping traffic.
    - A full pool is released only after a heartbeat sent after the pool
      became full has arrived. While the path is cut no batch fires, so an
      attacker who drops everything but the victim never sees the victim's
      batch. A slow heartbeat only delays the batch until it arrives.

Usage:
    python3 mix_server.py --keys KEYS [--threshold 5] [--dummies 0] [--dummies-max M]
                          [--heartbeat-interval 0] [--heartbeat-timeout 0.5]
                          [--entry-host 127.0.0.1] [--entry-port 9001]

Wire protocol (newline-delimited JSON over TCP), as in the course mix:
    Client -> Mix  {"type": "send", "from": "alice", "to": "bob", "body": "..."}
    Client -> Mix  {"type": "recv", "recipient": "bob"}
    Mix -> Client  {"type": "ok"} | {"type": "batch", "messages": [...]} | {"type": "error", ...}
"""

import argparse
import json
import logging
import random
import signal
import socket
import threading
import time
import uuid

from sealed import load_keys, open_sealed, random_body, seal

logging.basicConfig(
    format="%(asctime)s.%(msecs)03d  [MIX]  %(levelname)-7s  %(message)s",
    datefmt="%H:%M:%S",
    level=logging.INFO,
)
log = logging.getLogger("mix")


def _interrupt(signum, frame):
    raise KeyboardInterrupt


signal.signal(signal.SIGTERM, _interrupt)
signal.signal(signal.SIGINT, _interrupt)   # background jobs start with SIGINT ignored


class DefendedMix:
    def __init__(self, threshold, dummies, dummies_max, directory, heartbeat_key,
                 heartbeat_timeout, heartbeats_on):
        self.threshold = threshold
        self.dummies = dummies
        self.dummies_max = max(dummies_max, dummies)
        self.directory = directory
        self.heartbeat_key = heartbeat_key
        self.heartbeat_timeout = heartbeat_timeout
        self.heartbeats_on = heartbeats_on

        self.lock = threading.Lock()
        self.pool = []
        self.waiting_clients = []
        self.batch_index = 0

        # heartbeat state
        self.pending = {}           # token -> sent time (monotonic) of heartbeats not yet arrived
        self.alarmed = set()        # tokens that already raised an alarm
        self.full_since = None      # when the pool reached the threshold
        self.holding_logged = False

        # counters
        self.stats = dict(honest=0, heartbeats_sent=0, heartbeats_arrived=0,
                          heartbeats_late=0, alarms=0, mix_dummies=0, batches=0)

    # -- incoming "send" ------------------------------------------------------
    def submit(self, message):
        message = {**message, "id": str(uuid.uuid4())[:8]}
        heartbeat = self._heartbeat_token(message.get("body", ""))
        with self.lock:
            self.pool.append(message)
            if heartbeat is not None:
                self._heartbeat_arrived(heartbeat)
            else:
                self.stats["honest"] += 1
            log.info("Pool: %d/%d  (new msg id=%s%s)", len(self.pool), self.threshold,
                     message["id"], "  [heartbeat]" if heartbeat else "")
            self._maybe_flush(fresh_heartbeat_sent_at=heartbeat[1] if heartbeat else None)

    def _heartbeat_token(self, body):
        if not self.heartbeats_on:
            return None
        plaintext = open_sealed(self.heartbeat_key, body)
        if plaintext is None or not plaintext.startswith("heartbeat "):
            return None
        token = plaintext.split()[1]
        sent_at = self.pending.get(token)
        return (token, sent_at) if sent_at is not None else None

    def _heartbeat_arrived(self, heartbeat):
        token, sent_at = heartbeat
        del self.pending[token]
        rtt = time.monotonic() - sent_at
        self.stats["heartbeats_arrived"] += 1
        if token in self.alarmed:
            self.alarmed.discard(token)
            self.stats["heartbeats_late"] += 1
            log.warning("HEARTBEAT %s arrived LATE after %.0f ms (its alarm was a false alarm "
                        "if no one is dropping traffic)", token, rtt * 1000)
        else:
            log.info("HEARTBEAT %s arrived after %.1f ms", token, rtt * 1000)
        if not self.alarmed and self.holding_logged:
            log.info("Heartbeats are arriving again — path to the mix is open")

    # -- batch release ----------------------------------------------------------
    def _maybe_flush(self, fresh_heartbeat_sent_at=None):
        if len(self.pool) < self.threshold:
            return
        if not self.heartbeats_on:
            self._flush_locked()
            return
        now = time.monotonic()
        if self.full_since is None:
            self.full_since = now
            log.info("Pool full — waiting for a heartbeat sent from now on before releasing")
            if self.alarmed and not self.holding_logged:
                self.holding_logged = True
                log.warning("HOLDING the batch (%d messages): heartbeats are missing", len(self.pool))
            return
        if fresh_heartbeat_sent_at is not None and fresh_heartbeat_sent_at >= self.full_since:
            log.info("Fresh heartbeat arrived %.0f ms after the pool filled — releasing",
                     (now - self.full_since) * 1000)
            self._flush_locked()

    def _flush_locked(self):
        batch = list(self.pool)
        originals = len(batch)
        count = random.randint(self.dummies, self.dummies_max) if self.dummies_max else 0
        for _ in range(count):
            sender, recipient = random.sample(self.directory, 2)
            batch.append({"from": sender, "to": recipient, "body": random_body(),
                          "id": str(uuid.uuid4())[:8]})
        random.shuffle(batch)
        self.pool = []
        self.full_since = None
        self.holding_logged = False
        self.batch_index += 1
        self.stats["batches"] += 1
        self.stats["mix_dummies"] += count
        log.info("*** BATCH #%d FIRED — %d messages (%d received + %d mix dummies, shuffled) ***",
                 self.batch_index, len(batch), originals, count)
        payload = (json.dumps({"type": "batch", "messages": batch}) + "\n").encode()
        still_waiting = []
        for sock, recipient in self.waiting_clients:
            try:
                sock.sendall(payload)
                still_waiting.append((sock, recipient))
            except OSError:
                pass
        self.waiting_clients = still_waiting

    def register_waiter(self, sock, recipient):
        with self.lock:
            self.waiting_clients.append((sock, recipient))
            log.info("Waiter registered for recipient=%s (%d total waiters)",
                     recipient, len(self.waiting_clients))

    # -- heartbeat sender and watchdog ------------------------------------------
    def new_heartbeat(self):
        token = uuid.uuid4().hex[:12]
        with self.lock:
            self.pending[token] = time.monotonic()
            self.stats["heartbeats_sent"] += 1
        return token

    def watchdog(self):
        """Raise an alarm for every heartbeat that misses its deadline."""
        with self.lock:
            now = time.monotonic()
            for token, sent_at in self.pending.items():
                if token in self.alarmed or now - sent_at < self.heartbeat_timeout:
                    continue
                self.alarmed.add(token)
                self.stats["alarms"] += 1
                log.warning("ALARM: heartbeat %s not received %.0f ms after it was sent — "
                            "traffic to the mix is being dropped (possible N-1 attack)",
                            token, (now - sent_at) * 1000)
                if len(self.pool) >= self.threshold and not self.holding_logged:
                    self.holding_logged = True
                    log.warning("HOLDING the batch (%d messages) until heartbeats arrive again",
                                len(self.pool))

    def log_stats(self):
        with self.lock:
            log.info("STATS %s", json.dumps({**self.stats, "pool": len(self.pool),
                                              "pending_heartbeats": len(self.pending)}))


def heartbeat_sender(mix, keys, entry, interval, stop):
    """Sends sealed heartbeats between the mix's pseudonyms through the entry point."""
    pseudonyms = keys["mix_pseudonyms"]
    while not stop.wait(random.expovariate(1.0 / interval)):
        token = mix.new_heartbeat()
        sender, recipient = random.sample(pseudonyms, 2)
        body = seal(mix.heartbeat_key, f"heartbeat {token}")
        request = {"type": "send", "from": sender, "to": recipient, "body": body}
        log.info("HEARTBEAT %s sent via %s:%d (%s -> %s)", token, *entry, sender, recipient)
        threading.Thread(target=_send_one, args=(entry, request, token), daemon=True).start()


def _send_one(entry, request, token):
    try:
        with socket.create_connection(entry, timeout=5) as conn:
            conn.sendall((json.dumps(request) + "\n").encode())
            conn.makefile("r").readline()   # the proxy answers "ok" even when it drops
    except OSError as exc:
        log.warning("HEARTBEAT %s could not be sent: %s", token, exc)


def handle_client(conn, addr, mix):
    try:
        data = b""
        while b"\n" not in data:
            chunk = conn.recv(65536)
            if not chunk:
                return
            data += chunk
        request = json.loads(data.split(b"\n")[0].decode())
        kind = request.get("type")
        if kind == "send":
            for field in ("from", "to", "body"):
                if field not in request:
                    _send(conn, {"type": "error", "reason": f"missing field: {field}"})
                    return
            mix.submit({k: request[k] for k in ("from", "to", "body")})
            _send(conn, {"type": "ok"})
        elif kind == "recv":
            recipient = request.get("recipient")
            if not recipient:
                _send(conn, {"type": "error", "reason": "missing field: recipient"})
                return
            mix.register_waiter(conn, recipient)
            try:
                while conn.recv(1):
                    pass
            except OSError:
                pass
            with mix.lock:
                mix.waiting_clients = [(s, r) for (s, r) in mix.waiting_clients if s is not conn]
        else:
            _send(conn, {"type": "error", "reason": f"unknown type: {kind}"})
    except (json.JSONDecodeError, OSError) as exc:
        log.warning("Client %s:%d error: %s", *addr, exc)
    finally:
        conn.close()


def _send(sock, obj):
    sock.sendall((json.dumps(obj) + "\n").encode())


def main():
    parser = argparse.ArgumentParser(description="Threshold mix with N-1 defenses")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=9000)
    parser.add_argument("--threshold", type=int, default=5)
    parser.add_argument("--keys", required=True, help="keys file from sealed.py")
    parser.add_argument("--dummies", type=int, default=0, help="mix dummies added to every batch")
    parser.add_argument("--dummies-max", type=int, default=0,
                        help="if larger than --dummies, add a uniform random number in [dummies, max]")
    parser.add_argument("--heartbeat-interval", type=float, default=0.0,
                        help="mean seconds between heartbeats (exponential); 0 disables heartbeats")
    parser.add_argument("--heartbeat-timeout", type=float, default=0.5,
                        help="seconds after which a missing heartbeat raises an alarm")
    parser.add_argument("--entry-host", default="127.0.0.1",
                        help="where honest clients send (the proxy in Lab 8)")
    parser.add_argument("--entry-port", type=int, default=9001)
    args = parser.parse_args()

    keys = load_keys(args.keys)
    mix = DefendedMix(args.threshold, args.dummies, args.dummies_max, sorted(keys["users"]),
                      keys["heartbeat_key"], args.heartbeat_timeout, args.heartbeat_interval > 0)

    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    server.bind((args.host, args.port))
    server.listen(64)
    log.info("Mix server listening on %s:%d  (threshold=%d, dummies=%d..%d, heartbeats=%s)",
             args.host, args.port, args.threshold, args.dummies, max(args.dummies, args.dummies_max),
             f"every {args.heartbeat_interval}s via {args.entry_host}:{args.entry_port}, "
             f"timeout {args.heartbeat_timeout}s" if mix.heartbeats_on else "off")

    stop = threading.Event()
    if mix.heartbeats_on:
        threading.Thread(target=heartbeat_sender,
                         args=(mix, keys, (args.entry_host, args.entry_port),
                               args.heartbeat_interval, stop), daemon=True).start()

        def watch():
            while not stop.wait(0.02):
                mix.watchdog()
        threading.Thread(target=watch, daemon=True).start()

    def stats():
        while not stop.wait(5.0):
            mix.log_stats()
    threading.Thread(target=stats, daemon=True).start()

    try:
        while True:
            conn, addr = server.accept()
            threading.Thread(target=handle_client, args=(conn, addr, mix), daemon=True).start()
    except KeyboardInterrupt:
        pass
    finally:
        stop.set()
        mix.log_stats()


if __name__ == "__main__":
    main()
