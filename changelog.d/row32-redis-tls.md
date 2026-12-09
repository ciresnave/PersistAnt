kind: `persistant-redis`: TLS fixed and tested, private CAs, durability measured
---
A `rediss://` connection no longer panics for want of a rustls crypto provider: the crate builds with `ring` and installs it
for the process if the program has installed none. New `RedisOptions::root_certificate` for a server whose certificate a
private CA signed. Verified on Redis 8 and Valkey 8: TLS with the right CA works and without it is refused
(`tests/tls.rs`); with `appendonly yes` acknowledged writes survive the server process being killed, and with no
persistence they are all lost (`tests/durability.rs`). A power cut is not tested.
