kind: `persistant_core::atomic_file`, a synchronous std-only atomic file replace
---
`replace` and `replace_owner_only` write a temporary file beside the target, sync it and rename it over the target (retried on `PermissionDenied`; the temporary file is removed on error). No OpenDAL or tokio in the dependency tree. Permissions and links of the old file are not carried over, and a killed process can leave a temporary file.
