/* SPDX-License-Identifier: MIT OR Apache-2.0
 * The relational calls, as a C program makes them.
 * Run: rel <sqlite|postgres|mysql|mariadb> <path for a new SQLite file, or the server's URL> */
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
#define OK(call) CHECK((call) == PERSISTANT_OK)

static char *error = NULL;

/* The call must fail with `status` and name `want` in its error. */
static void refused(persistant_status got, persistant_status status, const char *want) {
    CHECK(got == status);
    CHECK(error != NULL);
    CHECK(strstr(error, want) != NULL);
    persistant_string_free(error);
    error = NULL;
}

static persistant_value null_value(void) {
    persistant_value v = {PERSISTANT_VALUE_NULL, false, 0, 0, NULL, 0};
    return v;
}
static persistant_value boolean(bool b) {
    persistant_value v = null_value();
    v.kind = PERSISTANT_VALUE_BOOL;
    v.boolean = b;
    return v;
}
static persistant_value integer(int64_t n) {
    persistant_value v = null_value();
    v.kind = PERSISTANT_VALUE_INT;
    v.integer = n;
    return v;
}
static persistant_value number(double f) {
    persistant_value v = null_value();
    v.kind = PERSISTANT_VALUE_FLOAT;
    v.number = f;
    return v;
}
static persistant_value slice(int kind, const void *data, size_t len) {
    persistant_value v = null_value();
    v.kind = kind;
    v.data = (const uint8_t *)data;
    v.len = len;
    return v;
}

static void expect_value(const persistant_rows *rows, size_t row, size_t column, persistant_value want) {
    persistant_value got;
    OK(persistant_rows_value(rows, row, column, &got, &error));
    CHECK(got.kind == want.kind);
    CHECK(want.kind != PERSISTANT_VALUE_BOOL || got.boolean == want.boolean);
    CHECK(want.kind != PERSISTANT_VALUE_INT || got.integer == want.integer);
    CHECK(want.kind != PERSISTANT_VALUE_FLOAT || got.number == want.number);
    CHECK(got.len == want.len);
    CHECK(want.len == 0 || memcmp(got.data, want.data, want.len) == 0);
}

/* The ids in c_tx, read through `tx` when it is not NULL: `count` of them, as `want`. */
static void expect_ids(const persistant_rel *rel, const persistant_tx *tx, const int64_t *want, size_t count) {
    const char *sql = "SELECT id FROM c_tx ORDER BY id";
    persistant_rows *rows = NULL;
    if (tx) {
        OK(persistant_tx_query(tx, sql, NULL, 0, &rows, &error));
    } else {
        OK(persistant_rel_query(rel, sql, NULL, 0, &rows, &error));
    }
    CHECK(persistant_rows_count(rows) == count);
    for (size_t i = 0; i < count; i++) {
        expect_value(rows, i, 0, integer(want[i]));
    }
    persistant_rows_free(rows);
}

static void table(const persistant_rel *rel, const char *name, const char *columns) {
    char sql[300];
    snprintf(sql, sizeof sql, "DROP TABLE IF EXISTS %s", name);
    OK(persistant_rel_execute(rel, sql, NULL, 0, NULL, &error));
    snprintf(sql, sizeof sql, "CREATE TABLE %s (%s)", name, columns);
    OK(persistant_rel_execute(rel, sql, NULL, 0, NULL, &error));
}

int main(int argc, char **argv) {
    CHECK(argc == 3);
    const char *backend = argv[1];
    bool sqlite = strcmp(backend, "sqlite") == 0;
    bool postgres = strcmp(backend, "postgres") == 0;
    bool mariadb = strcmp(backend, "mariadb") == 0;

    char options[1200];
    /* MariaDB declares its durability unknown, so a stronger need does not open it. */
    snprintf(options, sizeof options,
             "{\"backend\":\"%s\",\"needs\":[\"rel.values\",\"rel.transaction\"],\"durability\":\"%s\",\"%s\":\"%s\"}",
             backend, mariadb ? "volatile" : "process", sqlite ? "path" : "url", argv[2]);
    persistant_rel *rel = NULL;
    OK(persistant_rel_open(options, &rel, &error));
    CHECK(rel != NULL && error == NULL);

    char *dialect = NULL;
    OK(persistant_rel_dialect(rel, &dialect, &error));
    CHECK(strcmp(dialect, backend) == 0);
    persistant_string_free(dialect);

    /* Each value kind, through a typed column (SQLite keeps what it is given). */
    table(rel, "c_values",
          sqlite     ? "id integer PRIMARY KEY, b, i, f, t, y"
          : postgres ? "id bigint PRIMARY KEY, b boolean, i bigint, f float8, t text, y bytea"
                     : "id bigint PRIMARY KEY, b boolean, i bigint, f double, t varchar(64), y blob");
    const char *insert = sqlite || postgres ? "INSERT INTO c_values VALUES ($1, $2, $3, $4, $5, $6)"
                                            : "INSERT INTO c_values VALUES (?, ?, ?, ?, ?, ?)";
    const uint8_t bytes[] = {0, 255, 1};
    const char *greeting = "h\xc3\xa9llo";
    persistant_value given[3][6] = {
        {integer(0), boolean(true), integer(INT64_MIN), number(1.5), slice(PERSISTANT_VALUE_TEXT, "", 0),
         slice(PERSISTANT_VALUE_BYTES, NULL, 0)},
        /* 2^53 + 1: through a float this becomes 2^53. */
        {integer(1), boolean(false), integer(9007199254740993LL), number(-0.25),
         slice(PERSISTANT_VALUE_TEXT, greeting, strlen(greeting)), slice(PERSISTANT_VALUE_BYTES, bytes, 3)},
        {integer(2), null_value(), null_value(), null_value(), null_value(), null_value()},
    };
    for (int r = 0; r < 3; r++) {
        uint64_t affected = 0;
        OK(persistant_rel_execute(rel, insert, given[r], 6, &affected, &error));
        CHECK(affected == 1);
    }
    persistant_rows *rows = NULL;
    OK(persistant_rel_query(rel, "SELECT id, b, i, f, t, y FROM c_values ORDER BY id", NULL, 0, &rows, &error));
    CHECK(persistant_rows_count(rows) == 3);
    for (size_t r = 0; r < 3; r++) {
        CHECK(persistant_rows_columns(rows, r) == 6);
        for (size_t c = 0; c < 6; c++) {
            persistant_value want = given[r][c];
            if (sqlite && want.kind == PERSISTANT_VALUE_BOOL) {
                want = integer(want.boolean);
            }
            expect_value(rows, r, c, want);
        }
    }
    persistant_value value;
    refused(persistant_rows_value(rows, 3, 0, &value, &error), PERSISTANT_INVALID_ARGUMENT, "no such row");
    refused(persistant_rows_value(rows, 0, 6, &value, &error), PERSISTANT_INVALID_ARGUMENT, "no such row");
    refused(persistant_rows_value(rows, 0, 0, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "value is NULL");
    CHECK(persistant_rows_columns(rows, 3) == 0);
    persistant_rows_free(rows);

    /* Errors are their own status. */
    table(rel, "c_tx", "id bigint PRIMARY KEY");
    OK(persistant_rel_execute(rel, "INSERT INTO c_tx VALUES (1)", NULL, 0, NULL, &error));
    refused(persistant_rel_execute(rel, "INSERT INTO c_tx VALUES (1)", NULL, 0, NULL, &error),
            PERSISTANT_UNIQUE_VIOLATION, "uniqueViolation");
    OK(persistant_rel_execute(rel, "DELETE FROM c_tx", NULL, 0, NULL, &error));

    /* A commit keeps; a rollback and a free do not. */
    persistant_tx *tx = NULL;
    const int64_t one[] = {1};
    OK(persistant_rel_begin(rel, PERSISTANT_SERIALIZABLE, &tx, &error));
    OK(persistant_tx_execute(tx, "INSERT INTO c_tx VALUES (1)", NULL, 0, NULL, &error));
    expect_ids(rel, tx, one, 1);
    OK(persistant_tx_commit(tx, &error));
    refused(persistant_tx_commit(tx, &error), PERSISTANT_TRANSACTION_DONE, "transactionDone");
    refused(persistant_tx_execute(tx, "SELECT 1", NULL, 0, NULL, &error), PERSISTANT_TRANSACTION_DONE,
            "transactionDone");
    persistant_tx_free(tx);

    OK(persistant_rel_begin(rel, PERSISTANT_SERIALIZABLE, &tx, &error));
    OK(persistant_tx_execute(tx, "INSERT INTO c_tx VALUES (2)", NULL, 0, NULL, &error));
    OK(persistant_tx_rollback(tx, &error));
    persistant_tx_free(tx);

    OK(persistant_rel_begin(rel, PERSISTANT_SERIALIZABLE, &tx, &error));
    OK(persistant_tx_execute(tx, "INSERT INTO c_tx VALUES (3)", NULL, 0, NULL, &error));
    persistant_tx_free(tx);
    /* Needs the lock that the rollback frees, and the same key would collide if 3 had been kept. */
    OK(persistant_rel_execute(rel, "INSERT INTO c_tx VALUES (3)", NULL, 0, NULL, &error));
    const int64_t kept[] = {1, 3};
    expect_ids(rel, NULL, kept, 2);

    /* Bad arguments are refused, not dereferenced. */
    persistant_value bad = null_value();
    bad.kind = 99;
    refused(persistant_rel_execute(rel, "SELECT 1", &bad, 1, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "kind");
    bad = slice(PERSISTANT_VALUE_TEXT, "\xff", 1);
    refused(persistant_rel_execute(rel, "SELECT 1", &bad, 1, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "UTF-8");
    bad = slice(PERSISTANT_VALUE_BYTES, NULL, 3);
    refused(persistant_rel_execute(rel, "SELECT 1", &bad, 1, NULL, &error), PERSISTANT_INVALID_ARGUMENT,
            "data is NULL");
    refused(persistant_rel_execute(rel, "SELECT 1", NULL, 1, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "params");
    refused(persistant_rel_execute(NULL, "SELECT 1", NULL, 0, NULL, &error), PERSISTANT_INVALID_ARGUMENT,
            "rel is NULL");
    refused(persistant_rel_execute(rel, NULL, NULL, 0, NULL, &error), PERSISTANT_INVALID_ARGUMENT, "sql is NULL");
    refused(persistant_rel_query(rel, "SELECT 1", NULL, 0, NULL, &error), PERSISTANT_INVALID_ARGUMENT,
            "rows is NULL");
    refused(persistant_rel_begin(rel, 0, &tx, &error), PERSISTANT_INVALID_ARGUMENT, "isolation");
    CHECK(tx == NULL);
    refused(persistant_tx_commit(NULL, &error), PERSISTANT_INVALID_ARGUMENT, "tx is NULL");
    persistant_rel_close(rel);

    /* The open refuses an unmet need. */
    rel = (persistant_rel *)1;
    refused(persistant_rel_open("{\"backend\":\"sqlite\",\"needs\":[\"rel.array\"],\"durability\":\"process\","
                                "\"path\":\"never.db\"}",
                                &rel, &error),
            PERSISTANT_UNMET, "rel.array");
    CHECK(rel == NULL);
    persistant_rel_close(NULL);
    persistant_tx_free(NULL);
    persistant_rows_free(NULL);
    printf("rel on %s: ok\n", backend);
    return 0;
}
