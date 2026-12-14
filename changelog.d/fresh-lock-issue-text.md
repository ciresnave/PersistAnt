kind: fresh-lock issue text no longer claims a refusal when there are no new rows
---
The weekly fresh-lock workflow wrote "a consumer on a fresh lockfile is refused at `open_named`" into its issue even when it had found no new rows. It now says that only when there are rows to record; otherwise it names what did not finish and asks for the run to be read (#307: the macOS job never got a hosted runner, and Linux and Windows found no new row).
