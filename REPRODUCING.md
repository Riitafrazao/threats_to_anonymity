# Reproducing the experiments

How every capture and number in [results.md](results.md) was produced: the environment and versions, the exact commands and parameters, where the data and logs are, and the known limitations.

## 1. Environment

All experiments ran on one machine: Windows with WSL2, **Ubuntu 24.04.4 LTS** (kernel 6.18.58.1-microsoft-standard-WSL2), x86_64, 16 cores, **8 GB of RAM** given to WSL, and Docker Desktop.

| Tool | Version | Used for |
|---|---|---|
| Docker | 29.9.3 | Lab 6 network |
| Debian image (`FROM debian:13.7`) | 13.7 | base of every Tor container |
| Tor (in Docker, Tor Project apt repo) | 0.4.9.18 | Docker network |
| tcpdump (in Docker) | 4.99.5 | Docker captures |
| nginx (official image) | 1.31.11 | Docker web server |
| Shadow | 3.3.0 (`v3.3.0`, 5a05740ba) | Shadow and tornettools simulations |
| Tor (built for Shadow) | 0.4.9.18 (`tor-0.4.9.18`, 5c3821948e) | relays and clients in Shadow |
| TGen | 1.1.2 (`v1.1.2`, 816d68c) | traffic in Shadow |
| OnionTrace | 1.0.0 (3696db4) | installed for tornettools; disabled in our runs (`--events None`) |
| tornettools | 2.0.0 (e0b0b12) | 1% network |
| Rust / Cargo | 1.94.0 | analysis (`cargo run`) |
| Python | 3.12.3 | capture-cutting and generator scripts, Lab 8 attack server and Part 3 defenses (standard library only) |
| SciPy / NumPy (tornettools venv) | 1.18.1 / 2.5.5 | independent validation |
| matplotlib (tornettools venv) | 3.11.2 | plots |
| Lab 8 course code (mix, receiver, proxy) | from the project page | N-1 attack, unmodified in [mixnet/course/](mixnet/course/) |

### Installing the tools

```bash
sudo apt-get update && sudo apt-get install -y cmake findutils libclang-dev libc6-dbg \
    libglib2.0-dev make netbase python3 python3-networkx xz-utils util-linux gcc g++ \
    libigraph-dev openssl libssl-dev libevent-dev build-essential automake autoconf \
    libtool zlib1g-dev faketime procps python3-venv python3-pip git wget libfontconfig1-dev

mkdir -p ~/src && cd ~/src
for r in shadow tgen oniontrace tornettools; do git clone https://github.com/shadow/$r.git; done
git clone https://gitlab.torproject.org/tpo/core/tor.git

# Shadow 3.3.0 (installs into ~/.local by default)
cd ~/src/shadow && git checkout v3.3.0 && ./setup build --clean && ./setup install

# Tor 0.4.9.18 for Shadow (also gives tor-gencert, which tornettools needs)
cd ~/src/tor && git checkout tor-0.4.9.18 && ./autogen.sh && ./configure -q --prefix=$HOME/.local --disable-asciidoc \
    --disable-unittests --disable-manpage --disable-html-manual --disable-lzma --disable-zstd \
    && make -j$(nproc) && make install

# TGen (v1.1.2) and OnionTrace, with CMake into ~/.local
for t in tgen oniontrace; do
    mkdir -p ~/src/$t/build && cd ~/src/$t/build && cmake .. -DCMAKE_INSTALL_PREFIX=$HOME/.local && make -j$(nproc) && make install
done

# tornettools (with tgentools and oniontracetools) in a venv
V=~/.local/venvs/tornettools
python3 -m venv $V && $V/bin/pip install --upgrade pip
cd ~/src/tornettools && $V/bin/pip install -r requirements.txt && $V/bin/pip install --ignore-installed .
$V/bin/pip install ~/src/tgen/tools ~/src/oniontrace/tools
ln -sf $V/bin/tornettools $V/bin/tgentools $V/bin/oniontracetools ~/.local/bin/

export PATH=$HOME/.local/bin:$PATH
```

## 2. What is where

| Path | What |
|---|---|
| [docker/](docker/) | Dockerfile and `compose.yml` of the Lab 6 network |
| [shadow/](shadow/) | Shadow experiments: `shadow.yaml` (curl-like traffic) and `shadow-markov.yaml` (Markov traffic), Tor configs, TGen graphs and the CCS 2018 Markov models (`conf/tgen.*.graphml*`), keys of the test network |
| [tornet/](tornet/) | tornettools 1% network with our clients: `shadow.config.yaml` (curl-like traffic) and `shadow-markov.config.yaml` (Markov traffic), `conf/` (torrc files, TGen models), `shadow.data.template/` (relay keys and per-host configs) |
| [data/pcaps/](data/pcaps/) | Captures: one `client.pcap` + `exit.pcap` per session, `flows.csv` = ground truth, `raw/` = full host captures; `shadow-seeds/` = the repetitions with seeds 2–5 |
| [logs/](logs/) | Logs that show each network worked, with a `summary.txt` per network |
| [results/](results/) | Scores (`*_scores.csv`), printed output (`*.txt`), `validation.txt` |
| [scripts/](scripts/) | Everything that builds, runs, cuts, validates and collects |
| [src/](src/) | Rust analysis: PCAP reading, Pearson, cross-correlation, DTW, evaluation, padding of the captures; the Lab 8 client is `src/bin/client.rs` |
| [mixnet/](mixnet/) | Lab 8: the course's mix, receiver and proxy, and our attack server ([mixnet/README.md](mixnet/README.md)); Part 3: the defended mix, client and receiver in [mixnet/defense/](mixnet/defense/) ([README](mixnet/defense/README.md)) |
| [results/plots/](results/plots/) | Figures for the report (PDF and PNG) |
| [PADDING.md](PADDING.md) | The padding strategies and their results (Part 2) |

## 3. Commands and parameters

### Docker network (Lab 6) and its captures (Lab 7)

```bash
scripts/setup_tor_network.sh                 # network 10.5.0.0/16, images, DA keys
docker compose -f docker/compose.yml up -d   # 3 DAs, guard, middle, exit, client, nginx
scripts/capture_tor_traffic.sh 10 25         # 10 sessions x 25 fetches -> data/pcaps/docker/
scripts/collect_logs.sh docker               # -> logs/docker/
```

| Parameter | Value |
|---|---|
| Addresses | DAs 10.5.1.10–12, guard 10.5.1.20, middle 10.5.1.21, exit 10.5.1.30, nginx 10.5.1.50 |
| Client path | pinned to guard1 → middle1 → exit1 (`EntryNodes`/`MiddleNodes`/`ExitNodes`) |
| Client filter | `tcp and dst host 10.5.1.20 and dst port 9001` on `client-1` |
| Exit filter | `tcp and dst host 10.5.1.50 and dst port 80` on `exit-1` |
| Traffic | 25 × `curl` of `http://10.5.1.50/` through `socks5h://localhost:9055`, random pause 0.2–1.0 s; one warm-up fetch before capturing |
| Sessions | 10, one after another |

### Shadow experiments (Lab 7)

```bash
scripts/run_shadow_experiment.sh 20 1 pauses   # curl-like traffic -> data/pcaps/shadow/ (about 30 s)
scripts/run_shadow_experiment.sh 20 1 markov   # Markov traffic -> data/pcaps/shadow-markov/ (about 2 min)
scripts/run_shadow_seeds.sh 5                  # both again with seeds 2-5 -> data/pcaps/shadow-seeds/ (about 12 min)
scripts/collect_logs.sh shadow shadow-markov   # -> logs/shadow/, logs/shadow-markov/
```

| Parameter | Value |
|---|---|
| Network | Shadow's Tor example: 1 directory authority, 4 guards, 2 exits (keys from the example) |
| Topology | 3 locations, 10 ms inside, 40/60/80 ms between, 100 Mbit/s |
| Clients | 20 Tor clients + TGen, each fetching from its own TGen server (server-*i*) |
| Traffic, `pauses` | 25 streams of 100 B up / 1 KiB down, pause uniform in 0.2–1.0 s (10 ms steps) |
| Traffic, `markov` | TGen `traffic` action with the CCS 2018 flow model (a flow every ~4 s), stream model and packet model (`conf/tgen.tor-*.graphml`, as tornettools uses), Markov seeds per client; stallout 5 min, timeout 10 min (tornettools' values); Shadow stops TGen after 90 s (`shutdown_time`) |
| Timing | Tor clients start at 300 s, TGen at 900 s + 0–29 s, stop at 25 min |
| Captures | `pcap_enabled` on clients and exits, 100 B snap length |
| Seeds | 1 for the main runs; 2–5 for the variability runs. Shadow is deterministic: same seed, byte-identical captures |

### tornettools 1% network (Lab 7)

```bash
scripts/run_tornet_experiment.sh                    # simulate the committed tornet/ network (about 35 min)
scripts/run_tornet_experiment.sh --traffic markov   # the same network, measured clients with Markov traffic
scripts/run_tornet_experiment.sh --regenerate       # or rebuild the network from the Tor data first (about 1 h)
```

The second form runs these steps:

```bash
tornettools stage consensuses-2026-10 server-descriptors-2026-10 userstats-relay-country.csv \
    tmodel-ccs2018.github.io --geoip_path ~/src/tor/src/config/geoip -m 2
tornettools --seed 1 generate relayinfo_staging_2026-10-01--2026-10-31.json \
    userinfo_staging_2026-10-01--2026-10-31.json networkinfo_staging.gml tmodel-ccs2018.github.io \
    --network_scale 0.01 --torperf_num_exit 10 --events None --prefix tornet-0.01
scripts/add_measured_clients.py tornet-0.01 --tgen-start 420 --stop-time 600
shadow shadow.config.yaml                       # in a systemd scope capped at 4.5 GB
```

| Parameter | Value |
|---|---|
| Tor data | October 2026: 738 consensuses, 511,142 server descriptors, Tor Metrics user statistics; CCS 2018 traffic models |
| Scale | `--network_scale 0.01`: 91 of 9,112 relays (27 exits) + 3 authorities |
| Background | 100 TGen Markov clients (about 7,500 users, 14,900 exit circuits per 10 min), 10 servers, 10 perf clients |
| Measured clients | the same 20 clients and the same two kinds of traffic as the Shadow experiments, with `UseEntryGuards 1` |
| Timing | background traffic from 300 s, measured clients from 420 s + 0–24 s (Markov: for 90 s), stop at 600 s |
| Captures | on the 20 measured clients and all 27 exits, 100 B snap length |

### Cutting the captures

[scripts/extract_shadow_flows.py](scripts/extract_shadow_flows.py) runs for both Shadow networks (the run scripts call it). It applies the same observation points as the Docker filters:

- **Client:** packets from client *i* to its guard's ORPort.
- **Exit:** packets from any exit to server *i* port 80, merged in time order.

It keeps only the time from TGen's start until 1 s after it exits. The ground truth goes to `flows.csv`: for each session, the client IP, guard and ORPort, server and its IP, the exits used, packet counts and the time window.

### Analysis and validation

```bash
cargo test --release          # 98 unit tests (+1 ignored PCAP generator)
cargo run --release           # all experiments -> results/*.csv, printed output = results/*.txt (about 5 min)
~/.local/venvs/tornettools/bin/python scripts/validate_results.py   # -> results/validation.txt
```

`validate_results.py` recomputes every score independently:

- **Pearson:** `scipy.stats.pearsonr`.
- **Cross-correlation:** a loop of `pearsonr` over the lags.
- **DTW:** a NumPy implementation, filled one anti-diagonal at a time.

It compares them with the Rust CSVs and recomputes top-1 accuracy and TPR/FPR. It also checks that every packet matches the capture filters, and that every exit trace holds 25 fetches (or, for Markov traffic, connections only to the client's own server). It covers Docker, Shadow, Shadow-Markov, tornettools and tornettools-Markov: all 40 checks pass ([results/validation.txt](results/validation.txt)).

### Padding the captures (Part 2)

```bash
cargo run --release -- capture-padding    # only this part; also run by cargo run --release
```

It pads every client PCAP of `data/pcaps/{docker,shadow,tornet}` with 16 settings and writes the padded PCAPs to `data/pcaps/padded/`. Those PCAPs are not committed, and the command regenerates them identically. It then correlates each padded client trace with the original exit traces and writes [results/capture_padding_evaluation.csv](results/capture_padding_evaluation.csv); the printed table is [results/capture_padding_evaluation.txt](results/capture_padding_evaluation.txt). The settings:

- **Random padding:** 10, 25, 50, 100, 200 and 400% chaff.
- **Constant-rate padding:** slots of 500, 200, 100, 50 and 20 ms.
- **Adaptive padding:** timeouts of 400–800, 200–400, 100–200, 50–100 and 20–40 ms.

The seeds are fixed (7000 + session index). Details are in [PADDING.md](PADDING.md).

### Plots

```bash
~/.local/venvs/tornettools/bin/python scripts/plot_results.py    # -> results/plots/*.pdf, *.png
```

The figures are drawn from the CSV and text results:

- `methods_top1`: top-1 accuracy per dataset, with the seed spread.
- `roc_curves`: ROC curves.
- `score_distributions`: own-exit and other-exit scores.
- `padding_*`: attack effectiveness against overhead, per strategy and method.
- `padding_latency`: the bandwidth/latency cost of constant-rate padding.
- `n1_defenses`: the N-1 attack against each defense, honest latency and extra messages, heartbeat false alarms and detection time.

The PDFs are written without a creation date, so re-running gives byte-identical files.

### N-1 attack (Lab 8)

```bash
scripts/run_n1_attack.sh 10 5    # baseline + 10 rounds, threshold 5 -> logs/n1-attack/
```

Each component runs as its own process with its own log: the course's `mix_server.py`, `proxy.py` and `receiver.py`, our `mixnet/attack_server.py`, and the Rust client. Round 0 sends 5 messages straight to the mix. Rounds 1–10 send 6 honest messages and the victim alice's, through the proxy, in a random order. How to run each component by hand is in [mixnet/README.md](mixnet/README.md).

### N-1 defenses (Part 3)

```bash
python3 scripts/run_n1_defenses.py --rounds 10    # about 20 min -> logs/n1-defenses/, results/n1_defenses*
python3 scripts/run_n1_defenses.py --only summary # rewrite results/n1_defenses.txt from the CSVs
```

Python 3.12 standard library only. Every component runs as its own process with its own log: the course's `proxy.py` and our `attack_server.py`, unmodified; the defended `mix_server.py` (or the course mix for the undefended runs); one `receiver.py` per recipient; and `slow_link.py` and `honest_users.py` where needed. The runner first generates random demo keys (`logs/n1-defenses/keys.json`, not committed). There are four experiments:
- **attack:** 6 configurations × 10 rounds;
- **overhead:** 30 s of Poisson traffic at 2 msg/s per configuration;
- **falsealarm:** 40 s over a log-normal slow link per heartbeat timeout;
- **detection:** 5 attack rounds per timeout.

The rounds' timing comes from real processes, so numbers vary slightly between runs. The client order and the traffic are seeded.

## 4. Data availability

| Data | Where |
|---|---|
| Per-session client and exit captures, all three networks | [data/pcaps/](data/pcaps/) (in the repo) |
| Ground truth | `flows.csv` in each Shadow and tornettools capture folder; for Docker the session number |
| Shadow repetitions with seeds 2–5 | [data/pcaps/shadow-seeds/](data/pcaps/shadow-seeds/) (`pauses/` and `markov/`) |
| Full host captures, Shadow experiments (20 clients + 2 exits) | [data/pcaps/shadow/raw/](data/pcaps/shadow/raw/), [data/pcaps/shadow-markov/raw/](data/pcaps/shadow-markov/raw/) (xz) |
| Full host captures, tornettools (20 clients) | [data/pcaps/tornet/raw/](data/pcaps/tornet/raw/), [data/pcaps/tornet-markov/raw/](data/pcaps/tornet-markov/raw/) (xz) |
| Full captures of the 27 tornettools exits, curl-like run (2.5 GB; xz-compressed, one tar of 783 MiB: `tornet-0.01-raw-exit-pcaps.tar`, SHA-256 `5229f90568cfa7de5b49db93cadc9610abdf3350363d9a246b88efa74d574c38`) | Too big for GitHub (100 MB per file): [Google Drive](https://drive.google.com/file/d/1CSYr1EGUCfsUvc8BQZVVoG28tnnVIACR/view?usp=drive_link) |

The exits' traffic to our 20 servers, the part the attack uses, is already in the per-session `exit.pcap` files (for both tornettools runs; the full exit captures of the Markov run are not published). The full exit captures also hold the 6.9 million background packets.

## 5. Logs

[logs/](logs/) holds the logs that show each network worked. Each folder has a `summary.txt`:

- **Docker:** every Tor process reached `Bootstrapped 100%`, and the client's consensus lists all 6 relays with their flags (exit1 has `Exit`). nginx served 308 requests through Tor.
- **Shadow:** `Shadow completed successfully`. All 20 clients bootstrapped and completed 25 of 25 fetches with 0 errors. The TGen and Tor logs of every client are included.
- **Shadow-Markov:** `Shadow completed successfully`. All 20 clients bootstrapped; 676 streams succeeded and 3 were closed early by Tor (`READEOF`).
- **tornettools:** Shadow completed successfully with 0 failed processes (33 min, exit status 0). The background clients completed 42,716 streams with 14 errors. All 20 measured clients completed 25 of 25 fetches. The `stage` and `generate` logs are included.
- **tornettools-Markov:** Shadow completed successfully with 0 failed processes (25 min, exit status 0). The measured clients completed 1,728 streams with 0 errors, and the background clients 42,718.

- **N-1 attack:** `logs/n1-attack/round-NN/` holds the logs of the mix, proxy, attack server, receiver and clients for every round. Round 0 is the mix without an attacker. The attack succeeded in 10 of 10 rounds ([summary.txt](logs/n1-attack/summary.txt)).
- **N-1 defenses:** `logs/n1-defenses/{attack,detection}/<config>/round-NN/` holds the logs of the attack server, proxy, mix, receiver and clients. `logs/n1-defenses/{overhead,falsealarm}/` holds the mix, every receiver, the honest users and the slow link. The mix logs every heartbeat, `ALARM`, `HOLDING` and batch, with millisecond timestamps.

## 6. Limitations

They are explained in [results.md §7](results.md#7-limitations-and-differences-from-the-pdf). In short:

- **Docker:** the sessions run one after another with a pinned path.
- **Shadow:**
  - A small network, with one server per client to get the ground truth.
  - Captures keep 100 bytes per packet, not 65,535; the attack only needs packet times.
  - The Markov sessions last 90 s, and Tor closes 0–9% of their streams early, depending on the seed.
- **tornettools:**
  - 10 simulated minutes instead of 60, because of the 8 GB of RAM. tornettools warns that 60 minutes at 1% can need 30 GiB.
  - The client side watches only the main guard.
  - The OnionPerf data was skipped: two October files are truncated in the Tor archive, and it only feeds performance plots.
- **Reruns:** Docker captures differ on every run. Shadow is deterministic. `--regenerate` creates new relay keys, so the network is similar but not identical; rerunning the committed `tornet/` network keeps the same relays.
