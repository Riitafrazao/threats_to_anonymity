
#!/usr/bin/env python3
"""Local-only fixture for testing defensive threshold batching."""

import argparse
import json
import random
import socketserver
import threading
import uuid


COVER_RECIPIENT = "__fixture_cover__"


class MixState:
    def __init__(self, threshold, dummy_count=0):
        self.threshold = threshold
        self.dummy_count = dummy_count
        self.pool = []
        self.batches = []
        self.lock = threading.Lock()

    # Creates a synthetic cover message for local testing.
    def generate_dummy(self):
        return {
            "from": "__fixture_mix__",
            "to": COVER_RECIPIENT,
            "body": "synthetic cover message",
            "id": uuid.uuid4().hex[:8],
        }

    # Creates a batch containing original and dummy messages.
    def release_batch(self):
        original_count = len(self.pool)

        dummies = [
            self.generate_dummy()
            for _ in range(self.dummy_count)
        ]

        batch = self.pool.copy() + dummies

        random.shuffle(batch)

        self.batches.append(batch)
        self.pool.clear()

        overhead = (
            100.0 * len(dummies) / original_count
        )

        print(
            f"[MIX] Batch {len(self.batches)} released",
            flush=True,
        )

        print(
            f"[MIX] Originals: {original_count} | "
            f"Dummies: {len(dummies)} | "
            f"Total: {len(batch)} | "
            f"Overhead: {overhead:.2f}%",
            flush=True,
        )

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
                self.release_batch()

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


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def main():
    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument("--port", type=int, default=9000)
    parser.add_argument("--threshold", type=int, default=5)
    parser.add_argument("--dummies", type=int, default=0)

    args = parser.parse_args()

    if args.threshold < 1:
        parser.error("threshold must be positive")

    if args.dummies < 0:
        parser.error("dummy count cannot be negative")

    with Server(("127.0.0.1", args.port), Handler) as server:
        server.state = MixState(
            args.threshold,
            args.dummies,
        )

        print(
            f"[MIX] Listening on 127.0.0.1:{args.port} | "
            f"Threshold: {args.threshold} | "
            f"Dummies: {args.dummies}",
            flush=True,
        )

        try:
            server.serve_forever()

        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
