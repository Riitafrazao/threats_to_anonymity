
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
import pandas as pd

from cycler import cycler


REPORT = Path(__file__).resolve().parent
ROOT = REPORT.parent
FIGURES = REPORT / "figures"

FIGURES.mkdir(parents=True, exist_ok=True)


# Colour palette

DRY_SAGE = "#CCD5AE"
BEIGE = "#E9EDC9"
CORNSILK = "#FEFAE0"
PAPAYA_WHIP = "#FAEDCD"
LIGHT_BRONZE = "#D4A373"

OUTLINE = "#8C6A52"
TEXT = "#383838"
GRID = "#D8D8D8"

COLORS = [
    DRY_SAGE,
    BEIGE,
    CORNSILK,
    PAPAYA_WHIP,
    LIGHT_BRONZE,
]

METHODS = [
    "Pearson",
    "Cross-Correlation",
    "DTW",
]

METHOD_COLORS = {
    "Pearson": DRY_SAGE,
    "Cross-Correlation": PAPAYA_WHIP,
    "DTW": LIGHT_BRONZE,
}

plt.style.use("default")

plt.rcParams.update({
    "font.size": 9,
    "axes.labelsize": 9,
    "axes.titlesize": 10,
    "legend.fontsize": 8,

    "axes.prop_cycle": cycler(color=COLORS),

    "figure.facecolor": "#FFFFFF",
    "axes.facecolor": "#FFFFFF",

    "text.color": TEXT,
    "axes.labelcolor": TEXT,
    "axes.edgecolor": "#B0B0B0",

    "xtick.color": TEXT,
    "ytick.color": TEXT,

    "axes.spines.top": False,
    "axes.spines.right": False,

    "axes.axisbelow": True,

    "grid.color": GRID,
    "grid.linestyle": "-",
    "grid.linewidth": 0.5,

    "lines.linewidth": 1.8,
    "lines.markersize": 5,

    "patch.edgecolor": OUTLINE,
    "patch.linewidth": 0.5,
    "patch.force_edgecolor": True,

    "hatch.linewidth": 0.0,

    "legend.frameon": False,

    "pdf.fonttype": 42,
    "ps.fonttype": 42,
})


def save_figure(fig, filename):
    fig.tight_layout()

    fig.savefig(
        FIGURES / filename,
        format="pdf",
        bbox_inches="tight",
        facecolor="white",
    )

    plt.close(fig)

    print(f"Generated: {filename}")


# Figure 1: Correlation comparison

def correlation_comparison():
    datasets = [
        "Synthetic",
        "Docker",
        "Shadow",
        "Shadow\nMarkov",
        "tornettools",
        "tornettools\nMarkov",
    ]

    results = {
        "Pearson": [100, 10, 0, 5, 0, 15],
        "Cross-Correlation": [100, 0, 0, 10, 15, 10],
        "DTW": [100, 100, 20, 25, 15, 10],
    }

    x = np.arange(len(datasets))
    width = 0.25

    fig, ax = plt.subplots(figsize=(7, 2.8))

    for i, method in enumerate(METHODS):
        ax.bar(
            x + (i - 1) * width,
            results[method],
            width,
            label=method,
            color=METHOD_COLORS[method],
            edgecolor=OUTLINE,
            linewidth=0.5,
            hatch="",
        )

    ax.set_xticks(x, datasets)
    ax.set_ylabel("Top-1 accuracy (%)")
    ax.set_ylim(0, 115)
    ax.set_yticks([0, 25, 50, 75, 100])

    ax.legend(
        ncol=3,
        loc="upper center",
        bbox_to_anchor=(0.5, 1.12),
    )

    ax.grid(axis="y", alpha=0.6)

    save_figure(
        fig,
        "correlation_comparison.pdf",
    )


# Figure 2: Shadow variability

def shadow_variability():
    x = np.arange(len(METHODS))
    width = 0.32

    request_mean = [4, 4, 14]
    request_std = [5.5, 6.5, 4.2]

    markov_mean = [8, 15, 15]
    markov_std = [7.6, 5, 6.1]

    fig, ax = plt.subplots(figsize=(3.5, 2.8))

    ax.bar(
        x - width / 2,
        request_mean,
        width,
        yerr=request_std,
        capsize=3,
        label="Request-based",
        color=DRY_SAGE,
        edgecolor=OUTLINE,
        ecolor=OUTLINE,
        linewidth=0.5,
        hatch="",
    )

    ax.bar(
        x + width / 2,
        markov_mean,
        width,
        yerr=markov_std,
        capsize=3,
        label="Markov",
        color=LIGHT_BRONZE,
        edgecolor=OUTLINE,
        ecolor=OUTLINE,
        linewidth=0.5,
        hatch="",
    )

    ax.axhline(
        5,
        color=OUTLINE,
        linestyle="--",
        linewidth=1,
        label="Chance",
    )

    ax.set_xticks(
        x,
        ["Pearson", "Cross-corr.", "DTW"],
    )

    ax.set_ylabel("Top-1 accuracy (%)")
    ax.set_ylim(-5, 30)
    ax.set_yticks([0, 5, 10, 15, 20, 25, 30])

    ax.legend(
        loc="upper left",
        fontsize=7,
    )

    ax.grid(axis="y", alpha=0.6)

    save_figure(
        fig,
        "shadow_variability.pdf",
    )


# Figure 3: Synthetic padding effectiveness

def padding_effectiveness():
    data = pd.read_csv(
        ROOT / "results" / "padding_evaluation.csv"
    )

    strategies = [
        "Random",
        "Constant-Rate",
        "Adaptive",
    ]

    baseline = data[data["strategy"] == "Baseline"]

    fig, axes = plt.subplots(
        1,
        3,
        figsize=(7, 2.8),
        sharey=True,
    )

    markers = ["o", "s", "^"]
    styles = ["-", "--", "-."]

    for ax, strategy in zip(axes, strategies):
        selected = data[
            data["strategy"] == strategy
        ]

        combined = pd.concat(
            [baseline, selected],
            ignore_index=True,
        )

        for method, marker, style in zip(
            METHODS,
            markers,
            styles,
        ):
            rows = combined[
                combined["method"] == method
            ].sort_values("overhead_percent")

            # Undefined scores are not zero accuracy.
            accuracy = (
                rows["top1_accuracy"] * 100
            ).where(rows["coverage"] > 0)

            ax.plot(
                rows["overhead_percent"],
                accuracy,
                marker=marker,
                linestyle=style,
                label=method,
                color=METHOD_COLORS[method],
                markeredgecolor=OUTLINE,
                markeredgewidth=0.6,
                linewidth=2,
            )

        ax.axhline(
            5,
            color=OUTLINE,
            linestyle=":",
            linewidth=1,
        )

        ax.set_title(
            strategy,
            fontweight="medium",
        )

        ax.set_xlabel("Overhead (%)")
        ax.set_ylim(-5, 105)
        ax.set_yticks([0, 25, 50, 75, 100])

        ax.grid(alpha=0.5)

        if strategy == "Constant-Rate":
            ax.text(
                0.5,
                0.55,
                "Pearson and cross-corr.\n"
                "undefined after padding",
                transform=ax.transAxes,
                ha="center",
                va="center",
                fontsize=7,
                bbox={
                    "facecolor": CORNSILK,
                    "edgecolor": "none",
                    "alpha": 0.9,
                    "boxstyle": "round,pad=0.4",
                },
            )

    axes[0].set_ylabel("Top-1 accuracy (%)")

    handles, labels = axes[0].get_legend_handles_labels()

    fig.legend(
        handles,
        labels,
        loc="upper center",
        ncol=3,
        bbox_to_anchor=(0.5, 1.04),
    )

    save_figure(
        fig,
        "synthetic_padding.pdf",
    )


# Figure 4: Heartbeat evaluation

def heartbeat_evaluation():
    timeout = [50, 100, 150, 200]

    false_alarms = [75, 37.5, 12.5, 0]
    detection = [60, 120, 150, 210]
    added_delay = [0, 12, 30, 43.75]

    fig, axes = plt.subplots(
        1,
        2,
        figsize=(7, 2.6),
    )

    # False alarms

    axes[0].fill_between(
        timeout,
        false_alarms,
        color=PAPAYA_WHIP,
        alpha=0.65,
    )

    axes[0].plot(
        timeout,
        false_alarms,
        marker="o",
        color=LIGHT_BRONZE,
        markeredgecolor=OUTLINE,
        markeredgewidth=0.6,
        linewidth=2,
    )

    for x, y in zip(timeout, false_alarms):
        axes[0].annotate(
            f"{y:g}%",
            (x, y),
            xytext=(0, 8),
            textcoords="offset points",
            ha="center",
            fontsize=8,
        )

    axes[0].set_title("False alarms")
    axes[0].set_xlabel("Timeout (ms)")
    axes[0].set_ylabel("False alarm rate (%)")
    axes[0].set_xticks(timeout)
    axes[0].set_ylim(0, 100)
    axes[0].grid(alpha=0.5)

    # Detection and additional latency

    axes[1].plot(
        timeout,
        detection,
        marker="o",
        color=LIGHT_BRONZE,
        markeredgecolor=OUTLINE,
        markeredgewidth=0.6,
        linewidth=2,
        label="Detection time",
    )

    axes[1].plot(
        timeout,
        added_delay,
        marker="s",
        linestyle="--",
        color=DRY_SAGE,
        markeredgecolor=OUTLINE,
        markeredgewidth=0.6,
        linewidth=2,
        label="Mean added delay",
    )

    axes[1].fill_between(
        timeout,
        added_delay,
        color=BEIGE,
        alpha=0.65,
    )

    axes[1].set_title("Detection and latency")
    axes[1].set_xlabel("Timeout (ms)")
    axes[1].set_ylabel("Time (ms)")
    axes[1].set_xticks(timeout)
    axes[1].set_ylim(0, 240)

    axes[1].legend(
        loc="upper left",
        fontsize=8,
    )

    axes[1].grid(alpha=0.5)

    save_figure(
        fig,
        "heartbeat_evaluation.pdf",
    )


# Generate all report figures

if __name__ == "__main__":
    correlation_comparison()
    shadow_variability()
    padding_effectiveness()
    heartbeat_evaluation()

    print("\nAll report figures generated successfully.")
