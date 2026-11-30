# Security Policy

## Supported code

This is a research and engineering repository, not a signed production firmware
release. There are currently no supported release branches or guaranteed
security-update windows. Fixes are developed on `main`; users must review and
test changes for their own hardware.

## Reporting a vulnerability

Use the repository's **Security → Advisories → Report a vulnerability** flow
(GitHub private vulnerability reporting is enabled). Include the affected
component/commit, impact and a host or emulator reproduction where possible.
Do not attach secrets, personal data, proprietary originals or unredacted device
dumps.

For a non-sensitive defect, use a normal GitHub issue with reproduction steps,
expected/actual behaviour and the affected commit.

Never publish credentials, private keys, authentication cookies, personal
backups or proprietary firmware to demonstrate a problem. If a credential was
committed, rotate it immediately; deleting the file does not revoke it or erase
Git history.

## Hardware safety

A vulnerability report must not require a maintainer to execute an unknown
image, erase storage, change panel voltages or write a device. Provide host or
emulator reproduction where possible. Any physical test needs the safety and
recovery process in `PORTING.md` and separate explicit agreement.

## Design expectations

* Parsers and protocols must retain explicit input, allocation and nesting
  limits.
* Firmware must not inherit host/TLS trust settings or diagnostic listeners by
  default.
* Hardware access stays behind platform/driver boundaries; safety checks are
  not disabled to obtain a successful boot log.
* Third-party vulnerabilities should include the dependency/version and the
  relevant entry in `docs/THIRD-PARTY-LICENSES.md`.
