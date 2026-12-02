# ADR-0020: Network is offline-first; HTTPS is terminated by the companion

## Status

Proposed (2026-12-02). It waits for the owner's D-12.

## Context

There is no TCP/IP stack and no Wi-Fi driver. The Wi-Fi part is an
RTL8188EUS on USB, with a vendor firmware blob and a bare-metal USB host
stack still to write. The device is a Cortex-A8 with 256 MiB; a TLS stack and
a browser are not on its critical path. The companion already runs on a host
and can render pages, proxy content and hold credentials.

## Decision

1. The reader works fully offline. Books arrive on the SD card; that is the
   primary side-load.
2. The first network transport is **USB bulk to the companion**: a small
   framed protocol for books, logs, state export and remote-rendered pages.
   It is cheaper than Wi-Fi and does not need a blob.
3. LAN HTTP (OPDS, a local Calibre-style catalog) is the second step, only
   after the USB path works. The device does not listen on any port by
   default.
4. HTTPS is terminated by the companion: the device asks for a URL or a
   resource, the companion fetches it over TLS and returns bytes or tiles.
   There is no on-device TLS until a separate ADR proves the cost.
5. Wi-Fi remains optional and is gated on the owner's D-12 and on the
   firmware blob's licence. It never blocks the reader.
6. Wi-Fi credentials and tokens are not logged and are stored outside the
   repository.

## Consequences

Positive: a smaller attack surface; no TLS maintenance on the device; the
companion can carry the expensive protocol work; the reader stays useful
without a network.

Cost: online content depends on a host; the USB protocol is another thing to
maintain; the companion becomes part of the product's trust boundary; OPDS
over plain HTTP is LAN-only.

## Links

* `research/browser/BROWSER-FEASIBILITY.md`
* `crates/network-core/src/lib.rs`, `crates/remote-render/src/lib.rs`
* `docs/PRODUCT-ROADMAP.md` Phase 7
