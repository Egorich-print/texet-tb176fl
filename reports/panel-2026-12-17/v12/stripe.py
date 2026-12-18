"""Offline retained-stripe comparison: run without arguments or with --self-test.

Period errors are sensitivity bounds, not confidence intervals: the maximum
change over left/right halves and 17/33-column filters, with a 0.5 px floor.
Null variants mean the peak rule found no period; landmark error is not included.
"""

import argparse
import json
from math import cos, tau
from pathlib import Path
from statistics import StatisticsError, correlation, pstdev
import sys

sys.dont_write_bytecode = True
from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "panel-2026-12-16" / "optical"))
from pair import H, W, rectify

# The full-frame landmarks are BR BL TL TR, already in the rotated plane.
# Subtract the crop origin only; the inputs have already been rotated/cropped.
CORNERS = tuple((x - 570, y - 226) for x, y in
                ((640, 242), (1219, 238), (1253, 1065), (581, 1065)))
CORNERS = tuple(value for point in CORNERS for value in point)
BANDS = ((80, 240), (240, 400), (400, 560), (560, 720))
X0, X1 = 30, W - 30
MAX_LAG = 80


def pearson(a, b):
    try:
        return correlation(a, b)
    except StatisticsError:  # Constant profile (no signal).
        return None


def profile(columns, radius):
    width = 2 * radius + 1
    return [columns[x] - sum(columns[x-radius:x+radius+1]) / width
            for x in range(X0, X1)]


def autocorrelation(p):
    return [pearson(p, p)] + [pearson(p[:-k], p[k:]) for k in range(1, MAX_LAG + 1)]


def period(acf):
    # First substantial positive crest after a negative lobe, not the tallest
    # crest (which may be a multiple). Quadratic interpolation around the crest.
    if None in acf:
        return None, None
    low = next((k for k in range(1, MAX_LAG) if acf[k] < 0), MAX_LAG)
    peaks = [k for k in range(max(3, low + 1), MAX_LAG)
             if acf[k-1] < acf[k] > acf[k+1]]
    cutoff = max(0.15, max((acf[k] for k in peaks), default=0) / 2)
    for k in peaks:
        a, b, c = acf[k-1:k+2]
        if b >= cutoff:
            return k + (a - c) / (2 * (a - 2*b + c)), b
    return None, None


def measure(raster, band):
    y0, y1 = band
    cols = [sum(col) / (y1 - y0) for col in
            zip(*(raster[y*W:(y+1)*W] for y in range(y0, y1)))]
    p = profile(cols, 12)
    acf = autocorrelation(p)
    pitch, peak = period(acf)
    mid = len(p) // 2
    checks = {name: period(autocorrelation(q))[0] for name, q in
              (("left", p[:mid]), ("right", p[mid:]),
               ("box17", profile(cols, 8)), ("box33", profile(cols, 16)))}
    error = None if pitch is None else max(
        [0.5] + [abs(q - pitch) for q in checks.values() if q is not None])
    return p, acf, dict(rms_gray=pstdev(p), acf_peak=peak, period_panel_px=pitch,
                        sensitivity_panel_px=error, variants_panel_px=checks)


def compare(a, b, band):
    pa, acfa, ma = measure(a, band)
    pb, acfb, mb = measure(b, band)
    return dict(y_panel=list(band), v11=ma, v12=mb,
                profile_r_zero_lag=pearson(pa, pb),
                acf_shape_r=pearson(acfa[1:], acfb[1:])
                if None not in acfa + acfb else None)


def load(path):
    with Image.open(path) as im:
        if im.size != (700, 848):
            raise ValueError(f"{path}: expected an already cropped 700×848 image")
        return rectify(im, CORNERS)


def self_test():
    # Camera grid is wider than the panel; pitch is known in panel coordinates.
    # Rectification and the same band pipeline must recover pitch despite that scale.
    pitch = 29.5
    corners = (30, 24, 670, 24, 670, 824, 30, 824)

    def grid(phase, level, gain):
        row = bytes(round(level + x / 35 + gain * cos(
            tau * (x + .5 - 30) * W / (640 * pitch) + phase)) for x in range(700))
        return rectify(Image.frombytes("L", (700, 848), row * 848), corners)

    a, b = grid(0, 100, 46), grid(0, 130, 23)
    shifted = grid(tau / 4, 130, 23)
    for band in BANDS:
        same = compare(a, b, band)
        different = compare(a, shifted, band)
        for measured in (same["v11"], same["v12"], different["v12"]):
            assert abs(measured["period_panel_px"] - pitch) < 0.15, measured
            assert measured["acf_peak"] > 0.98, measured
        assert same["profile_r_zero_lag"] > 0.99, same
        assert abs(different["profile_r_zero_lag"]) < 0.03, different
    assert period(autocorrelation([0] * (X1 - X0))) == (None, None)
    print("Self-test OK: 29.5 panel px; aligned r > 0.99; quarter-period shift |r| < 0.03")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    if parser.parse_args().self_test:
        self_test()
        return
    try:
        a, b = (load(HERE.parent / v / "live" / "retained.png") for v in ("v11", "v12"))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    print(json.dumps(dict(rectified_size=[W, H], corners_tl_tr_br_bl=CORNERS,
                          x_panel=[X0, X1], results=[compare(a, b, band) for band in BANDS]),
                     indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
