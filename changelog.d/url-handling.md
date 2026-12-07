kind: URL handling in `Endpoint` and `persistant-migrate` made stricter
---
Fixed: from `persistant` 0.16.4 until this release `Endpoint`'s `Debug` output could show part of a password holding an unencoded `#` or `?`, and from `persistant-migrate` 0.8.3 until this release `describe_target` could print a password holding an unencoded `/` or `?` and could report a remote host as local, skipping the `--allow-remote` check (RUN: the functions' text and 0.21.3; READ, not run as whole releases: that the other releases carry the same text).
