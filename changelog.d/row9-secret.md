kind: **BREAKING**: the secret handle moved to `persistant-core`; `SecretSource::resolve` and `ConnectionSecret::resolve` return `SecretError`
---
The secret handle is now `persistant_core::Secret`, so every kind of store takes the same one (ROADMAP row 9, option D; Redis is its second user). `persistant_relational::ConnectionSecret` is the same type under its old name, and `Redacted` and `SecretSource` are still exported there, so code that builds or matches a secret compiles unchanged.

**BREAKING:** `resolve` returns `Result<Redacted, SecretError>`, where it returned `RelError`: an implementation of `SecretSource` changes its return type, and builds the error with `SecretError::new`. `?` still turns it into `RelError::Backend` or `KvError::Backend`. Because `RelError` now has a `From` conversion, a block that used `?` on a `RelError` without naming its error type may need `Ok::<_, RelError>(..)`. `Debug` prints `Secret::Env(..)` where it printed `ConnectionSecret::Env(..)`, and an unreadable file is reported as `secret file ...`.

`persistant-redis`: `RedisKv::open_secret` and `open_secret_with` take a `Secret` holding the URL.

`persistant-tokio-postgres`: a migration that committed is no longer reported as failed when only the time it took could not be written to the ledger.

`text-index`: prefix queries. `TextIndex::postings_with_prefix` reads the postings of every term that starts with a prefix (one range scan, paged by `(term, doc_id)`), and `TextIndex::search_patterns` searches for any mix of whole terms and prefixes (`Pattern::Term`, `Pattern::Prefix`), counting a term that two patterns match once. The blocking `TextHandle` has both. The `text.index` conformance test now checks them.
