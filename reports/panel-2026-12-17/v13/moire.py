"""Offline moiré check on decoded PNG pixels (not sensor RAW).

Run without arguments for JSON, or with --self-test. Crop/180° rotation are
exact pixel permutations; no rectification, angle fitting, or resampling.
"""

import argparse
from functools import lru_cache
import json
from math import cos, sin, sqrt, sumprod, tau
from pathlib import Path
from statistics import mean, median
import sys

from PIL import Image

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE.parent / "v12"))
from stripe import BANDS, CORNERS as V12_CORNERS, H, W

FILES = ("v9/live/home.png", "v10/live/reset.png", "v10/live/a.png", "v10/live/b.png",
         *(f"v{i}/live/retained.png" for i in (11, 12, 13)))
# v12's cropped landmarks are in the full frames' orientation (BR BL TL TR).
# The retained PNGs narrow toward the bottom, not the top. Bring full PNGs and
# landmarks to the retained orientation; the corners are pixel edges.
CROP = (570, 226, 1270, 1074)
CW, CH = CROP[2] - CROP[0], CROP[3] - CROP[1]
OLD = tuple(zip(V12_CORNERS[::2], V12_CORNERS[1::2]))
CORNERS = tuple((CW - x, CH - y) for x, y in (OLD[2], OLD[3], OLD[0], OLD[1]))
ZONES = ((45, 205), (220, 380), (395, 555))  # disjoint panel-x ROIs
FREQ = tuple(i / 2000 for i in range(46, 91))
PERIOD_RANGE = 23, 38  # PNG px; isolate the ~27-panel-px component, not all texture
MAX_SPLIT = .005


def geometry(corners):
    # Same unit-square homography as optical/pair.py (used by v12/stripe.py).
    (x, y), (r, s), (t, u), (v, w) = corners
    dx, dy = x-r+t-v, y-s+u-w
    det = (r-t)*(w-u) - (v-t)*(s-u)
    g = (dx*(w-u) - dy*(v-t)) / det / W
    h = (dy*(r-t) - dx*(s-u)) / det / H
    a, b = (r-x)/W + g*r, (v-x)/H + h*v
    d, e = (s-y)/W + g*s, (w-y)/H + h*w

    def to_png(X, Y):
        den = 1 + g*X + h*Y
        return (a*X + b*Y + x)/den, (d*X + e*Y + y)/den

    def panel_x(m, n):
        # Invert the two linear equations for (X,Y) at PNG coordinates (m,n).
        A, B, D, E = a-m*g, b-m*h, d-n*g, e-n*h
        return ((m-x)*E - B*(n-y)) / (A*E - B*D)

    return to_png, panel_x


def load(name):
    with Image.open(HERE.parent / name) as im:
        if name.startswith(("v9/", "v10/")) and im.size == (1920, 1080):
            im = im.crop(CROP).transpose(Image.Transpose.ROTATE_180)
        elif not name.endswith("retained.png") or im.size != (CW, CH):
            raise ValueError(f"{name}: unexpected size {im.size}")
        return im.convert("L")


@lru_cache(maxsize=256)
def basis(n):
    x = [i - (n-1)/2 for i in range(n)]
    window = [(1 + cos(tau*t/n))/2 for t in x]
    waves = [([w*cos(tau*f*t) for w, t in zip(window, x)],
              [w*sin(tau*f*t) for w, t in zip(window, x)]) for f in FREQ]
    return x, window, sum(window), sumprod(x, x), waves


def spectrum(row):
    x, w, wsum, x2sum, waves = basis(len(row))
    center, slope = mean(row), sumprod(row, x)/x2sum
    residual = [p - center - slope*t for p, t in zip(row, x)]
    variance = sumprod(w, [p*p for p in residual])/wsum
    power = [2*(sumprod(residual, c)**2 + sumprod(residual, s)**2)/wsum**2
             for c, s in waves]
    return power, variance


def peak(spectra):
    p = [mean(values) for values in zip(*spectra)]
    peaks = []
    for k in range(1, len(p)-1):
        a, b, c = p[k-1:k+2]
        if a < b > c:
            f = FREQ[k] + (a-c)/(2*(a-2*b+c))/2000
            if PERIOD_RANGE[0] <= 1/f <= PERIOD_RANGE[1]:
                peaks.append((f, b))
    return max(peaks, key=lambda x: x[1], default=(None, 0))


def measure(im, corners):
    project, panel_x = geometry(corners)
    pixels = im.tobytes()
    results = []
    for yl, yh in BANDS:
        y = (yl + yh) / 2
        for xl, xh in ZONES:
            powers, variances, scales = [], [], []
            for offset in range(-35, 36, 10):
                x0, y0 = project(xl, y+offset)
                x1, y1 = project(xh, y+offset)
                j = int((y0+y1)/2)
                lo, hi = round(x0), round(x1)
                if not (0 <= lo < hi <= im.width and 0 <= j < im.height):
                    raise ValueError("ROI outside PNG")
                power, var = spectrum(pixels[j*im.width+lo:j*im.width+hi])
                powers.append(power)
                variances.append(var)
                scales.append((panel_x(hi, j+.5)-panel_x(lo, j+.5))/(hi-lo))
            f, power = peak(powers)
            f0, f1 = (peak(powers[i:i+4])[0] for i in (0, 4))
            q = mean(scales)
            rms = sqrt(power)
            fraction = power/mean(variances) if any(variances) else 0
            # Descriptive screening, not a significance test. Split-y spread is
            # sensitivity to local drift/competing peaks, not a confidence interval.
            spread = abs(f0-f1) if f0 is not None and f1 is not None else None
            good = (f is not None and rms >= 2 and fraction >= .14 and
                    spread is not None and spread <= MAX_SPLIT)
            results.append(dict(y_panel=y, x_panel=[xl, xh], panel_px_per_png_x=q,
                                frequency_png_x=f, period_png_x=1/f if f else None,
                                period_panel_x=q/f if f else None, band_rms_luma=rms,
                                power_fraction=fraction, split_y_delta_f=spread, good=good,
                                alias_frequency_png_x=[alias(k*q) for k in (1, 2, 3)]))
    return results


def alias(f):
    return abs(f-round(f))


def compare(zones):
    # One equal-weight sample per y band (median of accepted independent x zones).
    # Fit a per-frame period on other bands only; predict the entire held-out band.
    data = []
    for yl, yh in BANDS:
        y = (yl + yh)/2
        zs = [z for z in zones if z["y_panel"] == y and z["good"]]
        frequencies = [z["frequency_png_x"] for z in zs]
        if len(zs) >= 2 and max(frequencies)-min(frequencies) <= MAX_SPLIT:
            data.append((y, median(z["panel_px_per_png_x"] for z in zs), median(frequencies)))
    result = {"bands_y_q_frequency": data}
    if len(data) < 2:
        return result
    obs = [f for _, _, f in data]
    predictions = {"fixed_png": [], "fixed_panel": []}
    for i, (_, q, _) in enumerate(data):
        train = data[:i] + data[i+1:]
        predictions["fixed_png"].append(mean(f for _, _, f in train))
        predictions["fixed_panel"].append(q*mean(f/s for _, s, f in train))
    for k in (1, 2, 3):
        predictions[f"alias_harmonic_{k}"] = [alias(k*q) for _, q, _ in data]
    result["predictions_frequency_png_x"] = predictions
    result["mae_frequency_png_x"] = {key: mean(abs(a-b) for a, b in zip(obs, pred))
                                     for key, pred in predictions.items()}
    return result


def self_test():
    # For this horizontal-edged trapezoid X can be computed without geometry():
    # each camera row spans a linear interpolation of the two edge widths.
    corners = ((25, 16), (654, 16), (647, 836), (29, 836))
    project, panel_x = geometry(corners)
    for X, Y, target in zip((0, W, W, 0), (0, 0, H, H), corners):
        u, v = project(X, Y)
        assert abs(u-target[0]) + abs(v-target[1]) < 1e-8
        assert abs(panel_x(u, v)-X) < 1e-8
    for name in ("fixed_png", "fixed_panel", "alias_harmonic_1", "blank"):
        def phase(x, y):
            if name == "fixed_png":
                return x/29
            if name == "blank":
                return 0
            t = (y-16)/820
            X = (x-25-4*t)*W/(629-11*t)
            return X/27 if name == "fixed_panel" else X

        raw = bytes(round(100 + x/36 + y/60 + 28*cos(tau*phase(x+.5, y+.5)))
                    for y in range(CH) for x in range(CW))
        zones = measure(Image.frombytes("L", (CW, CH), raw), corners)
        if name == "blank":
            assert not any(z["good"] for z in zones)
            continue
        assert all(z["good"] for z in zones), zones
        errors = compare(zones)["mae_frequency_png_x"]
        assert min(errors, key=errors.get) == name and errors[name] < .0006, errors
        print(f"Self-test {name}: MAE {errors[name]:.6f} cycles/PNG px")
    print("Self-test blank: no accepted stripe")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    if parser.parse_args().self_test:
        self_test()
        return
    # ponytail: 1D alias against the decoded PNG lattice, 1..3 horizontal panel
    # harmonics. No 2D lattice/CFA, ISP rescaling, lens distortion, or unknown
    # optical pitch. Folded local frequencies are geometry predictions, not a
    # whole-image optical simulation; failing these variants does not rule out moiré.
    result = {"landmarks_in_retained_orientation": CORNERS, "frames": {}}
    for name in FILES:
        zones = measure(load(name), CORNERS)
        result["frames"][name] = dict(zones=zones, **compare(zones))
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
