
#!/usr/bin/env python3
"""Local-only fixture for testing defensive threshold batching."""

import argparse
import json
import random
import socket
import socketserver
import threading
import time
import uuid


COVER_RECIPIENT = "__fixture_cover__"


class MixState:
    def __init__(self, threshold, dummy_count=0, timeout=0.1):
        self.threshold = threshold
        self.dummy_count = dummy_count
        self.pool = []
        self.batches = []
        self.lock = threading.Lock()

        self.heartbeat_sent_at = None
        self.heartbeat_received_at = None
        self.heartbeat_timeout = timeout

    # ========================================================
    # Heartbeat Detection
    # ========================================================

    def heartbeat_status(self):
        if self.heartbeat_sent_at is None:
            return "pending"

        deadline = (
            self.heartbeat_sent_at
            + self.heartbeat_timeout
        )

        if self.heartbeat_received_at is not None:
            if (
                self.heartbeat_sent_at
                <= self.heartbeat_received_at
                <= deadline
            ):
                return "received"

        if time.monotonic() >= deadline:
            return "timeout"

        return "pending"

    # ========================================================
    # Dummy Generation
    # ========================================================

    def generate_dummy(self):
        return {
            "from": "__fixture_mix__",
            "to": COVER_RECIPIENT,
            "body": "synthetic cover message",
            "id": uuid.uuid4().hex[:8],
        }

    def release_batch(self):
        originals = self.pool[:self.threshold]

        dummies = [
            self.generate_dummy()
            for _ in range(self.dummy_count)
        ]

        batch = originals + dummies

        random.shuffle(batch)

        self.batches.append(batch)

        del self.pool[:self.threshold]

        overhead = (
            100.0 * len(dummies) / len(originals)
        )

        print(
            f"[MIX] Batch {len(self.batches)} released",
            flush=True,
        )

        print(
            f"[MIX] Originals: {len(originals)} | "
            f"Dummies: {len(dummies)} | "
            f"Total: {len(batch)} | "
            f"Overhead: {overhead:.2f}%",
            flush=True,
        )

    # ========================================================
    # Message Handling
    # ========================================================

    def send(self, request):
        for field in ("from", "to", "body"):
            if not isinstance(request.get(field), str):
                return {
                    "type": "error",
                    "reason": f"missing or invalid field: {field}",
                }

        if request["to"] == COVER_RECIPIENT:
            return {
                "type": "error",
                "reason": "reserved fixture recipient",
            }

        message = {
            field: request[field]
            for field in ("from", "to", "body")
        }

        message["id"] = uuid.uuid4().hex[:8]

        with self.lock:
            self.pool.append(message)

            if len(self.pool) == self.threshold:
                print(
                    "[MIX] Batch ready; waiting for heartbeat",
                    flush=True,
                )

        return {"type": "ok"}

    def receive(self, request):
        recipient = request.get("recipient")
        cursor = request.get("cursor", 0)

        if (
            not isinstance(recipient, str)
            or type(cursor) is not int
            or cursor < 0
        ):
            return {
                "type": "error",
                "reason": "invalid recipient or cursor",
            }

        with self.lock:
            if cursor >= len(self.batches):
                return {
                    "type": "batch",
                    "messages": [],
                    "cursor": cursor,
                }

            batch = self.batches[cursor]

            return {
                "type": "batch",
                "messages": [
                    message
                    for message in batch
                    if message["to"] == recipient
                ],
                "cursor": cursor + 1,
            }


# ============================================================
# Local Heartbeat
# ============================================================

def send_heartbeat(port, timeout):
    token = uuid.uuid4().hex

    request = {
        "type": "heartbeat",
        "token": token,
    }

    try:
        with socket.create_connection(
            ("127.0.0.1", port),
            timeout=timeout,
        ) as connection:
            connection.settimeout(timeout)

            connection.sendall(
                (json.dumps(request) + "\n").encode()
            )

            with connection.makefile("rb") as stream:
                response = json.loads(
                    stream.readline(4096)
                )

            return response == {
                "type": "heartbeat_ack",
                "token": token,
            }

    except (OSError, ValueError):
        return False


# ============================================================
# Defensive Batch Release
# ============================================================

def heartbeat_worker(state, port, mode, stop):
    attempts = 0

    while not stop.is_set():

        with state.lock:
            ready = len(state.pool) >= state.threshold

        if not ready:
            stop.wait(0.05)
            continue

        attempts += 1

        state.heartbeat_sent_at = time.monotonic()
        state.heartbeat_received_at = None

        print("[HEARTBEAT] Probe started", flush=True)

        # Simulates a missing reply in controlled fixture tests.
        missing = (
            mode == "missing"
            or (mode == "recovery" and attempts == 1)
        )

        if not missing:
            received = send_heartbeat(
                port,
                state.heartbeat_timeout,
            )

            if received:
                state.heartbeat_received_at = time.monotonic()

        # Waits for the deadline if no reply was received.
        if state.heartbeat_received_at is None:
            elapsed = (
                time.monotonic()
                - state.heartbeat_sent_at
            )

            remaining = max(
                0,
                state.heartbeat_timeout - elapsed,
            )

            if stop.wait(remaining):
                break

        status = state.heartbeat_status()

        if status == "received":
            round_trip = (
                state.heartbeat_received_at
                - state.heartbeat_sent_at
            ) * 1000

            print(
                f"[HEARTBEAT] Received | "
                f"RTT: {round_trip:.2f} ms",
                flush=True,
            )

            with state.lock:
                if len(state.pool) >= state.threshold:
                    state.release_batch()

        elif status == "timeout":
            elapsed = (
                time.monotonic()
                - state.heartbeat_sent_at
            ) * 1000

            print(
                f"[HEARTBEAT] Timeout | "
                f"Elapsed: {elapsed:.2f} ms",
                flush=True,
            )

            print(
                "[DEFENSE] Batch held",
                flush=True,
            )

        stop.wait(0.25)


# ============================================================
# Request Handler
# ============================================================

class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        self.request.settimeout(5)

        try:
            line = self.rfile.readline(65537)

            if not line or len(line) > 65536:
                return

            request = json.loads(line)

            if not isinstance(request, dict):
                raise ValueError("expected a JSON object")

            match request.get("type"):
                case "send":
                    response = self.server.state.send(request)

                case "recv":
                    response = self.server.state.receive(request)

                case "heartbeat":
                    response = {
                        "type": "heartbeat_ack",
                        "token": request.get("token"),
                    }

                case _:
                    response = {
                        "type": "error",
                        "reason": "unknown message type",
                    }

        except (ValueError, OSError) as exc:
            response = {
                "type": "error",
                "reason": str(exc),
            }

        self.wfile.write(
            (json.dumps(response) + "\n").encode()
        )


# ============================================================
# Server
# ============================================================

class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument("--port", type=int, default=9000)
    parser.add_argument("--threshold", type=int, default=5)
    parser.add_argument("--dummies", type=int, default=0)

    parser.add_argument(
        "--heartbeat",
        choices=["normal", "missing", "recovery"],
        default="normal",
    )

    parser.add_argument(
        "--timeout-ms",
        type=int,
        default=100,
    )

    args = parser.parse_args()

    if args.threshold < 1:
        parser.error("threshold must be positive")

    if args.dummies < 0:
        parser.error("dummy count cannot be negative")

    if args.timeout_ms < 1:
        parser.error("timeout must be positive")

    stop = threading.Event()

    with Server(("127.0.0.1", args.port), Handler) as server:
        server.state = MixState(
            args.threshold,
            args.dummies,
            args.timeout_ms / 1000,
        )

        worker = threading.Thread(
            target=heartbeat_worker,
            args=(
                server.state,
                args.port,
                args.heartbeat,
                stop,
            ),
            daemon=True,
        )

        print(
            f"[MIX] Listening on 127.0.0.1:{args.port} | "
            f"Threshold: {args.threshold} | "
            f"Dummies: {args.dummies} | "
            f"Heartbeat: {args.heartbeat}",
            flush=True,
        )

        worker.start()

        try:
            server.serve_forever()

        except KeyboardInterrupt:
            pass

        finally:
            stop.set()
            worker.join()


if __name__ == "__main__":
    main()
