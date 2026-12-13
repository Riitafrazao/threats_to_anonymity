#!/usr/bin/env python3
"""Local-only receiver for the normal batching test fixture."""
import argparse
import json
import socket
import time


def poll(port, recipient, cursor):
    request = {"type": "recv", "recipient": recipient, "cursor": cursor}
    with socket.create_connection(("127.0.0.1", port), timeout=5) as conn:
        conn.sendall((json.dumps(request) + "\n").encode())
        with conn.makefile("r", encoding="utf-8") as reader:
            return json.loads(reader.readline())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--port", type=int, default=9000)
    args = parser.parse_args()
    cursor = 0
    print(f"[RECEIVER] Polling for {args.name}", flush=True)
    try:
        while True:
            response = poll(args.port, args.name, cursor)
            if response.get("type") != "batch":
                raise RuntimeError(response)
            next_cursor = response["cursor"]
            if next_cursor > cursor:
                print(f"[RECEIVER] Batch {next_cursor}: {len(response['messages'])} matching messages", flush=True)
                for message in response["messages"]:
                    print(json.dumps(message), flush=True)
            cursor = next_cursor
            time.sleep(0.25)
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
