# Threshold mix and the N-1 attack (Lab 8)

| File | What | Origin |
|---|---|---|
| [course/mix_server.py](course/mix_server.py) | Threshold mix: collects N messages, shuffles them and sends the batch to every waiting receiver | Course code, unmodified |
| [course/receiver.py](course/receiver.py) | Waits for the next batch and prints the messages addressed to it (`--show-all`: the whole batch) | Course code, unmodified |
| [course/proxy.py](course/proxy.py) | The adversary's network position: intercepts every `send` and asks the attack server whether to forward or drop it | Course code, unmodified |
| [attack_server.py](attack_server.py) | **Our attack server**: the N-1 attack logic | Ours |
| [../src/bin/client.rs](../src/bin/client.rs) | **Our client**: sends one message and prints the mix's answer | Ours |

The course files were copied unchanged from the "View code" / "Show code" boxes of the project page.

## The client

```bash
cargo build --release --bin client
target/release/client --name alice --send bob "meet me at noon"               # straight to the mix (port 9000)
target/release/client --port 9001 --name alice --send bob "meet me at noon"   # through the proxy
```

Options: `--host` (default 127.0.0.1), `--port` (default 9000), `--name` (the sender), `--send RECIPIENT BODY`. It opens one TCP connection, sends `{"type": "send", "from", "to", "body"}` as one JSON line, prints `Message sent successfully.` on `{"type": "ok"}`, and exits with an error on `{"type": "error"}`.

## The attack server

```bash
python3 mixnet/attack_server.py --victim alice
```

Options: `--victim` (required), `--port` (8080, where `proxy.py` expects it), `--threshold` (the mix's N, default 5), `--mix-host`/`--mix-port` (127.0.0.1:9000), `--interval` (seconds between checks, 0.5).

What it does, following the project's attack logic:

1. **`POST /message`** (from the proxy, for every intercepted message): the victim's message is forwarded and every other message is dropped. The proxy answers the dropped client with a fake `ok`, so the client notices nothing.
2. **Every `--interval` seconds:** once the victim's message has gone through, it sends N − 1 dummy messages straight to the mix, one TCP connection each, in the mix's own format, with bodies `__dummy_NNNN__<random>__`. It remembers the bodies.
3. **`POST /batch`** (from the proxy, when a batch fires): it removes its own dummies by their bodies. If exactly one message is left and it is the victim's, it logs `ATTACK SUCCEEDED: 'alice' -> 'bob'`.

One change from the pseudo-code in the project text: after the flood starts, honest messages are still dropped until the victim's batch has fired, instead of being forwarded right away. Otherwise an honest message that arrives during the flood can land in the victim's batch, and two unknown messages would be left.

## Running it by hand (one terminal per component)

```bash
python3 mixnet/course/mix_server.py --threshold 5               # terminal 1
python3 mixnet/attack_server.py --victim alice                  # terminal 2
python3 mixnet/course/proxy.py                                  # terminal 3 (port 9001)
python3 mixnet/course/receiver.py --name bob --show-all         # terminal 4
target/release/client --port 9001 --name carol --send dave "hi"     # terminal 5: honest senders...
target/release/client --port 9001 --name alice --send bob "secret"  # ...and the victim
```

## Running it automatically

```bash
scripts/run_n1_attack.sh 10 5    # baseline + 10 attack rounds, threshold 5
```

It starts every component as its own process with its own log in `logs/n1-attack/round-NN/` (`mix.log`, `proxy.log`, `attack_server.log`, `receiver.log`, `clients.log`):

- **Round 0** checks the mix without an attacker: 5 clients send straight to the mix, and the receiver gets the batch.
- **Rounds 1–10** send 6 honest messages and alice's through the proxy, in a random order.

Result: **the attack succeeded in 10 of 10 rounds** ([logs/n1-attack/summary.txt](../logs/n1-attack/summary.txt)). The recipient was identified 0.01–0.46 s after alice sent, and 1–6 honest messages were suppressed per round.

## Defenses (Part 3)

The defended mix, client and receiver are in [defense/](defense/), with their own [README](defense/README.md). The proxy and the attack server above run against them unchanged.
