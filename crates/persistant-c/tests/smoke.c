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
    puts("smoke: ok");
    return 0;
}
