# Network Stack Recommendation

## Recommendation
Use **smoltcp 0.14.0** (0BSD) as the no_std TCP/IP stack, fronted by **smoltcp-nal 0.7.0** (MIT) for `embedded-nal` integration, over a custom SDIO/Ethernet device driver. No TLS in v1; add mbedTLS (Apache 2.0) later for optional encryption.

## Verified facts (crates.io)
- smoltcp 0.14.0, license 0BSD, MSRV 1.91, 42K SLoC, 371 KiB. `#![cfg_attr(not(any(test, feature="std")), no_std)]`; works without heap (alloc optional). Protocols: IPv4/IPv6, TCP, UDP, ICMP, DHCPv4, DNS. Mediums: Ethernet/IP/IEEE802.15.4. Requires `alloc` for higher layers; core wire layer no alloc.
- smoltcp-nal 0.7.0, license MIT, embedded-nal implementation with internal DHCP.

## Rejected
- pnet/etherparse: parsing crates, not a stack; useful for packet inspection only. etherparse allows no_std-ish parsing but no state machine.
- embedded-ip: not a maintained full stack; higher overhead integration.
- rustls (no_std): needs a crypto provider (ring/aws-lc) with heavy C/Rust deps and RNG; infeasible for bring-up; defer.

## Footprint
- smoltcp base ~ a few hundred KB flash; RAM dominated by interface + socket buffers (~4-16 KB for our sockets). Fine for 512MB-1GB.

## Driver model
- Implement `smoltcp::phy::Device` (receive/transmit token) for the Wi-Fi/SDIO link. Poll in main loop; use `Interface` polling. Single-core Cortex-A, cooperative; no RTOS needed initially.
