kind: docs: README corrections from a claims census and a cold-reader trial
---
In 0.20.0 to 0.30.21 the README said the key-value leases are `kv.lease`; that was incorrect: the capability id is `lock.lease`. In 0.18.12 to 0.30.21 it said the matrix has no `kv.batch_atomic.*` rows for `KvOnBlob`; that was incorrect: the matrix records every one as `no` (missing). It now says both correctly. It also tells how to run the Hello example from a checkout, and says the blocking-facade cost figures were measured once by hand and are not re-run by CI.
