/* SPDX-License-Identifier: MIT OR Apache-2.0
 * Calls the library the way a C program would. Run: smoke <path for a new SQLite file> */
#include "persistant.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(cond)                                                                     \
    do {                                                                                \
        if (!(cond)) {                                                                  \
            fprintf(stderr, "line %d failed: %s (error: %s)\n", __LINE__, #cond,        \
                    error ? error : "none");                                            \
            exit(1);                                                                    \
        }                                                                               \
    } while (0)

static char *error = NULL;

/* The call must fail with `status` and name `kind` in its error. */
static void refused(persistant_status got, persistant_status status, const char *kind) {
    CHECK(got == status);
    CHECK(error != NULL);
    CHECK(strstr(error, kind) != NULL);
    persistant_string_free(error);
    error = NULL;
}

static void expect(const persistant_kv *kv, const char *key, const uint8_t *want, size_t len) {
    persistant_buf value;
    bool found = false;
    CHECK(persistant_kv_get(kv, key, &value, &found, &error) == PERSISTANT_OK);
    CHECK(found);
    CHECK(value.len == len);
    CHECK(len == 0 || memcmp(value.data, want, len) == 0);
    persistant_buf_free(value);
}

static void expect_absent(const persistant_kv *kv, const char *key) {
    persistant_buf value;
    bool found = true;
    CHECK(persistant_kv_get(kv, key, &value, &found, &error) == PERSISTANT_OK);
    CHECK(!found);
    CHECK(value.data == NULL && value.len == 0);
    persistant_buf_free(value);
}

#define MEMORY "{\"backend\":\"memory\",\"needs\":[\"kv.get\",\"kv.put\",\"kv.delete\"],\"durability\":\"volatile\"}"

#define BLOB_NEEDS                                                                      \
    "\"needs\":[\"blob.read\",\"blob.write\",\"blob.delete\",\"blob.stat\",\"blob.list\","  \
    "\"blob.create_exclusive\",\"blob.replace_atomic\",\"blob.append\",\"blob.read_range\","  \
    "\"blob.write_stream\",\"blob.write_stream.atomic\"]"

static void expect_blob(const persistant_blob *blob, const char *key, const char *want) {
    persistant_buf value;
    bool found = false;
    CHECK(persistant_blob_read(blob, key, &value, &found, &error) == PERSISTANT_OK);
    CHECK(found);
    CHECK(value.len == strlen(want));
    CHECK(value.len == 0 || memcmp(value.data, want, value.len) == 0);
    persistant_buf_free(value);
}

/* The call must succeed and its JSON must contain `want`. */
static void json_has(char *json, const char *want) {
    CHECK(json != NULL);
    CHECK(strstr(json, want) != NULL);
}

static void blob_calls(const char *directory) {
    char options[1200];
    snprintf(options, sizeof options,
             "{\"backend\":\"fs\"," BLOB_NEEDS ",\"durability\":\"process\",\"path\":\"%s\"}", directory);
    persistant_blob *blob = NULL;
    CHECK(persistant_blob_open(options, &blob, &error) == PERSISTANT_OK);
    CHECK(blob != NULL && error == NULL);

    persistant_buf value;
    bool found = true;
    CHECK(persistant_blob_read(blob, "a", &value, &found, &error) == PERSISTANT_OK);
    CHECK(!found && value.data == NULL && value.len == 0);
    char *json = (char *)1;
    CHECK(persistant_blob_stat(blob, "a", &json, &error) == PERSISTANT_OK);
    CHECK(json == NULL);

    CHECK(persistant_blob_write(blob, "a", (const uint8_t *)"abc", 3, &error) == PERSISTANT_OK);
    expect_blob(blob, "a", "abc");
    CHECK(persistant_blob_stat(blob, "a", &json, &error) == PERSISTANT_OK);
    json_has(json, "\"len\":3");
    persistant_string_free(json);
    CHECK(persistant_blob_delete(blob, "a", &error) == PERSISTANT_OK);
    CHECK(persistant_blob_read(blob, "a", &value, &found, &error) == PERSISTANT_OK);
    CHECK(!found);

    bool created = false;
    CHECK(persistant_blob_create_exclusive(blob, "k", (const uint8_t *)"first", 5, &created, &error) == PERSISTANT_OK);
    CHECK(created);
    CHECK(persistant_blob_create_exclusive(blob, "k", (const uint8_t *)"second", 6, &created, &error) == PERSISTANT_OK);
    CHECK(!created);
    expect_blob(blob, "k", "first");

    CHECK(persistant_blob_append(blob, "log", (const uint8_t *)"a", 1, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_append(blob, "log", (const uint8_t *)"b", 1, &error) == PERSISTANT_OK);
    expect_blob(blob, "log", "ab");
    CHECK(persistant_blob_replace_atomic(blob, "log", (const uint8_t *)"c", 1, &error) == PERSISTANT_OK);
    expect_blob(blob, "log", "c");
    CHECK(persistant_blob_write(blob, "empty", NULL, 0, &error) == PERSISTANT_OK);
    expect_blob(blob, "empty", "");

    /* A ranged read: the middle, a range running past the end (the bytes that exist), a range starting past the
     * end (none), len 0 on a present key (empty), and an absent key (not found). */
    CHECK(persistant_blob_write(blob, "r", (const uint8_t *)"0123456789", 10, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_read_range(blob, "r", 3, 4, &value, &found, &error) == PERSISTANT_OK);
    CHECK(found && value.len == 4 && memcmp(value.data, "3456", 4) == 0);
    persistant_buf_free(value);
    CHECK(persistant_blob_read_range(blob, "r", 8, 100, &value, &found, &error) == PERSISTANT_OK);
    CHECK(found && value.len == 2 && memcmp(value.data, "89", 2) == 0);
    persistant_buf_free(value);
    CHECK(persistant_blob_read_range(blob, "r", 50, 5, &value, &found, &error) == PERSISTANT_OK);
    CHECK(found && value.len == 0);
    persistant_buf_free(value);
    CHECK(persistant_blob_read_range(blob, "r", 2, 0, &value, &found, &error) == PERSISTANT_OK);
    CHECK(found && value.len == 0);
    persistant_buf_free(value);
    CHECK(persistant_blob_read_range(blob, "absent", 0, 5, &value, &found, &error) == PERSISTANT_OK);
    CHECK(!found && value.data == NULL && value.len == 0);

    /* A streamed write: nothing is visible before the finish; an abort and a free leave the old value; the
     * atomic form publishes at the finish too; read_range_if has no version token to use on this backend. */
    persistant_blob_writer *writer = NULL;
    CHECK(persistant_blob_write(blob, "w", (const uint8_t *)"old", 3, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_write_stream(blob, "w", false, &writer, &error) == PERSISTANT_OK);
    CHECK(writer != NULL);
    CHECK(persistant_blob_writer_write(writer, (const uint8_t *)"new ", 4, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_writer_write(writer, NULL, 0, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_writer_write(writer, (const uint8_t *)"value", 5, &error) == PERSISTANT_OK);
    expect_blob(blob, "w", "old");
    CHECK(persistant_blob_writer_finish(writer, &error) == PERSISTANT_OK);
    expect_blob(blob, "w", "new value");

    CHECK(persistant_blob_write_stream(blob, "w", false, &writer, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_writer_write(writer, (const uint8_t *)"half", 4, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_writer_abort(writer, &error) == PERSISTANT_OK);
    expect_blob(blob, "w", "new value");
    CHECK(persistant_blob_write_stream(blob, "w", true, &writer, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_writer_write(writer, (const uint8_t *)"half", 4, &error) == PERSISTANT_OK);
    persistant_blob_writer_free(writer);
    expect_blob(blob, "w", "new value");
    persistant_blob_writer_free(NULL);

    CHECK(persistant_blob_write_stream(blob, "w2", true, &writer, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_writer_write(writer, (const uint8_t *)"x", 1, &error) == PERSISTANT_OK);
    refused(persistant_blob_writer_write(writer, NULL, 3, &error), PERSISTANT_INVALID_ARGUMENT, "value is NULL");
    CHECK(persistant_blob_writer_finish(writer, &error) == PERSISTANT_OK);
    expect_blob(blob, "w2", "x");
    refused(persistant_blob_writer_finish(NULL, &error), PERSISTANT_INVALID_ARGUMENT, "writer is NULL");
    refused(persistant_blob_writer_write(NULL, NULL, 0, &error), PERSISTANT_INVALID_ARGUMENT, "writer is NULL");
    refused(persistant_blob_write_stream(NULL, "k", false, &writer, &error), PERSISTANT_INVALID_ARGUMENT, "blob is NULL");

    refused(persistant_blob_read_range_if(blob, "w", 0, 3, "no-such-tag", &value, &found, &error),
            PERSISTANT_UNSUPPORTED, "unsupported");

    /* A listing pages in key order: two of three, then the rest. */
    CHECK(persistant_blob_write(blob, "p/2", NULL, 0, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_write(blob, "p/1", NULL, 0, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_write(blob, "p/3", NULL, 0, &error) == PERSISTANT_OK);
    CHECK(persistant_blob_list(blob, "p/", NULL, 2, &json, &error) == PERSISTANT_OK);
    json_has(json, "p/1");
    json_has(json, "p/2");
    json_has(json, "\"next\":\"p/2\"");
    CHECK(strstr(json, "p/3") == NULL);
    persistant_string_free(json);
    CHECK(persistant_blob_list(blob, "p/", "p/2", 2, &json, &error) == PERSISTANT_OK);
    json_has(json, "p/3");
    json_has(json, "\"next\":null");
    persistant_string_free(json);

    refused(persistant_blob_read(NULL, "k", &value, &found, &error), PERSISTANT_INVALID_ARGUMENT, "blob is NULL");
    refused(persistant_blob_read_range(NULL, "k", 0, 1, &value, &found, &error), PERSISTANT_INVALID_ARGUMENT, "blob is NULL");
    refused(persistant_blob_write(blob, "k", NULL, 3, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    refused(persistant_blob_create_exclusive(blob, "k", NULL, 0, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "created");
    refused(persistant_blob_stat(blob, "k", NULL, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    refused(persistant_blob_list(blob, "", NULL, 1, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    persistant_blob_close(blob);

    /* A blob store is only opened for needs that name the blob kind, and refuses unmet ones. */
    blob = (persistant_blob *)1;
    refused(persistant_blob_open("{\"backend\":\"memory\",\"needs\":[\"kv.get\"],\"durability\":\"volatile\"}", &blob, &error),
            PERSISTANT_INVALID_ARGUMENT, "blob.*");
    CHECK(blob == NULL);
    refused(persistant_blob_open("{\"backend\":\"memory\",\"needs\":[\"blob.no_such_thing\"],\"durability\":\"volatile\"}", &blob, &error),
            PERSISTANT_UNMET, "blob.no_such_thing");
    persistant_blob_close(NULL);
}

int main(int argc, char **argv) {
    const uint8_t bytes[] = {0, 255, 1};
    persistant_kv *kv = NULL;
    CHECK(argc == 2);

    CHECK(persistant_kv_open(MEMORY, &kv, &error) == PERSISTANT_OK);
    CHECK(kv != NULL && error == NULL);
    expect_absent(kv, "k");
    CHECK(persistant_kv_put(kv, "k", bytes, sizeof bytes, -1, &error) == PERSISTANT_OK);
    expect(kv, "k", bytes, sizeof bytes);
    CHECK(persistant_kv_put(kv, "empty", NULL, 0, -1, &error) == PERSISTANT_OK);
    expect(kv, "empty", NULL, 0);
    CHECK(persistant_kv_delete(kv, "k", &error) == PERSISTANT_OK);
    expect_absent(kv, "k");

    /* Bad arguments are refused, not dereferenced; `error` itself may be NULL. */
    refused(persistant_kv_put(NULL, "k", bytes, 3, -1, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    refused(persistant_kv_put(kv, NULL, bytes, 3, -1, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    refused(persistant_kv_put(kv, "k", NULL, 3, -1, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    refused(persistant_kv_put(kv, "\xff", bytes, 3, -1, &error), PERSISTANT_INVALID_ARGUMENT, "UTF-8");
    CHECK(persistant_kv_delete(NULL, "k", NULL) == PERSISTANT_INVALID_ARGUMENT);
    persistant_buf value;
    bool found;
    refused(persistant_kv_get(kv, "k", NULL, &found, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    refused(persistant_kv_get(kv, "k", &value, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "invalidArgument");
    refused(persistant_kv_open(NULL, &(persistant_kv *){NULL}, &error), PERSISTANT_INVALID_ARGUMENT, "options");
    refused(persistant_kv_open(MEMORY, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "out is NULL");
    persistant_kv_close(kv);

    /* The open refuses what the backend cannot give, and says what. */
    kv = (persistant_kv *)1;
    refused(persistant_kv_open("{\"backend\":\"memory\",\"needs\":[],\"durability\":\"process\"}", &kv, &error),
            PERSISTANT_UNMET, "\"durability\":\"volatile\"");
    CHECK(kv == NULL);
    refused(persistant_kv_open("{\"backend\":\"memory\",\"needs\":[\"kv.no_such_thing\"],\"durability\":\"volatile\"}", &kv, &error),
            PERSISTANT_UNMET, "kv.no_such_thing");
    refused(persistant_kv_open("{\"backend\":\"nope\",\"needs\":[],\"durability\":\"volatile\"}", &kv, &error),
            PERSISTANT_UNKNOWN_BACKEND, "unknownBackend");
    refused(persistant_kv_open("{\"backend\":\"memory\",\"needs\":[],\"durability\":\"volatile\",\"path\":\"x\"}", &kv, &error),
            PERSISTANT_WRONG_ENDPOINT, "wrongEndpoint");
    /* No default for needs or durability, and a misspelt option is not ignored. */
    refused(persistant_kv_open("{\"backend\":\"memory\",\"durability\":\"volatile\"}", &kv, &error),
            PERSISTANT_INVALID_ARGUMENT, "needs");
    refused(persistant_kv_open("{\"backend\":\"memory\",\"needs\":[]}", &kv, &error),
            PERSISTANT_INVALID_ARGUMENT, "durability");
    refused(persistant_kv_open("{\"backend\":\"memory\",\"needs\":[],\"durability\":\"volatile\",\"pth\":\"x\"}", &kv, &error),
            PERSISTANT_INVALID_ARGUMENT, "pth");
    refused(persistant_kv_open("not json", &kv, &error), PERSISTANT_INVALID_ARGUMENT, "JSON");

    /* A value survives closing and opening a SQLite file. */
    char options[1024];
    snprintf(options, sizeof options,
             "{\"backend\":\"sqlite\",\"needs\":[\"kv.get\",\"kv.put\"],\"durability\":\"process\",\"path\":\"%s\"}",
             argv[1]);
    CHECK(persistant_kv_open(options, &kv, &error) == PERSISTANT_OK);
    CHECK(persistant_kv_put(kv, "k", bytes, sizeof bytes, -1, &error) == PERSISTANT_OK);
    persistant_kv_close(kv);
    CHECK(persistant_kv_open(options, &kv, &error) == PERSISTANT_OK);
    expect(kv, "k", bytes, sizeof bytes);
    persistant_kv_close(kv);

    persistant_kv_close(NULL);
    persistant_string_free(NULL);

    /* The header and the library were built together. */
    CHECK(persistant_abi_version() == PERSISTANT_ABI_VERSION);

    char directory[1024];
    snprintf(directory, sizeof directory, "%s.files", argv[1]);
    blob_calls(directory);
    puts("smoke: ok");
    return 0;
}
