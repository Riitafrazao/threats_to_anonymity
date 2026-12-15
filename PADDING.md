# Chaff and traffic padding (Part 2)

In Tor the guard drops the padding cells a client sends, so an adversary watching the client sees the chaff and an adversary watching the exit does not. We simulate this as the project asks. We insert chaff packets into the **captured client PCAPs**, write new PCAPs, and correlate each padded client trace against the **unmodified exit trace** with all three methods (Pearson, cross-correlation, DTW).

## Code

| File | What |
|---|---|
| [src/padding.rs](src/padding.rs) | The three strategies, on packet timestamps (Beatriz) |
| [src/capture_padding.rs](src/capture_padding.rs) | Pads every captured client PCAP with every strategy, writes the padded PCAPs, and evaluates the three methods on them |
| [src/padding_evaluation.rs](src/padding_evaluation.rs) | The same strategies on synthetic flows (Beatriz), as a controlled baseline |
| [scripts/plot_results.py](scripts/plot_results.py) | The plots of attack effectiveness against overhead |

```bash
cargo run --release -- capture-padding           # pad + evaluate the captures (about 1 min)
~/.local/venvs/tornettools/bin/python scripts/plot_results.py
```

Padded PCAPs are written to `data/pcaps/padded/<dataset>/<strategy>-<setting>/<session>/client.pcap`. They are not committed: they are 55 MB and the command regenerates them byte for byte (the seeds are fixed). Real packets keep their bytes. Every chaff packet is a copy of the client's first packet, a full Tor cell to the guard, so chaff and real packets look the same on the wire. Timestamps stay in order, which the code checks.

## The strategies

1. **Random padding.** Chaff at random times over the flow. The number of chaff packets is a percentage of the real packets (10–400%), and each chaff time is uniform over the flow. This is a Poisson process conditioned on the number of chaff packets, since the points of a Poisson process, given their count, are uniform. Real packets are not delayed.
2. **Constant-rate padding.** The client sends exactly one packet per time slot (500 ms down to 20 ms). It is a real packet if one is waiting, chaff otherwise. A real packet waits for the next free slot, so this strategy costs **latency** as well as bandwidth. The output flow is perfectly regular: every gap equals the slot.
3. **Adaptive padding** (Shmatikov and Wang, ESORICS 2006; the basis of WTF-PAD, Juarez et al., ESORICS 2016). When the flow has been idle for a random timeout drawn from a range (400–800 ms down to 20–40 ms), a chaff packet is sent, and this repeats until the next real packet. It fills the gaps, which carry the timing signal, and leaves bursts alone. Real packets are not delayed.

**Overhead** is chaff packets / real packets. **Effectiveness** is top-1 accuracy (the own exit ranked first) and AUC (the probability that a matching pair scores higher than a non-matching one; 0.5 is chance). Pearson and cross-correlation are undefined on a perfectly constant flow (zero variance). With constant-rate padding they score 0, so they cannot tell any pair apart.

## Results (DTW, the only method that worked without padding)

| Dataset | Unpadded | Random padding needed for chance level | Adaptive padding needed for chance level | Constant-rate |
|---|---|---|---|---|
| Docker (10 sessions) | top-1 100%, AUC 0.96 | 50% overhead (AUC 0.54); top-1 10% at 200% | 31% overhead (top-1 20%, AUC 0.53) | chance at every slot size; slots of 100 ms: 34% overhead, real packets delayed 0.30 s on average |
| Shadow (20 clients) | top-1 20%, AUC 0.71 | 200–400% (AUC 0.60, 0.54) | 38–104% (AUC 0.63, 0.56) | chance at every slot size; 100 ms: 107% overhead, 0.12 s delay |
| tornettools 1% (20 clients) | top-1 15%, AUC 0.73 | 200% (AUC 0.53) | 43–115% (AUC 0.62, 0.60) | chance at every slot size; 100 ms: 123% overhead, 0.19 s delay |

Full tables: [results/capture_padding_evaluation.txt](results/capture_padding_evaluation.txt), [results/capture_padding_evaluation.csv](results/capture_padding_evaluation.csv). Plots: [results/plots/padding_docker.pdf](results/plots/padding_docker.pdf), [padding_shadow](results/plots/padding_shadow.pdf), [padding_tornet](results/plots/padding_tornet.pdf), [padding_latency](results/plots/padding_latency.pdf), and the synthetic baseline [padding_synthetic](results/plots/padding_synthetic.pdf).

**What this shows:**

- **A little chaff goes a long way against a strong attack.** On the Docker traces, where DTW was perfect, 10% random chaff already drops it to 60% (AUC 0.79), and about 50% brings it to chance.
- **Adaptive padding is the most bandwidth-efficient.** It targets the gaps, which are the signal DTW uses. It brings the attack to chance with less overhead than random padding: 31% against 50% in Docker. In the simulated networks it reaches chance-level top-1 at about 40%, where random padding needs 200%.
- **Constant-rate padding defeats all three methods at any overhead**, because it erases timing from the client flow entirely. Its price is latency instead. With few slots, real packets queue: 500 ms slots delay them by 21–24 s on average. With small slots it costs a lot of bandwidth: 20 ms slots mean 550–1000% overhead for a 15–25 ms delay. [padding_latency](results/plots/padding_latency.pdf) shows this trade-off.
- **Random padding barely hurts DTW in Shadow and tornettools below 100% overhead.** The AUC even rises a little (0.71 → 0.77 at 100% in Shadow). Those flows already contain many short gaps from network round trips, so uniformly placed chaff adds little new confusion.
- **On synthetic flows DTW is much more resistant** than on real traces ([padding_synthetic](results/plots/padding_synthetic.pdf)): it stays at 100% top-1 up to 50% random chaff. Synthetic flows have no drift between the two ends, so DTW's alignment absorbs the chaff. Real traces are where the defence matters.
- **Single runs.** With 20 clients a single run varies by about ±5 points of top-1 between seeds (see the Shadow seed experiment in [results.md](results.md)). So non-monotonic points such as 30–35% at 50% random padding are noise, not an effect.
