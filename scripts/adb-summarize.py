#!/usr/bin/env python3
"""Summarise a captured teXet snapshot into the facts the project cares about.

Input : research/device/adb/   (written by scripts/adb-snapshot.py)
Output: research/device/adb/SUMMARY.md

Read-only analysis of already-captured text — it talks to nothing.
"""
import os
import re
import sys

ADB = (sys.argv[1] if len(sys.argv) > 1 and sys.argv[1]
       else "/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/research/device/adb")
OUT = os.path.join(ADB, "SUMMARY.md")


def read(name):
    path = os.path.join(ADB, name)
    if not os.path.exists(path):
        return None
    return open(path, errors="replace").read()


def grep(text, pattern, limit=20, flags=re.I):
    if not text:
        return []
    return [m.group(0).strip() for m in
            re.finditer(pattern, text, flags)][:limit]


def main():
    lines = ["# teXet TB-176FL — captured snapshot", ""]

    cmdline = read("cmdline.txt")
    if cmdline:
        lines += ["## kernel command line", "```", cmdline.strip()[:600], "```", ""]

    cpu = read("cpuinfo.txt")
    if cpu:
        lines += ["## CPU"]
        for pat in (r"^processor\s*:.*", r"^model name.*", r"^Hardware.*",
                    r"^Revision.*", r"^Serial.*", r"^BogoMIPS.*"):
            lines += [f"- {g}" for g in grep(cpu, pat, 4, re.M)]
        lines.append("")

    mem = read("meminfo.txt")
    if mem:
        lines += ["## memory"]
        for g in grep(mem, r"^(MemTotal|MemFree|MemAvailable|SwapTotal|Cached)\s*:.*", 8, re.M):
            lines.append(f"- {g}")
        lines.append("")

    mtd = read("mtd.txt")
    if mtd:
        lines += ["## MTD partitions", "```", mtd.strip()[:2000], "```", ""]

    parts = read("partitions.txt")
    if parts:
        lines += ["## block partitions", "```", parts.strip()[:1500], "```", ""]

    iomem = read("iomem.txt")
    if iomem:
        lines += ["## /proc/iomem — RK29xx blocks"]
        for g in grep(iomem, r"^[0-9a-f]{8}-[0-9a-f]{8}\s+\S+", 60, re.M):
            lines.append(f"- {g}")
        lines.append("")

    status = read("self_status.txt")
    if status:
        lines += ["## shell identity"]
        for g in grep(status, r"^(Name|Uid|Gid|Groups|CapEff|CapPrm).*", 8, re.M):
            lines.append(f"- {g}")
        lines.append("")

    dmesg = read("dmesg.txt")
    if dmesg:
        lines += ["## dmesg — E-Ink / display / storage"]
        for g in grep(dmesg, r".*(ebc|epd|eink|panel|waveform|lcdc|framebuffer|fb0|mtd|nand|pl330|galcore|vpu).*", 40):
            lines.append(f"- {g[:160]}")
        lines.append("")

    dev = read("ls_dev.txt")
    if dev:
        lines += ["## /dev — display and storage"]
        for g in grep(dev, r".*(ebc|graphics|fb|ttyS|vcc|input|touch).*", 30):
            lines.append(f"- {g[:160]}")
        lines.append("")

    props = read("getprop.txt")
    if props:
        lines += ["## properties"]
        for g in grep(props, r"\[(ro\.(product|board|build|hardware|platform)|ro\.service)\]", 30):
            lines.append(f"- {g[:160]}")
        lines.append("")

    hits = read("waveform-hits.txt")
    if hits:
        lines += ["## E-Ink waveform container found in flash", "```", hits.strip(), "```", ""]

    text = "\n".join(lines) + "\n"
    with open(OUT, "w") as fh:
        fh.write(text)
    print(f"summary -> {OUT} ({len(text)} bytes)")


if __name__ == "__main__":
    main()
