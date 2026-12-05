kind: `registry::OpenOptions::with_tls`: a TLS policy for `open_named_with`
---
`OpenOptions::with_tls(TlsPolicy)` (with `registry-postgres` or `registry-mysql`) secures every server connection a
registry open makes and overrides the URL's `sslmode`, so a program can require `VerifyFull` whatever URL it was
configured with. Any other backend refuses it (`OpenError::TlsUnsupported`) before touching anything. Tested against
loopback servers that offer no TLS, each with the same URL opened without the policy as the control
(`tests/registry_tls.rs`).
