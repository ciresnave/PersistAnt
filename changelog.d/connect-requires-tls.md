kind: **BREAKING**, security: a connection string that names no TLS mode now requires TLS
---
**Security.** In `persistant-sqlx` 0.4.23 through 0.18.40, `connect` and `connect_secret` applied no TLS policy, and so
did the `persistant` registry (`open_named`) from 0.9.10 through 0.18.40 and `persistant-migrate`. This was checked by
running 0.9.10 and 0.18.40 against servers with TLS off; the others by reading the source. A connection string with no
`sslmode` got sqlx's default (`prefer`), and `prefer` falls back to plain text, so against a server that offered no TLS
the connection was made unencrypted without an error. Queries and data travelled in clear, and so did the password
where the server asked for it in clear. `connect_with` was not affected.

Now such a connection string gets `Require`: encrypted, or an error. **`Require` does not check the server's
certificate**, so an impostor server that offers TLS is still accepted; use `sslmode=verify-full`
(MySQL `ssl-mode=VERIFY_IDENTITY`) over an untrusted network.

**What breaks, and the opt-out:** a server without TLS (local development, a compose network, a CI service container)
is now refused with "server does not support TLS". To keep a plain connection, say so in the URL: `?sslmode=disable`,
or `?ssl-mode=DISABLED` for MySQL and MariaDB. A mode already written in the URL is obeyed as before, `PGSSLMODE` is
honoured, Unix sockets are unchanged, and so is `connect_with`.

On earlier versions, put `sslmode=require` or stronger (`ssl-mode=REQUIRED`) in the connection string.

Also: `SECURITY.md` now says what is and is not protected (network, secrets, files, plaintext at rest, erasure, SQL).

Verified by `tests/connect_requires_tls.rs`: loopback PostgreSQL and MySQL greetings that offer no TLS; red before the
change and red again with the default set back to `prefer`.
