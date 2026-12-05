// SPDX-License-Identifier: MIT OR Apache-2.0
//! ROADMAP row 47 on MySQL and MariaDB (`bench/mysql-store-lock-design.md`): the tests of `kv_batch_stripes.rs`.
//!
//! Needs `PERSISTANT_TEST_MYSQL_URL`; without it they print a note and pass unless
//! `PERSISTANT_REQUIRE_MYSQL=1`.
#![cfg(feature = "mysql")]

use persistant_sqlx::MysqlBackend;

include!("common/batch_stripes.rs");

async fn store() -> Option<persistant_kv::KvOnRelational<MysqlBackend>> {
    match std::env::var("PERSISTANT_TEST_MYSQL_URL") {
        Ok(url) => {
            let db = MysqlBackend::connect(&url).await.expect("connect");
            Some(persistant_kv::KvOnRelational::open(db).await.expect("open"))
        }
        Err(_) => {
            assert!(
                std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
                "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
            );
            eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
            None
        }
    }
}
