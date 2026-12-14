"""Compare the generated microphone input and decoded mono PCM from -Network.

Requires numpy, scipy and pystoi. Only analyzes the local test fixture.
"""
from pathlib import Path
import numpy as np
from scipy.signal import correlate, resample_poly
from pystoi import stoi


def read(path):
    return resample_poly(np.fromfile(path, dtype="<i2").astype(float) / 32768, 1, 3)


def reject_isolated_lags(delays):
    """Reject a lone correlation peak, never remove the audio it describes."""
    lags = np.asarray(delays, dtype=float)
    filtered = lags.copy()
    for i, lag in enumerate(lags):
        # Two adjacent estimates must agree within 30 ms. At a boundary
        # use both neighbours on the available side. A sustained delay
        # change has support on at least one side and remains measurable.
        if i == 0:
            a, b = lags[1:3]
        elif i + 1 == len(lags):
            a, b = lags[-3:-1]
        else:
            a, b = lags[i-1], lags[i+1]
        if abs(a - b) <= 30 * 16 and min(abs(lag - a), abs(lag - b)) > 100 * 16:
            filtered[i] = np.nan
    return filtered


def score(path, original):
    # Match each 250 ms tile independently; NetEq may lengthen or shorten
    # playout. Never discard low-quality tiles from the intelligibility score.
    x = read(original)[:12 * 16000]
    y = read(path)
    assert len(x) == 12 * 16000 and len(y) >= len(x) + 16000
    step = 4000
    delays = []
    for pos in range(0, len(x), step):
        tile = x[pos:pos+step]
        region = y[pos:pos+step+16000]
        energy = np.cumsum(np.r_[0, region**2])
        norm = np.sqrt(np.maximum(energy[step:]-energy[:-step], 0) * (tile @ tile))
        coeff = correlate(region, tile, mode="valid", method="fft") / np.maximum(norm, 1e-7)
        lag = np.argmax(coeff)
        delays.append(lag if coeff[lag] >= .28 and np.std(tile) > .003 else np.nan)
    # In a padded recording a short similar vowel can align the final
    # tile with trailing silence. Interpolate its lag, not its samples.
    delays = reject_isolated_lags(delays)
    reliable = np.flatnonzero(np.isfinite(delays))
    if len(reliable) < 24:
        raise ValueError("too few reliable matches; inspect the test fixture and receiver")
    offsets = np.interp(np.arange(len(delays)), reliable, delays[reliable]).round().astype(int)
    matched = np.concatenate([y[i*step+d:(i+1)*step+d] for i, d in enumerate(offsets)])
    fixed = int(np.median(offsets))
    # Look for extended attenuation during active speech, not natural pauses.
    def power(s):
        return (s.reshape(-1, 160)**2).mean(axis=1)
    active = power(x) > 10**(-34/10)
    missing = active & (power(matched) < power(x) * .003)
    bounds = np.diff(np.r_[0, missing.astype(int), 0])
    longest = np.max(np.where(bounds == -1)[0]-np.where(bounds == 1)[0], initial=0)
    print(f"{path.stem} delay50={fixed/16:.0f}ms delay95={np.percentile(offsets,95)/16:.0f}ms "
          f"STOI={stoi(x,y[fixed:fixed+len(x)],16000):.3f} aligned_STOI={stoi(x,matched,16000):.3f} "
          f"matches={len(reliable)}/48 low={10*missing.sum()}ms longest={longest*10}ms")


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("received", nargs="*", type=Path, default=[Path("target/net-received.pcm")])
    for path in parser.parse_args().received:
        source = path.with_name(path.stem + "-source.pcm")
        score(path, source if source.is_file() else path.with_name("net-speech.pcm"))
