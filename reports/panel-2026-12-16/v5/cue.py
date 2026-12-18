"""Photograph v5 panel cues; the capture file is produced externally."""
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "scripts"))
from capture_lines import read_capture, render_capture

EXPECTED = ("reset", "pair-a", "pair-b")
PREFIX = "panel: residue: PHOTO "


def cues(path):
    lines, cut = read_capture(path)
    complete = lines[:-1] if cut else lines
    return [line.split(PREFIX, 1)[1].split()[0]
            for _, line in complete if PREFIX in line]


def self_test():
    with tempfile.TemporaryDirectory() as temp:
        capture = Path(temp) / "synthetic.log"
        events = [(1.0, "test: before"),
                  *((float(i + 2), f"{PREFIX}{name} — synthetic")
                    for i, name in enumerate(EXPECTED))]
        # Short chunks force every PHOTO cue across multiple capture records.
        capture.write_text(render_capture(events, chunk_size=13), encoding="utf-8")
        raw = capture.read_text(encoding="utf-8")
        assert PREFIX not in raw
        assert cues(capture) == list(EXPECTED)
        # An incomplete final cue must not be accepted as a completed event.
        with capture.open("a", encoding="utf-8") as f:
            f.write("[    9.000s] 70 61 6e 65 6c 3a 20 72 65 73 69 64 75 65 3a 20 50 48 4f |panel: residue: PHO|\n")
        assert cues(capture) == list(EXPECTED)
    print("self-test: PASS (chunked capture, cut tail ignored, order reset → pair-a → pair-b)")


def snap(out, name):
    subprocess.run([
        "ffmpeg", "-nostdin", "-loglevel", "error", "-f", "avfoundation",
        "-framerate", "30", "-video_size", "1920x1080",
        "-i", "Full HD webcam:none", "-ss", "2", "-frames:v", "1",
        str(out / (name + ".png")),
    ], timeout=9, check=True)


def watch(out):
    capture = out / "capture.log"
    seen = []
    deadline = time.monotonic() + 240
    while time.monotonic() < deadline:
        if capture.is_file():
            for name in cues(capture):
                if name in seen:
                    continue
                if len(seen) == len(EXPECTED) or name != EXPECTED[len(seen)]:
                    raise SystemExit(f"unexpected PHOTO cue: {name}")
                print(f"PHOTO {name}", flush=True)
                snap(out, name)
                seen.append(name)
                if len(seen) == len(EXPECTED):
                    return
        time.sleep(0.1)
    raise SystemExit(f"missing PHOTO cues; received {seen}")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    elif len(sys.argv) == 2:
        output = Path(sys.argv[1])
        output.mkdir()
        watch(output)
    else:
        raise SystemExit(f"usage: {Path(sys.argv[0]).name} --self-test | NEW_OUTPUT_DIR")
