# adb-handshake — is the book's adbd alive?

A raw ADB handshake, below the adb client and below the adb server.

Both of those sit on top of the USB bulk endpoints: the server claims the
device, sends the connection packet, and only then does the device appear
as "connected". If adbd is not servicing its endpoint, the device never
appears — and from the host's side that is indistinguishable from "the
cable is wrong", "the port is wrong" or "the adb server is confused".

This tool asks the question directly: find the device, find its bulk
endpoints, send the ADB `CNXN` packet exactly as the protocol specifies,
and wait for the answer. An answer is a `CNXN` back; silence means adbd is
not there.

## Measured on the book (2026-11-04)

```text
found 0bb4:0c02    bus 3 device 1
bulk in=0x83 out=0x04
sent CNXN: -5 bytes written
the write did not complete — the device is not reading its endpoint
```

`0bb4:0c02` is the Rockchip ADB gadget, and the device **does** expose the
bulk endpoints — so it is in ADB mode and it is the *adbd* that is dead,
not the cable, not the port and not the host's stack. The write times out
after five seconds.

That is the measurement that makes "power-cycle the book" the right next
step rather than "try a different cable": the failure is inside the
device, and the only thing that restarts the device's userspace is a
power cycle.

## Building and running

Needs libusb:

```text
clang -o adb-handshake adb-handshake.c -I/opt/homebrew/include/libusb-1.0 \
      -L/opt/homebrew/lib -lusb-1.0
DYLD_LIBRARY_PATH=/opt/homebrew/lib ./adb-handshake 0x0bb4 0x0c02
```

The vendor and product default to the book's (`0x0bb4` / `0x0c02`).
