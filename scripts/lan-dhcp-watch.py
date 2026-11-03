#!/usr/bin/env python3
"""Watch the LAN for the teXet joining, by parsing DHCP on the wire.

The book never appears on USB (macOS has no `rockusb` driver for the
Rockchip loader), so the LAN is the other way in. When the book associates
with the Wi-Fi it does a DHCP exchange, and that exchange is the moment the
address becomes visible. Capturing it is more reliable than guessing which
subnet the router handed out, and it works even when the book has no TCP
service open at all — which is the normal state of a locked Android device
without ADB-over-TCP enabled.

The script tails `tcpdump` in text mode and parses the BOOTP/DHCP fields
that matter: the offered address, the client's MAC and the hostname the
client asked for (Android sends the device model there, which is how the
reader identifies itself).

Usage:
    scripts/lan-dhcp-watch.py [--interface en0]

Requires root for tcpdump (or the caller must already be root).
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import time

# A DHCP OFFER/ACK line looks like:
#   17:42:03.123456 IP 192.168.1.57.41821 > 192.168.1.1.67: BOOTP
#     Request of 157 bytes from 4c:22:3d:aa:bb:cc (oui 00-16-6e)
# The offered address and the client MAC are what we need.
RE_BOOTP = re.compile(
    r"(?P<src>[\d.]+)\.(?P<sport>\d+) > (?P<dst>[\d.]+)\.(?P<dport>\d+): "
    r"(?P<kind>BOOTP|DHCP)"
)
RE_YIADDR = re.compile(r"^\s*(?P<yi>[\d.]+)\s*$")
RE_REQUEST = re.compile(
    r"Request of (?P<len>\d+) bytes from (?P<mac>(?:[0-9a-f]{2}:){5}[0-9a-f]{2})"
)
RE_HOSTNAME = re.compile(r"Hostname: (?P<host>\S+)")
RE_SERVER_ID = re.compile(r"Server-ID (?P<sid>[\d.]+)")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--interface", default="en0")
    ap.add_argument("--once", action="store_true", help="single pass, then exit")
    args = ap.parse_args()

    cmd = [
        "tcpdump", "-i", args.interface, "-n", "-e", "-l",
        "-A", "udp port 67 or udp port 68 or (arp and not ether host ff:ff:ff:ff:ff:ff)",
    ]
    print(f"[lan] {cmd}", flush=True)
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                            text=True, bufsize=1)

    seen: set[str] = set()
    try:
        while True:
            line = proc.stdout.readline() if proc.stdout else ""
            if not line:
                time.sleep(0.2)
                continue
            if "Request of" in line:
                m = RE_REQUEST.search(line)
                if m:
                    mac = m.group("mac")
                    key = f"req:{mac}"
                    if key not in seen:
                        seen.add(key)
                        print(f"[lan] DHCP REQUEST from {mac}", flush=True)
            elif "Hostname:" in line:
                m = RE_HOSTNAME.search(line)
                if m:
                    host = m.group("host")
                    key = f"host:{host}"
                    if key not in seen:
                        seen.add(key)
                        print(f"[lan] client hostname: {host}", flush=True)
            elif "BOOTP" in line or "DHCP" in line:
                m = RE_BOOTP.search(line)
                if m:
                    # The offered/assigned address appears as the next
                    # line's bare IP.
                    nxt = proc.stdout.readline() if proc.stdout else ""
                    ym = RE_YIADDR.search(nxt) or RE_SERVER_ID.search(nxt)
                    if ym:
                        addr = ym.group("yi") if "yi" in ym.groupdict() else ym.group("sid")
                        key = f"offer:{addr}"
                        if key not in seen:
                            seen.add(key)
                            print(f"[lan] DHCP server address: {addr}", flush=True)
                            print(f"[lan]   -> try: adb connect {addr}:5555", flush=True)
    except KeyboardInterrupt:
        pass
    finally:
        proc.terminate()
    return 0


if __name__ == "__main__":
    sys.exit(main())
