# Part 3: defending the Lab 8 mix against the N-1 attack

The course's mix (`../course/mix_server.py`) with two false-traffic defenses:
mix dummies and heartbeats. It also adds a client and a receiver that seal
message bodies. The course's `proxy.py` and our Lab 8 attack server
(`../attack_server.py`) are **not modified**: they run exactly as in Lab 8.
The wire protocol (newline-delimited JSON) is unchanged too.

| File | What it is |
|---|---|
| `mix_server.py` | The defended mix. It is the course mix plus `--dummies` (mix dummies) and `--heartbeat-interval/--heartbeat-timeout` (heartbeats). |
| `client.py` | The Lab 8 client, except that it seals the body for the recipient. |
| `receiver.py` | It stays connected, opens the sealed bodies addressed to it and discards the cover. It prints the latency of every message. |
| `sealed.py` | Body sealing (stdlib only) and the keys/directory file. |
| `honest_users.py` | Background honest traffic, a Poisson process. Used for the overhead runs. |
| `slow_link.py` | A relay that delays every message by a log-normal delay. Used for the false-alarm runs. |
| `../../scripts/run_n1_defenses.py` | Runs every experiment, with each component as its own process and its own log. |

## What the attacker can see (our assumption)

The adversary is the Lab 8 one. It controls the proxy, the link between the
senders and the mix:
- **Input side:** it sees every message's `from`, `to` and body, and can drop
  any of them.
- **Mix side:** it can send messages straight to the mix.
- **Output side:** it sees every batch the mix fires.

It cannot see inside the mix, and it does not have the users' keys.

In Lab 8 bodies are plaintext, so false traffic is easy to spot: a body that
says "dummy", or `"from": "mix"`. We therefore make one format change:
**bodies are sealed end-to-end for the recipient.** Every body on the wire is
the base64 of `nonce || ciphertext || tag`, always 232 bytes. This is
realistic because every deployed messaging system encrypts end-to-end, and a
mixnet does too (Sphinx packets have a fixed size). Under this assumption:
- A **mix dummy** is 232 random bytes. Without the recipient's key you cannot
  tell random bytes from a ciphertext. Its `from` and `to` are drawn from the
  public user directory.
- A **heartbeat** is a real sealed message, sealed with the mix's own key and
  sent between two of the mix's pseudonyms (`heidi`, `ivan`, `judy`,
  `mallory`, `niaj`, `olivia`). These are listed in the directory among the
  real users.
- The receiver discards every body that does not authenticate under its key.

Keys are symmetric keys in a keys file, standing in for the public keys of a
directory. The encryption is SHA-256 in counter mode with HMAC-SHA256. It is
an exercise and should not be used as real cryptography.

## Defense 1: mix dummies (`--dummies K`)

When a batch fires, the mix adds K dummies of its own and shuffles them in.
`--dummies-max M` makes the count uniform in K..M.

- **Where the dummies go:** they are added inside the mix, after the proxy, so
  the attacker cannot drop them. They are addressed to real users, not to a
  cover address the attacker could subtract.
- **What it does to the attack:** the attacker subtracts its own N−1 dummies
  and is left with 1 + K unknown messages, not 1. The attack server's own test
  ("exactly one unknown message, from the victim") therefore fails.
- **How many:** an attacker that cannot see who sent each output message has
  to guess the victim's recipient among the 1 + K messages. More dummies give
  a lower guess probability but cost more overhead (K/N extra messages per
  batch).

## Defense 2: heartbeats (`--heartbeat-interval S --heartbeat-timeout T`)

The mix sends sealed heartbeats to itself through the same entry point honest
clients use: the proxy, port 9001. They are sent at exponential intervals of
mean S, so their timing does not depend on the pool. A heartbeat joins the
pool and leaves in a batch like any message. A heartbeat that vanished from
the output would show the attacker which messages were heartbeats.

- **Detection:** a heartbeat that has not reached the mix T seconds after it
  was sent raises an `ALARM`, logged by the mix.
- **Response:** a full pool is released only after a heartbeat sent *after*
  the pool filled has arrived. An attacker that drops everything but the
  victim also drops the heartbeats, so the victim's batch never fires.
- **A heartbeat that is only slow** delays the batch until it arrives. A false
  alarm therefore costs latency, never messages.

## Running it by hand (one terminal per component, as in Lab 8)

```bash
cd mixnet/defense
python3 sealed.py keys.json                       # once: keys and user directory

# terminal 1: attack server (unchanged, Lab 8)
python3 ../attack_server.py --victim alice --threshold 5
# terminal 2: course proxy (unchanged)
python3 ../course/proxy.py
# terminal 3: defended mix, both defenses
python3 mix_server.py --keys keys.json --threshold 5 --dummies 2 \
    --heartbeat-interval 0.5 --heartbeat-timeout 0.5 --entry-port 9001
# terminal 4: receiver
python3 receiver.py --name bob --keys keys.json
# terminal 5: honest senders and the victim, through the proxy
for u in carol dave eve frank grace; do python3 client.py --keys keys.json --name $u --send bob "hi from $u"; done
python3 client.py --keys keys.json --name alice --send bob "hello"
```

With `--dummies 2` alone, the attack server logs
`ATTACK FAILED for batch #1: 7 messages, 4 dummies, 3 unknown`. With
heartbeats, the mix logs `ALARM: heartbeat ... not received` and
`HOLDING the batch`, and the attack server never sees a batch.

## Running all the experiments

```bash
python3 scripts/run_n1_defenses.py --rounds 10
```

This takes about 20 minutes. It writes:
- logs of every component, per round, to `logs/n1-defenses/{attack,overhead,falsealarm,detection}/`;
- `results/n1_defenses_{attack,overhead,false_alarms,detection}.csv`;
- the summary `results/n1_defenses.txt`.

The figure is `results/plots/n1_defenses.pdf` (`scripts/plot_results.py`).
`--only summary` rewrites the summary from the CSVs. The undefended runs use
the course's own mix.

## Limitations

- **The output of the course mix carries the plaintext `from` field.** An
  attacker that reads it finds the victim's message among the unknown ones,
  unless a dummy happens to claim the same sender. The mix-dummy defense
  therefore only helps under the assumption that the output does not reveal
  senders, as in a real mixnet. We keep the field because the unmodified
  attack server and receivers use it. `results/n1_defenses.txt` reports both
  guess probabilities.
- **Heartbeats turn the attack into a denial of service.** While the
  attacker drops traffic no batch fires, so honest messages wait. The attack
  is detected, not prevented from disrupting service.
- **The heartbeat defense only works while the attacker cannot tell the
  heartbeats apart.** An attacker that knows the mix's pseudonyms could
  forward only the heartbeats. They then enter the victim's batch, and the
  attacker subtracts them from the output by their `from` field, which
  defeats this defense. Mix dummies still leave 1 + K unknown messages, which
  is why we also evaluate the combination.
- **The pseudonyms are a weak point.** Each one only ever sends heartbeats to
  another pseudonym, at a steady rate. An attacker that watches long-term
  sending patterns could single them out. Loopix-style loop traffic from every
  client would avoid that.
