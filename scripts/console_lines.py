"""The console port's **modem lines** — released, always.

**Why this module exists.** macOS's serial driver asserts **DTR and RTS when
the port is opened** — measured on this machine on 2026-11-11: opening
`/dev/cu.wchusbserial10` and reading the line state back gives
`dtr=on rts=on` before a single byte is written.

That is harmless while the adapter is only a console. It is **not** harmless
once the owner wires the **5 V relay** to the adapter's DTR line
(`docs/flashing/RECOVERY-PLAN.md`, "The automated option"): the relay's
contact is then across the power button, so an asserted DTR **is a held
power button** — and the factory's own "hold to power off" is ~15 s. A
console capture that runs for 240 s with DTR asserted would force the book
off in the middle of the capture, and a capture that runs while the panel is
being driven would cut the rail under it.

**⇒ every script that opens the console port releases the lines right after
the open**, and keeps them released. The console needs **TX and RX only** —
DTR and RTS are not part of its path, so releasing them changes nothing
about what the board sees.

The polarity is the owner's wiring: with the usual NPN transistor in front
of the coil, DTR asserted closes the contact, so DTR released = the button
is not pressed.

**The other thing this module owns** is **which port the console is on**. macOS
numbers the CH341A's device node by the order in which the adapters appeared,
so a remembered port number goes stale — and a stale port silently loses the
whole capture. Both console tools therefore *find* the port on every run
(`find_console_port`), and only the operator's explicit `--port` overrides it.
"""
from __future__ import annotations

import fcntl
import glob
import struct
import termios

# The lines this module manages. The console's data path does not use them.
MODEM_LINES = termios.TIOCM_DTR | termios.TIOCM_RTS


def find_console_port() -> str | None:
    """The console adapter's port, whatever number macOS gave it.

    The CH341A's device node is numbered by the order in which the adapters
    appeared — `/dev/cu.wchusbserial10` becomes `...110` after the next one
    is plugged in — so the port has to be **found** on every run, not
    remembered. The highest number is the most recently attached adapter.

    `None` when no adapter is there at all.
    """
    candidates = glob.glob("/dev/cu.wchusbserial*")
    if not candidates:
        return None

    def number(path: str) -> int:
        tail = path.rsplit("wchusbserial", 1)[-1]
        return int(tail) if tail.isdigit() else -1

    return max(candidates, key=number)


def release(fd: int) -> None:
    """Release DTR and RTS — the button must not be pressed."""
    fcntl.ioctl(fd, termios.TIOCMBIC, struct.pack("i", MODEM_LINES))


def status(fd: int) -> dict[str, bool]:
    """The lines' state, read out of the driver."""
    raw = fcntl.ioctl(fd, termios.TIOCMGET, struct.pack("i", 0))
    (bits,) = struct.unpack("i", raw[:4])
    return {
        "dtr": bool(bits & termios.TIOCM_DTR),
        "rts": bool(bits & termios.TIOCM_RTS),
    }
