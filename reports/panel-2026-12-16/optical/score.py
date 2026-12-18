"""Score pre-aligned 600x800 PGM frames offline; no hardware verdict."""

import argparse
import json
import math
from pathlib import Path
import re


WIDTH, HEIGHT = 600, 800
GAP = rb"(?:\s|#[^\r\n]*[\r\n])+"
HEADER = re.compile(rb"P5" + GAP + rb"([0-9]+)" + GAP + rb"([0-9]+)" + GAP + rb"([0-9]+)\s")


def read_pgm(path):
    data = path.read_bytes()
    header = HEADER.match(data)
    if not header or header.groups() != (b"600", b"800", b"255"):
        raise ValueError(f"{path}: expected P5 600x800 with maxval 255")
    start = header.end()
    size = WIDTH * HEIGHT
    # Accept a CRLF delimiter without swallowing a whitespace-valued first pixel.
    if len(data) - start == size + 1 and data[start - 1:start + 1] == b"\r\n":
        start += 1
    if len(data) - start != size:
        raise ValueError(f"{path}: expected {size} raster bytes, got {len(data) - start}")
    return data[start:]


def detrend(pixels, width, height):
    """Yield (pixel - row mean - column mean + grand mean) * pixel count."""
    rows = [pixels[i:i + width] for i in range(0, len(pixels), width)]
    row_sums = list(map(sum, rows))
    total = sum(row_sums)
    col_terms = [total - width * sum(col) for col in zip(*rows)]
    count = width * height
    # Integer arithmetic keeps flat and pure-band residuals exactly zero.
    for row, row_sum in zip(rows, row_sums):
        for pixel, col_term in zip(row, col_terms):
            yield count * pixel - height * row_sum + col_term


def score(reset, test, reference, width, height):
    """Compare detrended test-reset against the detrended white-high reference."""
    delta = [after - before for before, after in zip(reset, test)]
    dot = delta_sq = ref_sq = 0
    for d, r in zip(detrend(delta, width, height), detrend(reference, width, height)):
        dot += d * r
        delta_sq += d * d
        ref_sq += r * r
    if not ref_sq:
        raise ValueError("reference has no structure after row/column detrending")
    count = width * height
    gain = dot / ref_sq
    correlation = dot / math.sqrt(delta_sq * ref_sq) if delta_sq else None
    if correlation is not None:
        correlation = max(-1.0, min(1.0, correlation))
    return {
        "correlation": correlation,
        "correlation_sign": (dot > 0) - (dot < 0) if delta_sq else None,
        "signed_gain": gain,
        "signed_amplitude_gray": gain * math.sqrt(ref_sq / count) / count,
        "residual_rms_gray": math.sqrt(delta_sq / count) / count,
    }


def self_test():
    width, height = 8, 6
    count = width * height
    pattern = [0] * count
    for x, y, value in ((1, 1, 80), (2, 1, -80), (1, 2, -80), (2, 2, 80)):
        pattern[y * width + x] = value
    reference = [128 + value for value in pattern]
    reset = [70 + (i * 13) % 19 for i in range(count)]
    bands = [3 * (i // width) - 2 * (i % width) for i in range(count)]
    aligned = [value // 2 for value in pattern]
    shifted = [0, 0, 0] + aligned[:-3]  # No wrap: the pattern occupies columns 1–2.
    rms = 40 * math.sqrt(4 / count)
    for name, signal, nuisance, corr, gain, amplitude, residual in (
        ("aligned", aligned, bands, 1, 0.5, rms, rms),
        ("inverted", [-x for x in aligned], bands, -1, -0.5, -rms, rms),
        ("blank", [0] * count, [0] * count, None, 0, 0, 0),
        ("bands", [0] * count, bands, None, 0, 0, 0),
        ("shifted", shifted, bands, 0, 0, 0, rms),
    ):
        test = [base + 25 + s + b for base, s, b in zip(reset, signal, nuisance)]
        result = score(reset, test, reference, width, height)
        sign = None if corr is None else (corr > 0) - (corr < 0)
        expected = (corr, sign, gain, amplitude, residual)
        for (key, actual), want in zip(result.items(), expected):
            if actual != want and (actual is None or want is None or
                                   not math.isclose(actual, want, abs_tol=1e-12)):
                raise AssertionError(f"{name}: {key} expected {want!r}, got {actual!r}")
        print(f"self-test: {name} OK")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reset", type=Path, nargs="?", help="baseline PGM")
    parser.add_argument("test", type=Path, nargs="?", help="test PGM")
    parser.add_argument("reference", type=Path, nargs="?", help="expected PGM")
    parser.add_argument("--self-test", action="store_true", help="check synthetic arrays")
    args = parser.parse_args()
    paths = (args.reset, args.test, args.reference)
    if args.self_test:
        if any(paths):
            parser.error("--self-test does not take PGM paths")
        self_test()
        return
    if not all(paths):
        parser.error("supply RESET TEST REFERENCE or --self-test")
    try:
        reset, test, reference = map(read_pgm, paths)
        print(json.dumps(score(reset, test, reference, WIDTH, HEIGHT)))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
