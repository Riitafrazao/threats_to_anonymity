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
| Python | 3.12.3 | capture-cutting and generator scripts (standard library only) |
| SciPy / NumPy (tornettools venv) | 1.18.1 / 2.5.5 | independent validation |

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
| [shadow/](shadow/) | Shadow experiment: `shadow.yaml`, Tor configs, TGen graphs (`conf/tgen.*.graphml.xml`), keys of the test network |
| [tornet/](tornet/) | tornettools 1% network with our clients: `shadow.config.yaml`, `conf/` (torrc files, TGen models), `shadow.data.template/` (relay keys and per-host configs) |
| [data/pcaps/](data/pcaps/) | Captures: one `client.pcap` + `exit.pcap` per session, `flows.csv` = ground truth, `raw/` = full host captures |
| [logs/](logs/) | Logs that show each network worked, with a `summary.txt` per network |
| [results/](results/) | Scores (`*_scores.csv`), printed output (`*.txt`), `validation.txt` |
| [scripts/](scripts/) | Everything that builds, runs, cuts, validates and collects |
| [src/](src/) | Rust analysis: PCAP reading, Pearson, cross-correlation, DTW, evaluation |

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

### Shadow experiment (Lab 7)

```bash
scripts/run_shadow_experiment.sh 20 1    # generate + simulate + cut -> data/pcaps/shadow/ (about 30 s)
scripts/collect_logs.sh shadow           # -> logs/shadow/
```

| Parameter | Value |
|---|---|
| Network | Shadow's Tor example: 1 directory authority, 4 guards, 2 exits (keys from the example) |
| Topology | 3 locations, 10 ms inside, 40/60/80 ms between, 100 Mbit/s |
| Clients | 20 Tor clients + TGen, each fetching from its own TGen server (server-*i*) |
| Traffic | 25 streams of 100 B up / 1 KiB down, pause uniform in 0.2–1.0 s (10 ms steps) |
| Timing | Tor clients start at 300 s, TGen at 900 s + 0–29 s, stop at 25 min |
| Captures | `pcap_enabled` on clients and exits, 100 B snap length |
| Seed | 1 (Shadow is deterministic: same seed, byte-identical captures) |

### tornettools 1% network (Lab 7)

```bash
scripts/run_tornet_experiment.sh                # simulate the committed tornet/ network (about 35 min)
scripts/run_tornet_experiment.sh --regenerate   # or rebuild it from the Tor data first (about 1 h)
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
| Measured clients | the same 20 clients and traffic as the Shadow experiment, with `UseEntryGuards 1` |
| Timing | background traffic from 300 s, measured clients from 420 s + 0–24 s, stop at 600 s |
| Captures | on the 20 measured clients and all 27 exits, 100 B snap length |

### Cutting the captures

[scripts/extract_shadow_flows.py](scripts/extract_shadow_flows.py) runs for both Shadow networks (the run scripts call it). It applies the same observation points as the Docker filters:

- **Client:** packets from client *i* to its guard's ORPort.
- **Exit:** packets from any exit to server *i* port 80, merged in time order.

It keeps only the time from TGen's start until 1 s after it exits. The ground truth goes to `flows.csv`: for each session, the client IP, guard and ORPort, server and its IP, the exits used, packet counts and the time window.

### Analysis and validation

```bash
cargo test --release          # 40 unit tests
cargo run --release           # all experiments -> results/*.csv, printed output = results/*.txt
~/.local/venvs/tornettools/bin/python scripts/validate_results.py   # -> results/validation.txt
```

`validate_results.py` recomputes every score independently:

- **Pearson:** `scipy.stats.pearsonr`.
- **Cross-correlation:** a loop of `pearsonr` over the lags.
- **DTW:** a NumPy implementation.

It compares them with the Rust CSVs, recomputes top-1 accuracy and TPR/FPR, and checks that every packet matches the capture filters and that every exit trace holds 25 fetches. All 24 checks pass ([results/validation.txt](results/validation.txt)).

## 4. Data availability

| Data | Where |
|---|---|
| Per-session client and exit captures, all three networks | [data/pcaps/](data/pcaps/) (in the repo) |
| Ground truth | `data/pcaps/{shadow,tornet}/flows.csv`; for Docker the session number |
| Full host captures, Shadow experiment (20 clients + 2 exits) | [data/pcaps/shadow/raw/](data/pcaps/shadow/raw/) (xz) |
| Full host captures, tornettools (20 clients) | [data/pcaps/tornet/raw/](data/pcaps/tornet/raw/) (xz) |
| Full captures of the 27 tornettools exits (2.5 GB; xz-compressed, one tar of 783 MiB: `tornet-0.01-raw-exit-pcaps.tar`, SHA-256 `5229f90568cfa7de5b49db93cadc9610abdf3350363d9a246b88efa74d574c38`) | Too big for GitHub (100 MB per file): [Google Drive](https://drive.google.com/file/d/1CSYr1EGUCfsUvc8BQZVVoG28tnnVIACR/view?usp=drive_link) |

The exits' traffic to our 20 servers, the part the attack uses, is already in the per-session `exit.pcap` files. The full exit captures also hold the 6.9 million background packets.

## 5. Logs

[logs/](logs/) holds the logs that show each network worked. Each folder has a `summary.txt`:

- **Docker:** every Tor process reached `Bootstrapped 100%`, and the client's consensus lists all 6 relays with their flags (exit1 has `Exit`). nginx served 308 requests through Tor.
- **Shadow:** `Shadow completed successfully`. All 20 clients bootstrapped and completed 25 of 25 fetches with 0 errors. The TGen and Tor logs of every client are included.
- **tornettools:** Shadow completed successfully with 0 failed processes (33 min, exit status 0). The background clients completed 42,716 streams with 14 errors. All 20 measured clients completed 25 of 25 fetches. The `stage` and `generate` logs are included.

## 6. Limitations

They are explained in [results.md §7](results.md#7-limitations-and-differences-from-the-pdf). In short:

- **Docker:** the sessions run one after another with a pinned path.
- **Shadow:** a small network, with one server per client to get the ground truth.
- **tornettools:**
  - 10 simulated minutes instead of 60, because of the 8 GB of RAM. tornettools warns that 60 minutes at 1% can need 30 GiB.
  - The client side watches only the main guard.
  - The OnionPerf data was skipped: two October files are truncated in the Tor archive, and it only feeds performance plots.
- **Reruns:** Docker captures differ on every run. Shadow is deterministic. `--regenerate` creates new relay keys, so the network is similar but not identical; rerunning the committed `tornet/` network keeps the same relays.
