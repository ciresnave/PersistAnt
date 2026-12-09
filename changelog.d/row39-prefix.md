kind: Added
---
`text-index`: prefix queries. `TextIndex::postings_with_prefix` reads the postings of every term that starts with a prefix (one range scan, paged by `(term, doc_id)`), and `TextIndex::search_patterns` searches for any mix of whole terms and prefixes (`Pattern::Term`, `Pattern::Prefix`), counting a term that two patterns match once. The blocking `TextHandle` has both. The `text.index` conformance test now checks them.
