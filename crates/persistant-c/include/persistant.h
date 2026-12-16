/* SPDX-License-Identifier: MIT OR Apache-2.0
 *
 * C ABI for PersistAnt's key-value, whole-value blob and relational kinds (docs/DESIGN-BINDINGS.md). Hand-written: keep it in step
 * with src/lib.rs. Not a published or stable interface yet.
 *
 * Rules:
 *  - Strings in are NUL-terminated UTF-8. The library does not keep any pointer you pass in.
 *  - A function that can fail returns a persistant_status. When it is not PERSISTANT_OK and `error`
 *    is not NULL, *error is a JSON object with at least "kind" and "message" (an unmet open also has
 *    "providers"); free it with persistant_string_free. On PERSISTANT_OK *error is NULL.
 *  - What the library allocates, the library frees: persistant_kv_close, persistant_blob_close,
 *    persistant_rel_close, persistant_blob_writer_free, persistant_tx_free, persistant_rows_free, persistant_buf_free,
 *    persistant_string_free. Never free() any of it.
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

/* The version of this ABI. A binding written for a number compares it with persistant_abi_version() before any other
 * call and refuses a library that reports another. It rises when a signature, a struct layout or a persistant_status
 * value changes so that an older caller would misread it; a new function, or a new status an older caller maps to
 * PERSISTANT_UNKNOWN, does not raise it. tests/header_matches_library.rs keeps this file and src/ in step. */
#define PERSISTANT_ABI_VERSION 1
uint32_t persistant_abi_version(void);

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
    PERSISTANT_TIMED_OUT = 23,
    PERSISTANT_CHANGED = 24,
    /* relational calls (also PERSISTANT_BACKEND, _UNSUPPORTED and _TIMED_OUT) */
    PERSISTANT_UNIQUE_VIOLATION = 30,
    PERSISTANT_FOREIGN_KEY_VIOLATION = 31,
    PERSISTANT_CHECK_VIOLATION = 32,
    PERSISTANT_NOT_NULL_VIOLATION = 33,
    PERSISTANT_SERIALIZATION = 34,
    PERSISTANT_DEADLOCK = 35,
    PERSISTANT_UNAVAILABLE = 36,
    PERSISTANT_DATABASE = 37,
    PERSISTANT_TRANSACTION_DONE = 38
} persistant_status;

typedef struct persistant_kv persistant_kv;

typedef struct persistant_blob persistant_blob;

typedef struct persistant_blob_writer persistant_blob_writer;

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
 * Whole-value calls, a ranged read (persistant_blob_read_range) and streamed writes (persistant_blob_write_stream). In every write, `value` may be
 * NULL when `len` is 0. */
persistant_status persistant_blob_open(const char *options, persistant_blob **out, char **error);

/* A key that is not there is PERSISTANT_OK with *found false and an empty `value`. */
persistant_status persistant_blob_read(const persistant_blob *blob, const char *key, persistant_buf *value,
                                       bool *found, char **error);

/* The bytes [offset, offset + len) of a key, as persistant_blob_read otherwise: a key that is not there is
 * PERSISTANT_OK with *found false. A range past the end returns the bytes that exist (possibly none). "needs"
 * should name blob.read_range, so that a backend that cannot read a range is refused at the open; a call it cannot
 * serve answers PERSISTANT_UNSUPPORTED. */
persistant_status persistant_blob_read_range(const persistant_blob *blob, const char *key, uint64_t offset,
                                             uint64_t len, persistant_buf *value, bool *found, char **error);

/* As persistant_blob_read_range, only if the stored value still has `tag` (the "tag" of persistant_blob_stat); a
 * value replaced since answers PERSISTANT_CHANGED. A backend with no version token answers PERSISTANT_UNSUPPORTED
 * (none of the registry's backends has one today). "needs" must name blob.read_range.consistent. */
persistant_status persistant_blob_read_range_if(const persistant_blob *blob, const char *key, uint64_t offset,
                                                uint64_t len, const char *tag, persistant_buf *value, bool *found,
                                                char **error);

/* A streamed write of `key`: nothing is visible at the key until persistant_blob_writer_finish. `atomic` asks for
 * blob.write_stream.atomic (a reader sees the whole old value or the whole new one); "needs" names the capability.
 * On success *out is a writer: call persistant_blob_writer_write any number of times (one call at a time, never
 * from two threads), then exactly one of persistant_blob_writer_finish (publishes), persistant_blob_writer_abort
 * (the key is as it was) or persistant_blob_writer_free (the same as abort, without a result). finish and abort
 * free the writer whatever their result: do not use or free it afterwards. A writer that is dropped without any
 * of the three leaks; one that is freed publishes nothing. */
persistant_status persistant_blob_write_stream(const persistant_blob *blob, const char *key, bool atomic,
                                               persistant_blob_writer **out, char **error);
persistant_status persistant_blob_writer_write(persistant_blob_writer *writer, const uint8_t *value, size_t len,
                                               char **error);
persistant_status persistant_blob_writer_finish(persistant_blob_writer *writer, char **error);
persistant_status persistant_blob_writer_abort(persistant_blob_writer *writer, char **error);
void persistant_blob_writer_free(persistant_blob_writer *writer);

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

/* The relational kind. Statements are written in the dialect of the database (persistant_rel_dialect)
 * and passed on as written: placeholders are $1, $2 on SQLite and PostgreSQL and ? on MySQL and
 * MariaDB. A value crosses as the kind it has; nothing is converted. A boolean column reads as
 * INT on SQLite, and on MySQL and MariaDB a TINYINT(1) holding 0 or 1 reads as BOOL. */

typedef enum persistant_value_kind {
    PERSISTANT_VALUE_NULL = 0,
    PERSISTANT_VALUE_BOOL = 1,
    PERSISTANT_VALUE_INT = 2,
    PERSISTANT_VALUE_FLOAT = 3,
    PERSISTANT_VALUE_TEXT = 4, /* `data` and `len`: UTF-8, not NUL-terminated, may hold NUL */
    PERSISTANT_VALUE_BYTES = 5 /* `data` and `len` */
} persistant_value_kind;

/* Only the member that `kind` names is read or set. `kind` is an int so that a value from a newer
 * library, or a wrong one from a caller, is a number and not undefined behaviour. */
typedef struct persistant_value {
    int kind; /* persistant_value_kind */
    bool boolean;
    int64_t integer;
    double number;
    const uint8_t *data; /* may be NULL when `len` is 0 */
    size_t len;
} persistant_value;

/* There is no default: 0 is none of them and is refused. */
typedef enum persistant_isolation {
    PERSISTANT_READ_COMMITTED = 1,
    PERSISTANT_REPEATABLE_READ = 2,
    PERSISTANT_SERIALIZABLE = 3
} persistant_isolation;

typedef struct persistant_rel persistant_rel;
typedef struct persistant_tx persistant_tx;
typedef struct persistant_rows persistant_rows;

/* `options` as for persistant_kv_open, and "needs" must name a "rel.*" capability. */
persistant_status persistant_rel_open(const char *options, persistant_rel **out, char **error);

/* "sqlite", "postgres", "mysql" or "mariadb". Free with persistant_string_free. */
persistant_status persistant_rel_dialect(const persistant_rel *rel, char **dialect, char **error);

/* `params` may be NULL when `count` is 0. `affected` may be NULL. */
persistant_status persistant_rel_execute(const persistant_rel *rel, const char *sql,
                                         const persistant_value *params, size_t count,
                                         uint64_t *affected, char **error);

persistant_status persistant_rel_execute_erased(const persistant_rel *rel, const char *sql,
                                                const persistant_value *params, size_t count,
                                                uint64_t *affected, char **error);

/* Free *rows with persistant_rows_free. */
persistant_status persistant_rel_query(const persistant_rel *rel, const char *sql,
                                       const persistant_value *params, size_t count,
                                       persistant_rows **rows, char **error);

persistant_status persistant_rel_begin(const persistant_rel *rel, int isolation, persistant_tx **tx,
                                       char **error);

/* Calls on one transaction run one at a time, in the order made. After commit or rollback, failed
 * or not, every call is PERSISTANT_TRANSACTION_DONE; a failed commit is never retried. The handle
 * must still be freed. */
persistant_status persistant_tx_execute(const persistant_tx *tx, const char *sql,
                                        const persistant_value *params, size_t count,
                                        uint64_t *affected, char **error);

persistant_status persistant_tx_query(const persistant_tx *tx, const char *sql,
                                      const persistant_value *params, size_t count,
                                      persistant_rows **rows, char **error);

persistant_status persistant_tx_erase_on_commit(const persistant_tx *tx, char **error);
persistant_status persistant_tx_commit(const persistant_tx *tx, char **error);
persistant_status persistant_tx_rollback(const persistant_tx *tx, char **error);

/* Freeing a transaction that was neither committed nor rolled back rolls it back, on the library's
 * own time: the call returns before the rollback has finished. */
void persistant_tx_free(persistant_tx *tx);

/* Rows are in the order the database gave them, columns in select order; there are no column
 * names. A row or column that is not there is PERSISTANT_INVALID_ARGUMENT. `data` in a value
 * points into `rows` and lives until persistant_rows_free. */
size_t persistant_rows_count(const persistant_rows *rows);
size_t persistant_rows_columns(const persistant_rows *rows, size_t row);
persistant_status persistant_rows_value(const persistant_rows *rows, size_t row, size_t column,
                                        persistant_value *value, char **error);
void persistant_rows_free(persistant_rows *rows);

void persistant_rel_close(persistant_rel *rel);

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
