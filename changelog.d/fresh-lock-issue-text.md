kind: fresh-lock issue text fixed; wrong-password tests against real servers
---
The weekly fresh-lock workflow wrote "a consumer on a fresh lockfile is refused at `open_named`" into its issue even when it had found no new rows. It now says that only when there are rows to record; otherwise it names what did not finish and asks for the run to be read (#307: the macOS job never got a hosted runner, and Linux and Windows found no new row).

Tests only: `open_named` given the wrong password by a real PostgreSQL (`postgres` and `tokio-postgres` ids) or MySQL/MariaDB returns the server's refusal without the password in `Display`, `Debug` or `source()` (ROADMAP row 24).
