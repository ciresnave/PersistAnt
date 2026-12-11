/* SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * C ABI for PersistAnt's key-value and whole-value blob kinds (docs/DESIGN-BINDINGS.md). Hand-written: keep it in step
 * with src/lib.rs. Not a published or stable interface yet.
 *
 * Rules:
 *  - Strings in are NUL-terminated UTF-8. The library does not keep any pointer you pass in.
 *  - A function that can fail returns a persistant_status. When it is not PERSISTANT_OK and `error`
 *    is not NULL, *error is a JSON object with at least "kind" and "message" (an unmet open also has
 *    "providers"); free it with persistant_string_free. On PERSISTANT_OK *error is NULL.
 *  - What the library allocates, the library frees: persistant_kv_close, persistant_blob_close,
 *    persistant_buf_free, persistant_string_free. Never free() any of it.
 *  - A handle may be used from several threads at once. Close it once, after the last call on it.
 *  - Calls block. Do not call from inside an async runtime of the same process's Rust code.
 */
#ifndef PERSISTANT_H
#define PERSISTANT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* A newer library may return a value not listed here: treat it as PERSISTANT_UNKNOWN. */
typedef enum persistant_status {
    PERSISTANT_OK = 0,
    PERSISTANT_UNKNOWN = 1,
    PERSISTANT_INVALID_ARGUMENT = 2,
    PERSISTANT_PANICKED = 3,
    /* open */
    PERSISTANT_UNKNOWN_BACKEND = 10,
    PERSISTANT_WRONG_ENDPOINT = 11,
    PERSISTANT_UNMET = 12,
    PERSISTANT_BOUND_REQUIRED = 13,
    PERSISTANT_SERVER_MISMATCH = 14,
    PERSISTANT_OPEN_FAILED = 15,
    /* calls on an open store */
    PERSISTANT_BACKEND = 20,
    PERSISTANT_UNSUPPORTED = 21,
    PERSISTANT_CORRUPT = 22,
    PERSISTANT_TIMED_OUT = 23
} persistant_status;

typedef struct persistant_kv persistant_kv;

typedef struct persistant_blob persistant_blob;

typedef struct persistant_buf {
    uint8_t *data;
    size_t len;
} persistant_buf;

/* `options` is JSON:
 *   {"backend": "sqlite", "needs": ["kv.get", "kv.put"], "durability": "process", "path": "kv.db"}
 * "needs" and "durability" ("volatile", "process" or "machine") are required: the open is refused
 * (PERSISTANT_UNMET) if the backend cannot give them. At most one of "path", "url" and "url_env".
 * Any other member is refused. On failure *out is NULL. */
persistant_status persistant_kv_open(const char *options, persistant_kv **out, char **error);

/* A key that is not there is PERSISTANT_OK with *found false and an empty `value`. */
persistant_status persistant_kv_get(const persistant_kv *kv, const char *key, persistant_buf *value,
                                    bool *found, char **error);

/* `value` may be NULL when `len` is 0. `ttl_ms` below 0 means no expiry. */
persistant_status persistant_kv_put(const persistant_kv *kv, const char *key, const uint8_t *value,
                                    size_t len, int64_t ttl_ms, char **error);

persistant_status persistant_kv_delete(const persistant_kv *kv, const char *key, char **error);

/* A blob store. `options` as for persistant_kv_open, and "needs" must name a "blob.*" capability.
 * Whole values only: ranged reads and streamed writes are not bound. In every write, `value` may be
 * NULL when `len` is 0. */
persistant_status persistant_blob_open(const char *options, persistant_blob **out, char **error);

/* A key that is not there is PERSISTANT_OK with *found false and an empty `value`. */
persistant_status persistant_blob_read(const persistant_blob *blob, const char *key, persistant_buf *value,
                                       bool *found, char **error);

persistant_status persistant_blob_write(const persistant_blob *blob, const char *key, const uint8_t *value,
                                        size_t len, char **error);

persistant_status persistant_blob_delete(const persistant_blob *blob, const char *key, char **error);

/* *created is true if this call created the key, false if it was there and nothing changed. */
persistant_status persistant_blob_create_exclusive(const persistant_blob *blob, const char *key,
                                                   const uint8_t *value, size_t len, bool *created,
                                                   char **error);

persistant_status persistant_blob_replace_atomic(const persistant_blob *blob, const char *key,
                                                 const uint8_t *value, size_t len, char **error);

persistant_status persistant_blob_append(const persistant_blob *blob, const char *key, const uint8_t *value,
                                         size_t len, char **error);

/* *entry is JSON {"key", "len", "tag"}, or NULL if the key is not there. Free it with
 * persistant_string_free. */
persistant_status persistant_blob_stat(const persistant_blob *blob, const char *key, char **entry,
                                       char **error);

/* One page of the keys under `prefix`, in key order. *page is JSON {"entries": [...], "next"}; pass
 * "next" as `after` for the following page. "next" is null when the listing is complete. `after` is
 * NULL for the first page. Free *page with persistant_string_free. */
persistant_status persistant_blob_list(const persistant_blob *blob, const char *prefix, const char *after,
                                       uint32_t limit, char **page, char **error);

/* Each accepts NULL (or an empty buffer) and does nothing. Free each buffer and string once: a
 * buffer is passed by value, so your copy still points at the freed bytes afterwards. */
void persistant_kv_close(persistant_kv *kv);
void persistant_blob_close(persistant_blob *blob);
void persistant_buf_free(persistant_buf buf);
void persistant_string_free(char *s);

#ifdef __cplusplus
}
#endif

#endif /* PERSISTANT_H */
