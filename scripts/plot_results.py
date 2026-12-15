#!/usr/bin/env python3
"""Draws the figures for the report from the CSV and text results.

Writes PDF (for LaTeX) and PNG versions to results/plots/:
  methods_top1           top-1 accuracy of the three methods on every dataset
  roc_curves             ROC curves of the three methods on every captured dataset
  score_distributions    own-exit vs other-exit scores, per dataset and method
  padding_<dataset>      attack effectiveness against padding overhead, per
                         strategy and method (docker, shadow, tornet, synthetic)
  padding_latency        latency added to real packets by constant-rate padding

Needs matplotlib (it is in the tornettools venv):
  ~/.local/venvs/tornettools/bin/python scripts/plot_results.py
"""

import csv
import re
from collections import defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
RESULTS = ROOT / "results"
PLOTS = RESULTS / "plots"

METHODS = [("pearson", "Pearson"), ("cross_correlation", "Cross-correlation"), ("dtw", "DTW")]
COLORS = {"Pearson": "#4C72B0", "Cross-correlation": "#DD8452", "DTW": "#55A868"}
STRATEGY_COLORS = {"random": "#4C72B0", "constant-rate": "#C44E52", "adaptive": "#8172B3"}

# name, scores CSV, label
DATASETS = [
    ("docker", "docker_scores.csv", "Docker (Lab 6)"),
    ("shadow", "shadow_scores.csv", "Shadow,\ncurl-like"),
    ("shadow_markov", "shadow_markov_scores.csv", "Shadow,\nMarkov"),
    ("tornet", "tornet_scores.csv", "tornettools 1%,\ncurl-like"),
    ("tornet_markov", "tornet_markov_scores.csv", "tornettools 1%,\nMarkov"),
]

plt.rcParams.update({"font.size": 9, "axes.grid": True, "grid.alpha": 0.3, "figure.dpi": 150})


def save(fig, name):
    PLOTS.mkdir(parents=True, exist_ok=True)
    fig.tight_layout()
    for ext in ("pdf", "png"):
        fig.savefig(PLOTS / f"{name}.{ext}")
    plt.close(fig)
    print(f"results/plots/{name}.pdf/.png")


def load_scores(filename):
    """{method: [(client, exit, matching, score)]}"""
    rows = list(csv.DictReader((RESULTS / filename).open()))
    return {
        key: [(int(r["client"]), int(r["exit"]), r["matching"] == "true", float(r[key])) for r in rows]
        for key, _ in METHODS
    }


def top1(pairs):
    clients = sorted({c for c, _, _, _ in pairs})
    correct = 0
    for c in clients:
        own = [s for cc, _, m, s in pairs if cc == c and m][0]
        others = [s for cc, _, m, s in pairs if cc == c and not m]
        correct += all(own > o for o in others)
    return correct / len(clients), len(clients)


def roc(pairs):
    pos = sorted((s for _, _, m, s in pairs if m), reverse=True)
    neg = sorted((s for _, _, m, s in pairs if not m), reverse=True)
    thresholds = sorted({s for _, _, _, s in pairs}, reverse=True)
    points = [(0.0, 0.0)]
    for t in thresholds:
        points.append((sum(n >= t for n in neg) / len(neg), sum(p >= t for p in pos) / len(pos)))
    return points


def seed_spread():
    """Mean and standard deviation of top-1 over the Shadow seeds, from the text output."""
    text = (RESULTS / "shadow_seed_variability.txt").read_text()
    spread = {}
    for block in text.split("=== ")[1:]:
        name = "shadow_markov" if block.startswith("Shadow Markov") else "shadow"
        row = re.search(r"mean±sd\s+(.*)", block).group(1)
        values = re.findall(r"([\d.]+)% ± ([\d.]+)", row)
        spread[name] = [(float(m) / 100, float(s) / 100) for m, s in values]
    return spread


def plot_methods_top1():
    spread = seed_spread()
    labels, values, errors, chance = [], {m: [] for _, m in METHODS}, {m: [] for _, m in METHODS}, []
    for name, filename, label in DATASETS:
        scores = load_scores(filename)
        if name in spread:
            label += "\n(5 seeds, mean ± sd)"
        labels.append(label)
        for i, (key, method) in enumerate(METHODS):
            accuracy, n = top1(scores[key])
            if name in spread:
                accuracy, sd = spread[name][i]
            else:
                sd = 0
            values[method].append(accuracy * 100)
            errors[method].append(sd * 100)
        chance.append(100 / n)

    fig, ax = plt.subplots(figsize=(7.5, 3.4))
    width = 0.26
    for i, (_, method) in enumerate(METHODS):
        xs = [x + (i - 1) * width for x in range(len(labels))]
        yerr = [e if e > 0 else float("nan") for e in errors[method]]
        ax.bar(xs, values[method], width, yerr=yerr, capsize=2, label=method, color=COLORS[method])
    for x, c in enumerate(chance):
        ax.hlines(c, x - 0.45, x + 0.45, colors="black", linestyles="dashed", linewidth=1,
                  label="chance (1/N)" if x == 0 else None)
    ax.set_xticks(range(len(labels)), labels, fontsize=7.5)
    ax.set_ylabel("Own exit ranked first (%)")
    ax.set_ylim(0, 105)
    ax.set_title("Top-1 accuracy of the correlation methods on captured traffic")
    ax.legend(fontsize=7.5, ncol=4, loc="upper right")
    save(fig, "methods_top1")


def plot_roc_curves():
    fig, axes = plt.subplots(1, len(DATASETS), figsize=(12, 2.8), sharey=True)
    for ax, (name, filename, label) in zip(axes, DATASETS):
        scores = load_scores(filename)
        for key, method in METHODS:
            points = roc(scores[key])
            ax.plot([p[0] for p in points], [p[1] for p in points], label=method, color=COLORS[method])
        ax.plot([0, 1], [0, 1], "k--", linewidth=0.8)
        ax.set_title(label.replace("\n", " "), fontsize=8)
        ax.set_xlabel("False positive rate")
        ax.set_aspect("equal")
    axes[0].set_ylabel("True positive rate")
    axes[0].legend(fontsize=7, loc="lower right")
    save(fig, "roc_curves")


def plot_score_distributions():
    fig, axes = plt.subplots(len(METHODS), len(DATASETS), figsize=(12, 5.5))
    for col, (name, filename, label) in enumerate(DATASETS):
        scores = load_scores(filename)
        for row, (key, method) in enumerate(METHODS):
            ax = axes[row][col]
            own = [s for _, _, m, s in scores[key] if m]
            other = [s for _, _, m, s in scores[key] if not m]
            low, high = min(own + other), max(own + other)
            bins = [low + (high - low) * k / 25 for k in range(26)]
            ax.hist(other, bins=bins, density=True, alpha=0.5, label="other exits", color="grey")
            ax.hist(own, bins=bins, density=True, alpha=0.6, label="own exit", color=COLORS[method])
            if row == 0:
                ax.set_title(label.replace("\n", " "), fontsize=8)
            if col == 0:
                ax.set_ylabel(method)
            ax.tick_params(labelsize=6)
    axes[0][0].legend(fontsize=6)
    fig.suptitle("Score of the client's own exit vs the other exits", fontsize=9)
    save(fig, "score_distributions")


def plot_padding(rows, name, title, chance):
    """rows: dicts with strategy, overhead (%), method, top1 (0-1), optional auc."""
    has_auc = all(r.get("auc") is not None for r in rows)
    nrows = 2 if has_auc else 1
    fig, axes = plt.subplots(nrows, 3, figsize=(10, 2.9 * nrows), squeeze=False, sharex=True)
    baseline = {r["method"]: r for r in rows if r["strategy"] in ("none", "baseline")}
    for col, (_, method) in enumerate(METHODS):
        for row, metric in enumerate(["top1", "auc"][:nrows]):
            ax = axes[row][col]
            for strategy, color in STRATEGY_COLORS.items():
                points = sorted((r["overhead"], r[metric]) for r in rows
                                if r["strategy"] == strategy and r["method"] == method)
                if method in baseline:
                    points = [(0.0, baseline[method][metric])] + points
                ax.plot([p[0] for p in points], [p[1] * (100 if metric == "top1" else 1) for p in points],
                        "o-", markersize=3, color=color, label=strategy)
            level = chance * 100 if metric == "top1" else 0.5
            ax.axhline(level, color="black", linestyle="--", linewidth=0.8, label="chance")
            ax.set_xscale("symlog", linthresh=10)
            ax.set_xlim(left=0)
            if row == 0:
                ax.set_title(method)
            if row == nrows - 1:
                ax.set_xlabel("Overhead: chaff packets / real packets (%)")
            if col == 0:
                ax.set_ylabel("Top-1 accuracy (%)" if metric == "top1" else "AUC")
            if metric == "top1":
                ax.set_ylim(-3, 103)
            else:
                ax.set_ylim(0.2, 1.02)
    axes[0][0].legend(fontsize=7)
    fig.suptitle(title, fontsize=9)
    save(fig, name)


def capture_padding_rows():
    by_dataset = defaultdict(list)
    for r in csv.DictReader((RESULTS / "capture_padding_evaluation.csv").open()):
        by_dataset[r["dataset"]].append({
            "strategy": r["strategy"],
            "setting": r["setting"],
            "overhead": float(r["overhead_percent"]),
            "latency": float(r["mean_added_latency_ms"]),
            "method": "Cross-correlation" if r["method"] == "Cross-Correlation" else r["method"],
            "top1": float(r["top1_accuracy"]),
            "auc": float(r["auc"]),
        })
    return by_dataset


def plot_capture_padding():
    labels = {"docker": "Docker (10 sessions)", "shadow": "Shadow, curl-like (20 clients)",
              "tornet": "tornettools 1%, curl-like (20 clients)"}
    for dataset, rows in capture_padding_rows().items():
        n = len({r["setting"] for r in rows}) and (10 if dataset == "docker" else 20)
        plot_padding(rows, f"padding_{dataset}",
                     f"Padding the captured client PCAPs: {labels[dataset]}", 1 / n)


def plot_synthetic_padding():
    rows = []
    for r in csv.DictReader((RESULTS / "padding_evaluation.csv").open()):
        strategy = {"Baseline": "baseline", "Random": "random", "Constant-Rate": "constant-rate",
                    "Adaptive": "adaptive"}[r["strategy"]]
        rows.append({
            "strategy": strategy,
            "overhead": float(r["overhead_percent"]),
            "method": "Cross-correlation" if r["method"] == "Cross-Correlation" else r["method"],
            "top1": float(r["top1_accuracy"]),
            "auc": None,
        })
    plot_padding(rows, "padding_synthetic", "Padding synthetic flows (20 flows, src/padding_evaluation.rs)", 1 / 20)


def plot_padding_latency():
    fig, ax = plt.subplots(figsize=(4.5, 3))
    for dataset, rows in capture_padding_rows().items():
        points = sorted({(r["overhead"], r["latency"], r["setting"]) for r in rows if r["strategy"] == "constant-rate"})
        ax.plot([p[0] for p in points], [p[1] for p in points], "o-", markersize=3, label=dataset)
        if dataset == "docker":
            for overhead, latency, setting in points:
                ax.annotate(setting, (overhead, latency), fontsize=6, xytext=(3, 3), textcoords="offset points")
    ax.set_xscale("symlog", linthresh=10)
    ax.set_yscale("log")
    ax.set_xlabel("Overhead (%)")
    ax.set_ylabel("Mean delay of real packets (ms)")
    ax.set_title("Constant-rate padding: bandwidth vs latency", fontsize=9)
    ax.legend(fontsize=7)
    save(fig, "padding_latency")


if __name__ == "__main__":
    plot_methods_top1()
    plot_roc_curves()
    plot_score_distributions()
    plot_capture_padding()
    plot_synthetic_padding()
    plot_padding_latency()
