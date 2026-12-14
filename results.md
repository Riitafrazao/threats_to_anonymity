# Results: Traffic Correlation Attacks

This file covers what we measured so far, the numbers, why they came out that way, how we checked them, and what the project still needs. All numbers can be reproduced with `cargo run --release` (see [Reproducing](#reproducing)).

**Main result.** On synthetic traffic, all three methods (Pearson, cross-correlation, DTW) link every client to its exit. On traffic captured from a real Tor network, Pearson and cross-correlation do no better than chance. Only DTW still finds the right exit, in 10 out of 10 sessions.

---

## 1. Data sources

| Source | What it is | Used for |
|---|---|---|
| **Synthetic** ([src/traffic.rs](src/traffic.rs)) | Random flows of 1000 packets, gaps of 10–100 ms. The "exit" flow is the same flow + 40 ms latency + 0–2 ms jitter. | A controlled sanity check: do the methods behave as expected when the conditions are exactly known? |
| **Docker Tor network** ([data/pcaps/docker/](data/pcaps/docker/)) | A real Tor 0.4.9.18 network (Lab 6): 3 directory authorities, guard, middle, exit, client, nginx. 10 capture sessions. | The main results: a real attack on real Tor traffic. |
| Shadow | Real Tor in a simulated network with many clients | **Not yet captured** (Shadow is installed and tested). |

### Docker capture setup

The capture follows Lab 7:

- **Client side:** `tcpdump` on `client-1`, filter `tcp and dst host 10.5.1.20 and dst port 9001`. These are Tor cells going to the guard.
- **Exit side:** `tcpdump` on `exit-1`, filter `tcp and dst host 10.5.1.50 and dst port 80`. This is plain HTTP going to the web server.
- **Traffic:** 25 `curl` fetches of `http://10.5.1.50/` through Tor per session, with random pauses of 0.2–1.0 s (the PDF's script).
- **Sessions:** 10 sessions, run one after another. Every client trace is compared with every exit trace, which gives **10 matching and 90 non-matching pairs**.

| Session | 01 | 02 | 03 | 04 | 05 | 06 | 07 | 08 | 09 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| Client IPATs | 127 | 119 | 122 | 129 | 128 | 124 | 126 | 135 | 128 | 128 |
| Exit IPATs | 174 | 174 | 174 | 174 | 174 | 174 | 174 | 174 | 174 | 174 |

Each exit trace has 7 packets per fetch (25 fetches × 7 = 175 packets, so 174 gaps). The client side sends encrypted Tor cells, about 5 per fetch, and the count varies between sessions.

## 2. Methods

All three methods work on **inter-packet arrival times** (IPATs), the gaps between consecutive packets.

- **Pearson's R:** compares gap *i* of the client with gap *i* of the exit. With real flows of different lengths, it compares the common prefix.
- **Cross-correlation:** Pearson's R at every shift from −10 to +10. The best score counts. At least 90% of the shorter flow must overlap.
- **DTW (Dynamic Time Warping):** our Part 1 method. It aligns the two sequences flexibly, so that one gap can match several gaps on the other side, and costs each pair by relative difference, `|x−y| / max(x,y)`. Similarity is `1 / (1 + mean alignment cost)`. There is no machine learning, as Part 1 requires.

## 3. Synthetic results (controlled baseline)

### Single pair of flows

| Scenario | Pearson | Cross-correlation (lag) | DTW |
|---|---|---|---|
| Related (same flow + latency/jitter) | 0.9995 | 0.9995 (0) | 0.9839 |
| Global shift (exit shifted by 1 packet) | 0.0079 | 0.9995 (1) | 0.9835 |
| Local misalignment (1 extra packet halfway) | 0.5005 | 0.5068 (1) | 0.9837 |
| Independent (unrelated flows) | −0.0171 | 0.0524 (2) | 0.8030 |

### 20 clients × 20 exits (20 matching, 380 non-matching pairs)

| Method | Top-1 accuracy | Aligned flows: TPR / FPR | Locally misaligned: TPR / FPR |
|---|---|---|---|
| Pearson | 100% | 100% / 0% at 0.30 | 50% / 0% at 0.50 |
| Cross-correlation | 100% | 100% / 0% at 0.30 | 75% / 0% at 0.50 |
| DTW | 100% | 100% / 0% at 0.85 | 100% / 0% at 0.85 |

**What this shows:**
- **Pearson:** breaks on a single shifted packet (0.9995 → 0.0079).
- **Cross-correlation:** repairs a *global* shift but not a *local* one (0.51).
- **DTW:** isn't affected by either. Its scores are compressed: even unrelated flows score about 0.80, so its thresholds sit much higher than the other methods'.

Full output: [results/pearson_baseline.txt](results/pearson_baseline.txt), [results/correlation_comparison.txt](results/correlation_comparison.txt), [results/three_methods_comparison.txt](results/three_methods_comparison.txt), [results/multiple_flow_evaluation.txt](results/multiple_flow_evaluation.txt).

## 4. Real Tor results (Docker network)

### Per session: the true exit against the other 9 exits

The table gives the score of the client's own exit, the mean score of the other 9 exits, and the rank of the own exit (#1 means the attack found it).

| Session | Pearson | | Cross-corr. | | DTW | |
|---|---|---|---|---|---|---|
| | own / others | rank | own (lag) / others | rank | own / others | rank |
| 01 | −0.154 / −0.152 | #5 | 0.140 (8) / 0.154 | #7 | 0.5943 / 0.5841 | **#1** |
| 02 | 0.060 / 0.014 | #3 | 0.128 (4) / 0.167 | #9 | 0.6104 / 0.5896 | **#1** |
| 03 | −0.013 / −0.071 | **#1** | 0.084 (−6) / 0.117 | #10 | 0.6022 / 0.5859 | **#1** |
| 04 | 0.020 / 0.061 | #8 | 0.079 (6) / 0.122 | #9 | 0.5934 / 0.5888 | **#1** |
| 05 | −0.004 / 0.026 | #8 | 0.098 (6) / 0.137 | #9 | 0.6007 / 0.5888 | **#1** |
| 06 | 0.025 / 0.052 | #9 | 0.072 (−2) / 0.118 | #10 | 0.6025 / 0.5900 | **#1** |
| 07 | −0.069 / −0.045 | #8 | 0.189 (2) / 0.166 | #3 | 0.5995 / 0.5901 | **#1** |
| 08 | −0.048 / −0.008 | #9 | 0.096 (4) / 0.118 | #9 | 0.5905 / 0.5844 | **#1** |
| 09 | 0.019 / −0.016 | #4 | 0.079 (5) / 0.109 | #10 | 0.5992 / 0.5911 | **#1** |
| 10 | −0.018 / 0.018 | #9 | 0.110 (6) / 0.097 | #4 | 0.5975 / 0.5920 | **#1** |
| **Mean** | **−0.018 / −0.012** | **1/10 first** | **0.107 / 0.131** | **0/10 first** | **0.5990 / 0.5885** | **10/10 first** |

With 10 candidate exits, guessing at random puts the right one first 1 time in 10.

### Every client against every exit (10 matching, 90 non-matching pairs)

The thresholds here are the 10th, 30th, 50th, 70th and 90th percentiles of each method's scores, because real scores don't fall in the synthetic ranges.

| Method | Top-1 accuracy | Best TPR / FPR trade-off |
|---|---|---|
| Pearson | 10% (chance) | Never better than chance (at 0.0620: TPR 0%, FPR 12.2%) |
| Cross-correlation | 0% | Never better than chance (at 0.1787: TPR 10%, FPR 11.1%) |
| **DTW** | **100%** | **TPR 80%, FPR 3.3%** at 0.5943 |

Full output: [results/docker_session_comparison.txt](results/docker_session_comparison.txt), [results/docker_flow_evaluation.txt](results/docker_flow_evaluation.txt). The score of every pair is in [results/docker_scores.csv](results/docker_scores.csv).

## 5. Why the methods behave this way

What links a client to its exit is the **pattern of pauses between fetches**. Both ends see the same pauses, but **at different positions** in the sequence. Session 01, gaps longer than 150 ms:

| | 1st | 2nd | 3rd | 4th | 5th | 6th | 7th | Position of 1st pause |
|---|---|---|---|---|---|---|---|---|
| Client | 0.614 s | 0.866 s | 0.733 s | 0.943 s | 0.697 s | 0.685 s | 0.244 s | gap #4 |
| Exit | 0.611 s | 0.866 s | 0.729 s | 0.939 s | 0.693 s | 0.684 s | 0.241 s | gap #6 |

The pauses match to within a few milliseconds, but each fetch is about 5 packets on the client side and 7 at the exit. The two sequences therefore drift about 2 positions further apart with every fetch, which comes to roughly 48 positions by the end.

- **Pearson** compares gap *i* with gap *i*. After the first fetch it is comparing unrelated gaps, so its score is about 0. This is the synthetic "local misalignment" case, except that real traffic misaligns at *every* fetch, not once.
- **Cross-correlation** can only undo one *constant* shift (here at most ±10). The drift isn't constant, so no single shift lines the sequences up. Even the PDF's full shift range (0 to |exit| − |client|) ranks the true exit first in only 1/10 sessions.
- **DTW** may match one gap with several gaps on the other side, so it can line up each client pause with the same exit pause however far apart they have drifted. That's exactly the robustness Part 1 asks for: *"How does the function cope with packets that are dropped, merged, or re-ordered between the client and the exit?"*

The data also shows the PDF's warning about extra packets in action. In session 02 the client trace has one extra pause at the very start (25 pauses vs 24 at the exit), so every later pause is one position off.

## 6. How we checked the results

| Check | Result |
|---|---|
| Our Pearson against **SciPy** `pearsonr` (the PDF suggests using a library), all 100 real pairs | Max difference 1.9 × 10⁻¹⁶ ✅ |
| Our cross-correlation against a SciPy-based loop | Max difference 8.1 × 10⁻¹⁶ ✅ |
| Our DTW against an independent NumPy implementation | Identical ✅ |
| Top-1, TPR and FPR recomputed in Python from `docker_scores.csv` | Same as the reported numbers ✅ |
| Every captured packet matches the PDF's `tcpdump` filters | 0 packets outside the filters in all 20 traces ✅ |
| Each session contains exactly the 25 fetches of the PDF script | 25 HTTP GETs over 25 TCP connections per session ✅ |
| Synthetic results unchanged after adding real-data support | Same numbers as the committed files ✅ |
| Unit tests | 40 / 40 pass ✅ |
| Lab 6 network | All 6 relays in the consensus with the expected flags; the client's traffic goes guard1 → middle1 → exit1 ✅ |

## 7. Limitations and differences from the PDF

These belong in the report's evaluation section.

1. **The sessions ran one after another, not at the same time.** All 10 sessions used one client and the same circuit. Part 1 prefers *"multiple clients fetching content at the same time"* in Shadow, which is still to do.
2. **DTW's margin is small.** The true exit averages 0.5990 against 0.5885 for the others. It wins every session, but 10 sessions is a small sample.
3. **The PDF's traffic is very regular.** The only thing that varies between sessions is the random pause pattern, so the attack is mainly recognising pauses. TGen traffic in Shadow will be burstier and harder.
4. **The client's path is pinned to guard1 → middle1 → exit1** (`EntryNodes`/`MiddleNodes`/`ExitNodes`). The authorities vote every relay a Guard, so without the pin the client could pick an authority as its guard, and the PDF's filter on `10.5.1.20` would capture nothing.
5. **The circuit is built before capturing.** One warm-up fetch runs before `tcpdump` starts, so the traces contain only the 25 fetches and no circuit setup.
6. **Pearson and cross-correlation are our own code, not a library.** The PDF suggests a library, so we checked ours against SciPy instead (section 6).
7. **The cross-correlation shift range is ±10, not the PDF's full range.** We tested the full range 0…|y|−|x| as well: 1/10, so the conclusion is the same.

## 8. What the project still needs

| PDF requirement | Status |
|---|---|
| Lab 6: Docker Tor network | ✅ Done |
| Lab 7: captures + Pearson + cross-correlation on Docker traces | ✅ Done |
| Lab 7: the same analysis on **Shadow** traces | ❌ Shadow is installed and tested; no experiment yet |
| Lab 7: **tornettools** network (1% of Tor, October 2026 data) | ❌ Not started |
| Part 1: better function (DTW), compared on the same traces | ✅ Done on Docker traces; ⚠️ Shadow traces still to do |
| Part 1 deliverable: **README for the correlation function** (what it is, where it comes from) | ❌ Missing |
| Part 2: chaff inserted into client PCAPs: random (Poisson), constant-rate, and one from the literature | ⚠️ Random padding is written and tested but nothing uses it; the other two are missing |
| Part 2: overhead vs attack effectiveness **plots**, all 3 methods | ❌ Missing |
| Lab 8: client + attack server, N-1 attack log | ❌ Not started ([src/mix.rs](src/mix.rs) is empty) |
| Part 3: N-1 defences (mix dummies + heartbeats), measured | ❌ Not started |
| Report (ACM `acmart`, ≤ 8 pages) | ❌ Not started |

## Reproducing

```bash
# 1. Build the images and start the Docker Tor network (Lab 6)
scripts/setup_tor_network.sh
docker compose -f docker/compose.yml up -d

# 2. Capture N sessions of 25 fetches each into data/pcaps/docker/session-NN/
scripts/capture_tor_traffic.sh 10 25

# 3. Run every experiment (synthetic + real)
cargo run --release
```

Step 3 alone reproduces every number in this file from the PCAPs committed to the repo. It writes the `.csv` files in `results/` itself and prints everything else; the `.txt` files are sections of that printed output. Steps 1–2 make new captures, and new captures will give slightly different numbers.
