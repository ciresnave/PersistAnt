// SPDX-License-Identifier: MIT OR Apache-2.0
//! The contract test of `rel.bulk_copy`. It lives in the driver, not in
//! `persistant_relational::conformance`, because `COPY` is not part of `RelationalBackend`: it needs a
//! [`PgSession`] transaction.
//!
//! CSV rows are loaded with `COPY FROM STDIN` in two chunks that split a row, among them a value with a
//! comma, quotes and a line break, a NULL and an empty string. A binary `COPY TO STDOUT` of that table
//! is then loaded into a second one. Both tables must hold exactly what was sent. The known-bad
//! controls run the same test with a row left out on the way in, and on the way out. Everything happens
//! in temporary tables of a transaction that is rolled back.

use super::{CopyFormat, CopyIn, CopyOut, Ident, PgSession, TxOptions, one};
use crate::PgBackend;
use futures_core::Stream;
use persistant_core::{CapabilityId, Config, Controls, Reason, Row as MatrixRow, Verdict};
use persistant_relational::conformance::Failure;
use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx, Value};
use std::collections::BTreeMap;
use std::pin::Pin;

const ID: &str = "rel.bulk_copy";

/// A way for the transfer to be wrong, for the known-bad controls.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Defect {
    InDropsARow,
    OutDropsARow,
}

fn expected() -> Vec<(i64, Value)> {
    vec![
        (1, Value::Text("plain".into())),
        (2, Value::Text("a,b \"q\"\nsecond line".into())),
        (3, Value::Null),
        (4, Value::Text(String::new())),
    ]
}

async fn holds<T: RelationalTx>(tx: &mut T, table: &str) -> Result<(), Failure> {
    let rows = tx
        .query(&format!("SELECT id, t FROM {table} ORDER BY id"), &[])
        .await?;
    let got: Vec<Vec<Value>> = rows.into_iter().map(|r| r.values).collect();
    let want: Vec<Vec<Value>> = expected()
        .into_iter()
        .map(|(id, t)| vec![Value::Int(id), t])
        .collect();
    if got == want {
        Ok(())
    } else {
        Err(Failure::Wrong(format!(
            "{table} holds {got:?}, not {want:?}"
        )))
    }
}

async fn run(session: &mut PgSession, defect: Option<Defect>) -> Result<(), Failure> {
    let a = Ident::new("persistant_rel_copy_a")?;
    let b = Ident::new("persistant_rel_copy_b")?;
    let mut tx = session
        .begin(TxOptions::new(Isolation::ReadCommitted))
        .await?;
    for t in [&a, &b] {
        let create = format!(
            "CREATE TEMPORARY TABLE {} (id BIGINT NOT NULL, t TEXT) ON COMMIT DROP",
            t.as_sql()
        );
        tx.execute(&create, &[]).await?;
    }

    let mut sink = tx
        .copy_in(&CopyIn::table(&a).format(CopyFormat::Csv))
        .await?;
    sink.send("1,plain\n2,\"a,b \"\"q\"\"\nsec").await?;
    sink.send("ond line\"\n3,\n").await?;
    if defect != Some(Defect::InDropsARow) {
        sink.send("4,\"\"\n").await?;
    }
    sink.finish().await?;
    holds(&mut tx, a.as_sql()).await?;

    let source = if defect == Some(Defect::OutDropsARow) {
        CopyOut::query("SELECT * FROM {0} WHERE id < 4", &[one(&a)])?
    } else {
        CopyOut::table(&a)
    };
    let mut data = Vec::new();
    {
        let mut out = tx.copy_out(&source.format(CopyFormat::Binary)).await?;
        while let Some(chunk) = std::future::poll_fn(|cx| Pin::new(&mut out).poll_next(cx)).await {
            data.extend_from_slice(&chunk?);
        }
    }
    let mut sink = tx
        .copy_in(&CopyIn::table(&b).format(CopyFormat::Binary))
        .await?;
    sink.send(&data).await?;
    sink.finish().await?;
    holds(&mut tx, b.as_sql()).await?;

    tx.rollback().await?;
    Ok(())
}

/// Run the `rel.bulk_copy` test on `session` and return its matrix row, keyed by the server `db` is
/// connected to (`session` must be a connection to that same server).
///
/// The row is **on** only if the transfer was exact and both known-bad controls were caught. `config`
/// is the facts a gate can read for this target; `metadata` is copied into the row.
pub async fn certify_bulk_copy(
    db: &PgBackend,
    session: &mut PgSession,
    config: &Config,
    metadata: &Config,
) -> MatrixRow {
    let result = run(session, None).await;
    let positive_passed = !matches!(
        &result,
        Err(Failure::Backend(
            RelError::Unsupported(_) | RelError::Unavailable(_)
        ))
    );
    let mut known_bad_failed = true;
    for d in [Defect::InDropsARow, Defect::OutDropsARow] {
        if !matches!(run(session, Some(d)).await, Err(Failure::Wrong(_))) {
            known_bad_failed = false;
        }
    }
    let controls = Controls {
        positive_passed,
        known_bad_failed,
    };
    let id = CapabilityId::new(ID).expect("leaf id is valid");
    let metadata = metadata.clone().with("test", format!("rel::{ID}"));
    let off = |reason: Reason, note: String| MatrixRow {
        subject_kind: "capability".to_string(),
        subject: id.clone(),
        backend: db.backend().to_string(),
        version: db.version().to_string(),
        config: config.clone(),
        enabled: false,
        reason: Some(reason),
        metadata: metadata.clone(),
        note: note.replace(['\t', '\n'], " "),
        extra: BTreeMap::new(),
    };
    match result {
        Ok(()) if positive_passed && known_bad_failed => Verdict::Exact
            .into_row(
                id.clone(),
                db.backend(),
                db.version(),
                config.clone(),
                metadata.clone(),
                controls,
            )
            .expect("both controls hold"),
        Ok(()) => off(
            Reason::Untested,
            format!("controls did not hold: {controls:?}"),
        ),
        Err(Failure::Wrong(m)) => off(Reason::Wrong, m),
        Err(Failure::Backend(e)) => off(Reason::Missing, e.to_string()),
    }
}
