# Threats to Anonymity — Report Notes

Systems Privacy — Project 2, NOVA FCT, 2026/27

Repository: https://github.com/beatrizlaranjinha/threats_to_anonymity

Status recorded on 13 December 2026. These are working notes, not the final scientific paper.

## Experimental setup and motivation

The original Lab 6 requires a private Tor network; Lab 7 uses packet captures from that network and Shadow. Due to local setup difficulties on macOS, the initial implementation was developed and validated using controlled synthetic traffic in Rust. The instructor reportedly allowed work to continue without Docker; this does not establish that synthetic traces alone satisfy the final requirements. A teammate is expected to prepare Tor infrastructure and collect traces later. No Tor measurements are available in these notes.

The synthetic generator produces packet arrival timestamps in microseconds, starting at zero, with uniformly sampled inter-packet intervals between 10 and 100 ms. The simulated network adds a constant base latency and independently sampled non-negative per-packet jitter. It rejects timestamp overflow and out-of-order sequences. The current model does not simulate Tor circuits, congestion, loss, retransmissions, aggregation or control traffic.

## Implementation and validation

- `traffic.rs`: `calculate_ipats`, `generate_flow`, `simulate_network`.
- `correlation.rs`: `pearson_correlation`, `correlation_at_lag`, `cross_correlation`, `dtw_similarity` (and private `relative_distance`).
- `pcap.rs`: `read_timestamps` using `pcap-file` 2.0.0; reads classic PCAP timestamps in microseconds from an already filtered source. No flow separation or PCAP-based evaluation yet.
- `evaluation.rs`: `evaluate_pearson`, `evaluate_cross_correlation`, `evaluate_correlation_methods`.
- `main.rs`: runs all three synthetic experiments.

Rust implementation uses iterators (`map`, `scan`, `fold`, `zip`, `collect`) and explicit error handling. Random generation uses seeded `StdRng` from `rand` 0.9; retain `Cargo.lock` for reproducibility.

The IPAT representation uses `IPAT_i = t_i - t_(i-1)` and produces N−1 intervals from N timestamps. Constant time offsets cancel; variable delays do not. Pearson is implemented directly and rejects unequal lengths, fewer than two observations and zero variance. The lab asks for an existing Pearson library, so reference-library validation and/or adoption remain pending. Cross-correlation computes Pearson on overlapping slices at different integer lags, selects the maximum signed coefficient and prefers smaller absolute lag on an exact tie. Minimum overlap avoids trivial very short matches. It supports unequal sequence lengths.

### Confirmed test results

| Milestone | Passed tests (cumulative) |
|---|---:|
| IPAT extraction | 5 |
| Synthetic traffic generation | 8 |
| Network delay simulation | 12 |
| Pearson correlation | 18 |
| PCAP reader | 21 |
| Cross-correlation | 27 |
| Dynamic Time Warping | 33 |

Latest reported test result: 33 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out. All three synthetic experiments subsequently ran successfully in release mode. `cargo check` also completed successfully, with one `dead_code` warning for `read_timestamps`: the reader is tested but not yet used by the executable. This warning is not an experimental finding and need not appear in the final paper.

## Preliminary experiment parameters

| Parameter | Value |
|---|---|
| Packets per flow | 1,000 |
| IPATs per flow | 999 |
| Synthetic IPAT distribution | Uniform integer intervals, 10–100 ms inclusive |
| Base latency | 40 ms |
| Additional jitter | Uniform integer intervals, 0–2 ms inclusive |
| Original flow seed | 42 |
| Network jitter seed | 43 |
| Independent flow seed | 44 |
| Cross-correlation maximum lag | 10 sequence positions, both directions |
| Minimum overlap | 900 IPATs |
| Artificial shift | One IPAT of 75 ms prepended; final IPAT removed |

These parameters were selected for a controlled demonstration, not calibrated using Tor data. A positive lag of 1 in the implementation means comparing x[i] with y[i+1]. The shift is a global sequence-index shift, not a measured network delay.

## Confirmed preliminary results

Values transcribed from the user's successful `cargo run` output.

| Scenario | Pearson's R | Cross-correlation (max R) | Best lag |
|---|---:|---:|---:|
| Related | 0.999503 | 0.999503 | 0 |
| Shifted | 0.007925 | 0.999503 | +1 |
| Independent | -0.017074 | 0.052374 | +2 |

The standalone Pearson baseline yielded 0.999503 for related flows and -0.017074 for independent flows. The later comparison reproduced those Pearson results using the same seeds. These are not independent repeated trials.

Expected raw output paths in the repository: `results/pearson_baseline.txt` and `results/correlation_comparison.txt`. Their presence in the repository is not verified here.

### Interpretation

- Related flows: both methods recovered nearly perfect positive linear correlation under low simulated jitter. A constant latency cancels when computing IPATs.
- Shifted flows: ordinary Pearson compared misaligned IPATs and returned a near-zero coefficient; lag-based cross-correlation recovered the original temporal alignment at lag +1.
- Independent flows: both scores were near zero. Searching 21 candidate lags and selecting the maximum can increase chance correlations, as illustrated by the higher independent-flow score. This single observation does not quantify the false-positive rate.

### Draft paragraph (English)

A preliminary experiment was conducted using synthetic traffic to validate the correlation methods under controlled conditions. Each flow consisted of 1,000 packets, with a simulated base latency of 40 ms and additional jitter bounded by 2 ms. For aligned related flows, Pearson's correlation and lag-based cross-correlation both achieved a coefficient of 0.999503. Introducing a one-position shift reduced Pearson's coefficient to 0.007925, whereas cross-correlation recovered a coefficient of 0.999503 at lag +1. Independently generated flows yielded coefficients of -0.017074 and 0.052374, respectively. These observations illustrate the ability of lag-based cross-correlation to recover a global sequence alignment under the simulated conditions. They do not establish attack effectiveness on Tor traffic or provide estimates of detection accuracy or false-positive rates.

## Limitations and remaining evaluation

- One related pair, one shifted variant of it and one independent pair; no statistical replication, TPR, FPR, top-1 accuracy or generalization claims yet.
- Synthetic traffic is uniformly generated and simplified; the near-perfect baseline is unsurprising given the small jitter and absence of loss or extra packets.
- Global lag search cannot necessarily compensate for packet losses or insertions throughout a flow.
- Real PCAP integration requires capture filtering, labeled matching/non-matching flows, and a documented policy for unequal-length comparisons and invalid scores. Re-run all methods on the same captured data; do not relabel synthetic results as Tor results.
- Validate Pearson against an existing reference library as requested by the lab.
- Third non-ML method (DTW) implemented and tested; compare all N² pairs (N matching and N(N−1) non-matching), top-1 accuracy, TPR and FPR at varying thresholds.
- Implement random, constant-rate and a third literature-based padding strategy; compare all three methods and quantify padding overhead. Integrate PCAP reading/writing where appropriate.
- Complete Lab 8 baseline and two defenses (mix-generated dummy messages and heartbeat messages), preserving the supplied adversary/proxy; quantify attack success, overhead, latency, detection time and false alarms as applicable.
- Keep logs, plots, source code and README instructions. Do not publish private packet captures in the public GitHub repository.

## Assignment references and final report constraints

- Lab 6: https://noblocking.kgallagher.me/files/ps/2627/proj2/building_tor_network.html
- Lab 7 capture: https://noblocking.kgallagher.me/files/ps/2627/proj2/capture_traffic.html
- Lab 7 correlation: https://noblocking.kgallagher.me/files/ps/2627/proj2/running_correlation.html
- Lab 8: https://noblocking.kgallagher.me/files/ps/2627/proj2/n_minus_one_attack.html
- Lab 9: https://noblocking.kgallagher.me/files/ps/2627/proj2/how_to_write.html
- Project 2: https://noblocking.kgallagher.me/files/ps/2627/proj2/project_2.html
- AI disclosure: https://noblocking.kgallagher.me/files/ps/2627/proj2/ai_disclosure.html (check exact requirements before submission).

The supplied Project 2 instructions require LaTeX `\documentclass[sigconf]{acmart}`, BibTeX with `ACM-Reference-Format`, no template spacing or margin modifications, and at most eight pages excluding references. Deadline: 16 December 2026, 23:59. Preserve evidence of AI assistance in accordance with the course policy.

## Three-method comparison — confirmed results, 13 December 2026

Command: `cargo run --release | tee results/three_methods_comparison.txt`. The user's output confirms successful execution and 33 passing unit tests (0 failed). Only the unused PCAP reader warning remains.

| Scenario | Pearson | Cross-correlation | DTW similarity | Best cross-correlation lag |
|---|---:|---:|---:|---:|
| Related | 0.999503 | 0.999503 | 0.983865 | 0 |
| Global shift | 0.007925 | 0.999503 | 0.983451 | +1 |
| Local misalignment | 0.500487 | 0.506826 | 0.983653 | +1 |
| Independent | -0.017074 | 0.052374 | 0.802966 | +2 |

All baseline parameters remain unchanged. The local misalignment is introduced by duplicating the middle IPAT of the delayed sequence and truncating its final IPAT to preserve length. It is an artificial index perturbation, not a realistic packet loss or insertion model. The same seeds and base flows are reused across scenarios; these are not independent replications.

DTW uses the recurrence D(i,j) = c(x_i,y_j) + min(D(i-1,j), D(i,j-1), D(i-1,j-1)), with D(0,0)=0 and other boundary entries infinite. The local cost is |x-y|/max(x,y,1). The final accumulated cost is divided by max(n,m), and converted to S=1/(1+normalized cost). These local cost and normalization choices are project-specific. With this cost and normalization the score lies in [0.5,1] (a path of length max(n,m) exists with individual costs at most 1). A score of 1 is possible for unequal sequences containing repeated identical values. Runtime O(nm), auxiliary memory O(m); no machine learning.

Interpretation: DTW maintains similar scores for all three related scenarios, including local misalignment (0.983653 vs aligned 0.983865), whereas Pearson and cross-correlation drop to around 0.50 under local misalignment. However, the independent pair has a DTW score of 0.802966. The score scales are different, so raw coefficients cannot be used to claim that one method is better. Compare top-1 accuracy, TPR/FPR across thresholds and computation time on a common collection of labeled pairs, including more realistic perturbations and authorized Tor PCAPs when available. No claim of superiority or Tor attack effectiveness is justified yet.

Potential draft paragraph: Under a controlled local sequence perturbation, Pearson and lag-based cross-correlation returned scores of 0.500487 and 0.506826, respectively, whereas DTW retained a score of 0.983653, close to its aligned baseline of 0.983865. This is consistent with the ability of DTW to accommodate local alignment changes. Nevertheless, DTW also assigned a similarity of 0.802966 to the independent pair. Because the methods use different score scales, classification performance must be evaluated using method-specific thresholds and multiple labeled flow pairs rather than directly comparing coefficients.

## Multiple-flow evaluation — confirmed results, 13 December 2026

Command: `cargo run --release | tee results/multiple_flow_evaluation.txt`. User output confirms 33 passing unit tests and successful release execution; unused PCAP reader warning remains. No dedicated metric tests have been added yet.

20 synthetic clients, 20 corresponding exits; 1,000 packets (999 IPATs) per flow; client seeds 1000–1019 and jitter seeds 2000–2019; base latency 40 ms, additive uniform jitter 0–2 ms. Each scenario contains 400 pairs (20 matching and 380 nonmatching), with 800 pair evaluations across both scenarios and 2,400 method scores. The second scenario duplicates the midpoint IPAT of every exit sequence and truncates the final IPAT. It reuses the same underlying flows; these are not independent replications. Cross-correlation searches lags -10 through +10 with minimum overlap 900. A top-1 tie is counted as a failure. Scores at or above the threshold classify a pair as matching. Threshold grids are exploratory and not independently calibrated. Expected CSV paths: `results/aligned_scores.csv` and `results/misaligned_scores.csv`; raw files not independently inspected.

All three methods achieved 100% top-1 accuracy (20/20) in each scenario.

| Scenario | Method | Threshold | TPR (%) | FPR (%) |
|---|---|---:|---:|---:|
| Aligned | Pearson | 0.10 | 100 | 0.53 |
| Aligned | Pearson | 0.30 | 100 | 0 |
| Aligned | Pearson | 0.50 | 100 | 0 |
| Aligned | Pearson | 0.70 | 100 | 0 |
| Aligned | Pearson | 0.90 | 100 | 0 |
| Aligned | Cross-correlation | 0.10 | 100 | 1.58 |
| Aligned | Cross-correlation | 0.30 | 100 | 0 |
| Aligned | Cross-correlation | 0.50 | 100 | 0 |
| Aligned | Cross-correlation | 0.70 | 100 | 0 |
| Aligned | Cross-correlation | 0.90 | 100 | 0 |
| Aligned | DTW | 0.80 | 100 | 71.05 |
| Aligned | DTW | 0.85 | 100 | 0 |
| Aligned | DTW | 0.90 | 100 | 0 |
| Aligned | DTW | 0.95 | 100 | 0 |
| Aligned | DTW | 0.98 | 100 | 0 |
| Locally misaligned | Pearson | 0.10 | 100 | 0 |
| Locally misaligned | Pearson | 0.30 | 100 | 0 |
| Locally misaligned | Pearson | 0.50 | 50 | 0 |
| Locally misaligned | Pearson | 0.70 | 0 | 0 |
| Locally misaligned | Pearson | 0.90 | 0 | 0 |
| Locally misaligned | Cross-correlation | 0.10 | 100 | 1.84 |
| Locally misaligned | Cross-correlation | 0.30 | 100 | 0 |
| Locally misaligned | Cross-correlation | 0.50 | 75 | 0 |
| Locally misaligned | Cross-correlation | 0.70 | 0 | 0 |
| Locally misaligned | Cross-correlation | 0.90 | 0 | 0 |
| Locally misaligned | DTW | 0.80 | 100 | 70.26 |
| Locally misaligned | DTW | 0.85 | 100 | 0 |
| Locally misaligned | DTW | 0.90 | 100 | 0 |
| Locally misaligned | DTW | 0.95 | 100 | 0 |
| Locally misaligned | DTW | 0.98 | 100 | 0 |

Interpretation: DTW maintains observed separation at all tested thresholds from 0.85 to 0.98 in both scenarios. Pearson and cross-correlation lose sensitivity at stricter thresholds (0.70 and 0.90), but both retain perfect observed classification at 0.30 across both scenarios. All methods tie in top-1 accuracy. Therefore no overall superiority in classification is established; DTW is more stable under the specific artificial perturbation. DTW's low threshold of 0.80 yields 270/380 and 267/380 false positives respectively, illustrating the importance of method-specific threshold calibration. The 800 pairs share underlying flows; do not treat them as 800 independent samples. These synthetic data are unusually easy to distinguish and do not establish effectiveness on Tor. Need held-out threshold calibration, realistic perturbations, actual authorized Tor traces, and computational timing comparisons before generalizing. Earlier notes saying no multiple-flow evaluation yet are superseded by this section. Metrics unit tests, full ROC curves from raw CSVs, Pearson library validation, padding, and Lab 8 still pending.

Draft paragraph (English): Across 20 synthetic client flows and their corresponding exit flows, all three methods achieved a top-1 matching accuracy of 100% in both the aligned and locally misaligned scenarios. At a threshold of 0.50, local misalignment reduced Pearson's true positive rate to 50% and cross-correlation's to 75%, without observed false positives. DTW retained a true positive rate of 100% and a false positive rate of 0% at thresholds from 0.85 to 0.98. However, both Pearson-based methods also achieved perfect observed classification at a threshold of 0.30 in both scenarios. Thus, DTW demonstrated stability under the controlled perturbation rather than improved top-1 identification accuracy. These findings are exploratory and require validation on realistic packet captures.


## Traffic padding evaluation — confirmed results, 13 December 2026

Command: `cargo run --release | tee results/padding_experiment.txt`. User-supplied terminal output confirms 53 unit tests passed, zero failures, and successful completion of all ten padding configurations. The only release warning is the unused PCAP reader. Three new metric tests cover perfect classification, undefined scores and ties. This section supersedes earlier pending padding implementation/evaluation notes.

### Experimental setup

20 synthetic clients and corresponding exits, 300 original packets per flow (6,000 original client packets total), original client seeds 1000–1019, jitter seeds 2000–2019 and padding seeds 3000–3019. Base latency 40 ms, additive uniform jitter 0–2 ms. Each configuration evaluates 400 pairs (20 matching and 380 nonmatching), for 4,000 pair evaluations and 12,000 method-score attempts across ten settings. The underlying flows are reused across configurations, not independent samples. Thresholds: Pearson 0.30, cross-correlation 0.30, DTW 0.90. Pearson uses the lag-zero common prefix; cross-correlation searches ±10 indices; minimum overlap 250. DTW uses the complete sequences. Undefined scores are non-positive classifications and cannot win top-1; ties count as failures; undefined competing scores are excluded from ranking. Coverage is the proportion of defined scores. Packet overhead = 100 × (padded count − original count)/original count; this is not byte overhead. Exits remain unmodified in this offline experiment, even for constant-rate shaping; added latency is not measured. Random padding uses a fixed dummy count with uniformly sampled timestamps; constant rate schedules at fixed slots and queues real packets; adaptive is a simplified gap-filling strategy inspired by adaptive padding, not full WTF-PAD. Raw CSVs expected at `results/padding_evaluation.csv` and `results/padding_scores.csv` have not been independently inspected; these figures derive from the terminal output, with displayed precision.

### Complete measured results

| Strategy | Configuration | Dummy packets (total) | Overhead (%) | Method | TPR (%) | FPR (%) | Top-1 (%) | Coverage (%) |
|---|---|---:|---:|---|---:|---:|---:|---:|
| Baseline | None | 0 | 0.00 | Pearson | 100.00 | 0.00 | 100.00 | 100.00 |
| Baseline | None | 0 | 0.00 | Cross-Correlation | 100.00 | 0.00 | 100.00 | 100.00 |
| Baseline | None | 0 | 0.00 | DTW | 100.00 | 0.00 | 100.00 | 100.00 |
| Random | 25% | 1500 | 25.00 | Pearson | 0.00 | 0.00 | 10.00 | 100.00 |
| Random | 25% | 1500 | 25.00 | Cross-Correlation | 0.00 | 0.00 | 0.00 | 100.00 |
| Random | 25% | 1500 | 25.00 | DTW | 0.00 | 0.00 | 100.00 | 100.00 |
| Random | 50% | 3000 | 50.00 | Pearson | 0.00 | 0.00 | 5.00 | 100.00 |
| Random | 50% | 3000 | 50.00 | Cross-Correlation | 0.00 | 0.00 | 0.00 | 100.00 |
| Random | 50% | 3000 | 50.00 | DTW | 0.00 | 0.00 | 100.00 | 100.00 |
| Random | 100% | 6000 | 100.00 | Pearson | 0.00 | 0.00 | 0.00 | 100.00 |
| Random | 100% | 6000 | 100.00 | Cross-Correlation | 0.00 | 0.00 | 10.00 | 100.00 |
| Random | 100% | 6000 | 100.00 | DTW | 0.00 | 0.00 | 80.00 | 100.00 |
| Constant-Rate | 40ms | 2242 | 37.37 | Pearson | 0.00 | 0.00 | 0.00 | 0.00 |
| Constant-Rate | 40ms | 2242 | 37.37 | Cross-Correlation | 0.00 | 0.00 | 0.00 | 0.00 |
| Constant-Rate | 40ms | 2242 | 37.37 | DTW | 0.00 | 0.00 | 5.00 | 100.00 |
| Constant-Rate | 30ms | 4972 | 82.87 | Pearson | 0.00 | 0.00 | 0.00 | 0.00 |
| Constant-Rate | 30ms | 4972 | 82.87 | Cross-Correlation | 0.00 | 0.00 | 0.00 | 0.00 |
| Constant-Rate | 30ms | 4972 | 82.87 | DTW | 0.00 | 0.00 | 5.00 | 100.00 |
| Constant-Rate | 20ms | 10446 | 174.10 | Pearson | 0.00 | 0.00 | 0.00 | 0.00 |
| Constant-Rate | 20ms | 10446 | 174.10 | Cross-Correlation | 0.00 | 0.00 | 0.00 | 0.00 |
| Constant-Rate | 20ms | 10446 | 174.10 | DTW | 0.00 | 0.00 | 5.00 | 100.00 |
| Adaptive | 50-80ms | 2338 | 38.97 | Pearson | 0.00 | 0.00 | 0.00 | 100.00 |
| Adaptive | 50-80ms | 2338 | 38.97 | Cross-Correlation | 0.00 | 0.00 | 5.00 | 100.00 |
| Adaptive | 50-80ms | 2338 | 38.97 | DTW | 0.00 | 0.00 | 100.00 | 100.00 |
| Adaptive | 30-50ms | 5297 | 88.28 | Pearson | 0.00 | 0.00 | 0.00 | 100.00 |
| Adaptive | 30-50ms | 5297 | 88.28 | Cross-Correlation | 0.00 | 0.00 | 5.00 | 100.00 |
| Adaptive | 30-50ms | 5297 | 88.28 | DTW | 0.00 | 0.00 | 50.00 | 100.00 |
| Adaptive | 15-30ms | 11671 | 194.52 | Pearson | 0.00 | 0.00 | 5.00 | 100.00 |
| Adaptive | 15-30ms | 11671 | 194.52 | Cross-Correlation | 0.00 | 0.00 | 5.00 | 100.00 |
| Adaptive | 15-30ms | 11671 | 194.52 | DTW | 0.00 | 0.00 | 5.00 | 100.00 |

### Interpretation and limitations

All three methods achieve 100% top-1, TPR and coverage, with 0% FPR, in the unpadded baseline. Every padded configuration yields 0% TPR and 0% FPR for all three at the fixed exploratory thresholds. This does not imply anonymity: DTW still ranks the true exit first for 20/20 clients with random 25% and 50% padding and adaptive 50–80 ms, despite rejecting all pairs at its threshold. At random 100% overhead DTW still identifies 16/20 clients; adaptive 30–50 ms gives 10/20; adaptive 15–30 ms gives 1/20. Constant-rate padding at all three tested intervals gives 1/20 DTW identifications with 100% coverage; Pearson and cross-correlation have zero coverage because the shaped client's IPATs have zero variance, so their reported 0% top-1 means no valid scores, not proof of unlinkability. With 20 possible exits, uniform random selection has expected top-1 of 5%; an observed 1/20 is consistent with that baseline but does not establish statistical equivalence or anonymity. Cross-correlation's random-padding top-1 is nonmonotonic (0%, 0%, 10%); avoid claiming a universal monotonic trend from this small single-seed dataset. Constant rate at 40 ms yields the lowest observed overhead (37.37%) among the tested settings that reduce DTW top-1 to 5%, compared to adaptive 15–30 ms (194.52%). This is conditional on the synthetic model, offline unchanged exits, fixed configuration and selected attacker representation. Constant-rate shaping can delay real packets, and duration, size and other metadata may remain informative. Real Tor traces, PCAP writing, timing and independent validation remain pending. A real network would also propagate the schedule-induced delays to the exit. Do not equate packet-count overhead to actual bandwidth without packet sizes. 

Draft paragraph (English): Under the controlled synthetic workload, all padding strategies reduced the true positive rate to zero at the fixed decision thresholds. Nevertheless, DTW retained 100% top-1 identification accuracy at 25% and 50% random-padding overhead, illustrating why threshold-based rejection alone is insufficient to assess privacy. Constant-rate shaping with a 40 ms slot interval reduced DTW top-1 accuracy to 5% at 37.37% packet-count overhead; the Pearson-based methods were undefined because the shaped IPAT sequence had zero variance. The strongest tested adaptive configuration achieved the same observed DTW accuracy at 194.52% overhead. These results are specific to the offline synthetic workload and do not establish effectiveness against other traffic features or real Tor traffic. The experiment did not measure added latency or modify the exit traces.

Next: preserve logs and CSVs, generate plots from the measured points, implement authorized PCAP integration and Lab 8 / Project 2 Part 3; verify the instructor's requirements and AI disclosure before finalizing the report.
