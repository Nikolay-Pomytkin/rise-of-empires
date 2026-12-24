"""Measure rendered audio, because nobody has to hear it to check it.

python3 tools/audio/measure.py [--pictures <folder>] <file or folder> ...

One line a file: length, loudness, peaks, how abruptly it starts and ends, and
where its energy lies. `--pictures` also draws a spectrogram of each, a sheet of
twelve at a time (needs matplotlib). Exits with 1 if a file clips or clicks.
"""

import sys
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy import signal

# A file that begins or ends further from zero than this clicks.
CLICK = 0.02


def k_weight(x, rate):
    """The two filters of ITU-R BS.1770: the head's shelf, then a high-pass."""
    for kind, f, q, gain in (("shelf", 1681.97, 0.7072, 3.99984), ("high", 38.1355, 0.50033, 0)):
        k = np.tan(np.pi * f / rate)
        a0 = 1 + k / q + k * k
        a = [1, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0]
        if kind == "shelf":
            vh = 10 ** (gain / 20)
            vb = vh**0.4996667741545416
            b = [(vh + vb * k / q + k * k) / a0, 2 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0]
        else:
            b = [1, -2, 1]
        x = signal.lfilter(b, a, x, axis=0)
    return x


def blocks(x, rate, seconds, hop):
    """Loudness (LUFS) of overlapping stretches."""
    n, step = round(rate * seconds), max(1, round(rate * hop))
    if len(x) < n:
        x = np.concatenate([x, np.zeros((n - len(x), x.shape[1]))])
    power = np.concatenate([[0], np.cumsum(np.sum(k_weight(x, rate) ** 2, axis=1))])
    mean = (power[n:] - power[:-n])[::step] / n
    return -0.691 + 10 * np.log10(np.maximum(mean, 1e-12))


def integrated(x, rate):
    """Gated loudness of the whole file."""
    level = blocks(x, rate, 0.4, 0.1)
    loud = level[level > -70]
    if not len(loud):
        return -70.0
    mean = lambda values: 10 * np.log10(np.mean(10 ** (values / 10)))
    return float(mean(loud[loud > mean(loud) - 10]))


def true_peak(x):
    """The highest point between samples too, looked for only near high samples."""
    n = 4096
    top = abs(x).max()
    highest = 0.0
    for at in range(0, len(x), n):
        if abs(x[at : at + n]).max() > 0.7 * top:
            near = x[max(0, at - 32) : at + n + 32]
            highest = max(highest, abs(signal.resample_poly(near, 4, 1, axis=0)).max())
    return float(highest)


def measure(path):
    x, rate = sf.read(path, always_2d=True)
    mono = x.mean(axis=1)
    f, power = signal.welch(mono, rate, nperseg=min(4096, len(mono)))
    share = np.cumsum(power) / max(power.sum(), 1e-20)
    # What a listener's ear catches in one go: the loudest tenth of a second.
    momentary = blocks(x, rate, 0.1, 0.02).max()
    # And on a laptop, whose speakers give up under about 200 Hz.
    small = signal.sosfilt(signal.butter(4, 200, "high", fs=rate, output="sos"), x, axis=0)
    # Peak in dB over the median of the averaged spectrum round it: a whine or
    # a hum in noise stands far out, a wash of noise nowhere.
    lifted = 10 * np.log10(np.maximum(power, 1e-20))
    round_it = signal.medfilt(lifted, 101) if len(lifted) > 101 else lifted
    audible = (f > 60) & (lifted > lifted.max() - 45)
    line = float((lifted - round_it)[audible].max()) if audible.any() else 0.0
    return {
        "name": Path(path).stem,
        "seconds": len(x) / rate,
        "channels": x.shape[1],
        "lufs": integrated(x, rate),
        "moment": float(momentary),
        "laptop": float(blocks(small, rate, 0.1, 0.02).max()),
        "rms": 20 * np.log10(max(np.sqrt(np.mean(x * x)), 1e-9)),
        "peak": true_peak(x),
        "start": float(abs(x[: max(1, rate // 4000)]).max()),
        "end": float(abs(x[-max(1, rate // 4000) :]).max()),
        "low": float(np.interp(0.1, share, f)),
        "mid": float(np.interp(0.5, share, f)),
        "high": float(np.interp(0.9, share, f)),
        "line": line,
        "bytes": Path(path).stat().st_size,
    }


def spectrogram(axis, path, top=None):
    x, rate = sf.read(path, always_2d=True)
    mono = x.mean(axis=1)
    n = 512 if len(mono) < 3 * rate else 2048
    if len(mono) < n:
        mono = np.concatenate([mono, np.zeros(n - len(mono))])
    f, t, power = signal.spectrogram(mono, rate, nperseg=n, noverlap=n * 3 // 4, window="hann")
    level = 10 * np.log10(np.maximum(power, 1e-14))
    axis.pcolormesh(t, f / 1000, level, vmin=level.max() - 75, vmax=level.max(), cmap="magma", shading="auto")
    axis.set_ylim(0, top or rate / 2000)
    axis.set_title(Path(path).stem, fontsize=9)
    axis.tick_params(labelsize=6)


def pictures(paths, folder, top=None):
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    Path(folder).mkdir(parents=True, exist_ok=True)
    made = []
    for sheet in range(0, len(paths), 12):
        some = paths[sheet : sheet + 12]
        rows = (len(some) + 3) // 4
        figure, axes = plt.subplots(rows, 4, figsize=(15, 2.9 * rows), squeeze=False)
        for axis in axes.flat[len(some) :]:
            axis.axis("off")
        for axis, path in zip(axes.flat, some):
            spectrogram(axis, path, top)
        figure.tight_layout()
        made.append(Path(folder) / f"spectrograms-{sheet // 12 + 1}.png")
        figure.savefig(made[-1], dpi=95)
        plt.close(figure)
    return made


def main():
    args = sys.argv[1:]
    folder = None
    if "--pictures" in args:
        at = args.index("--pictures")
        folder = args[at + 1]
        del args[at : at + 2]
    if not args:
        print(__doc__)
        return 2
    paths = []
    for arg in map(Path, args):
        paths += sorted(p for p in arg.iterdir() if p.suffix in (".mp3", ".wav")) if arg.is_dir() else [arg]
    print(
        f"{'':18s} {'secs':>6s} ch {'LUFS':>6s} {'0.1 s':>6s} {'laptop':>6s} {'RMS':>6s} {'peak':>5s}"
        f" {'start':>6s} {'end':>6s} {'10%':>6s} {'half':>6s} {'90% Hz':>6s} {'line':>5s} {'KiB':>7s}"
    )
    bad = []
    for path in paths:
        m = measure(path)
        faults = []
        if m["peak"] >= 1:
            faults.append("clips")
        if m["start"] > CLICK or m["end"] > CLICK:
            faults.append("clicks")
        print(
            "{name:18s} {seconds:6.2f} {channels:2d} {lufs:6.1f} {moment:6.1f} {laptop:6.1f} {rms:6.1f} {peak:5.2f}"
            " {start:6.3f} {end:6.3f} {low:6.0f} {mid:6.0f} {high:6.0f} {line:5.1f} {kib:7.1f}".format(
                kib=m["bytes"] / 1024, **m
            ),
            " ".join(faults),
        )
        if faults:
            bad.append(m["name"])
    if folder:
        for picture in pictures(paths, folder):
            print(picture)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
