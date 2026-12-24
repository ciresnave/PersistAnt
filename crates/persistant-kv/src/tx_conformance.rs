// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `kv.in_relational_transaction` test (`docs/DESIGN-KV-IN-RELATIONAL-TX.md`): key-value
//! operations run inside the caller's relational transaction commit and roll back with it.
//!
//! [`certify`] runs the check on the target, on a correct in-memory reference (the positive control)
//! and on that reference with each `TxDefect` (the known-bad controls). The row is **on** only
//! when the target passed and every control behaved.
//!
//! The reads "from outside" are made while the transaction is open, through the store's own
//! autocommit calls, so they use another connection. A SQLite `:memory:` store cannot do that.

use crate::{BatchOp, KvBackend, KvError, KvOnRelational, KvTransaction, KvTxError};
use persistant_core::{CapabilityId, Config, Controls, Reason, Row, Verdict};
use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ID: &str = "kv.in_relational_transaction";
const TTL: Duration = Duration::from_millis(100);
const SLEEP: Duration = Duration::from_millis(300);

/// Why the check did not pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The store returned something other than the contract says.
    Wrong(String),
    /// The store could not perform an operation the test needs.
    Backend(String),
}

impl From<KvError> for Failure {
    fn from(e: KvError) -> Self {
        Failure::Backend(e.to_string())
    }
}

impl From<RelError> for Failure {
    fn from(e: RelError) -> Self {
        Failure::Backend(e.to_string())
    }
}

impl From<KvTxError> for Failure {
    fn from(e: KvTxError) -> Self {
        Failure::Backend(e.to_string())
    }
}

/// What the test drives: transactions, the operations inside one, and a read and a delete outside.
trait Joined {
    type Tx<'a>
    where
        Self: 'a;
    async fn begin(&self) -> Result<Self::Tx<'_>, Failure>;
    async fn commit<'a>(&'a self, tx: Self::Tx<'a>) -> Result<(), Failure>;
    async fn rollback<'a>(&'a self, tx: Self::Tx<'a>) -> Result<(), Failure>;
    async fn get_in(&self, tx: &mut Self::Tx<'_>, k: &str) -> Result<Option<Vec<u8>>, Failure>;
    async fn put_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        v: &[u8],
        ttl: Option<Duration>,
    ) -> Result<(), Failure>;
    async fn delete_in(&self, tx: &mut Self::Tx<'_>, k: &str) -> Result<(), Failure>;
    async fn put_if_absent_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        v: &[u8],
    ) -> Result<bool, Failure>;
    async fn cas_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        expected: &[u8],
        new: &[u8],
    ) -> Result<bool, Failure>;
    async fn cad_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        expected: &[u8],
    ) -> Result<bool, Failure>;
    async fn batch_in(&self, tx: &mut Self::Tx<'_>, ops: &[BatchOp]) -> Result<bool, Failure>;
    async fn scan_in(&self, tx: &mut Self::Tx<'_>, prefix: &str) -> Result<Vec<String>, Failure>;
    async fn outside_get(&self, k: &str) -> Result<Option<Vec<u8>>, Failure>;
    async fn outside_put(&self, k: &str, v: &[u8]) -> Result<(), Failure>;
    async fn outside_delete(&self, k: &str) -> Result<(), Failure>;
}

impl<R: RelationalBackend + 'static> Joined for KvOnRelational<R> {
    type Tx<'a> = R::Tx<'a>;

    async fn begin(&self) -> Result<Self::Tx<'_>, Failure> {
        Ok(self
            .backend_handle()
            .begin(Isolation::ReadCommitted)
            .await?)
    }
    async fn commit<'a>(&'a self, tx: Self::Tx<'a>) -> Result<(), Failure> {
        Ok(tx.commit().await?)
    }
    async fn rollback<'a>(&'a self, tx: Self::Tx<'a>) -> Result<(), Failure> {
        Ok(tx.rollback().await?)
    }
    async fn get_in(&self, tx: &mut Self::Tx<'_>, k: &str) -> Result<Option<Vec<u8>>, Failure> {
        Ok(self.within(tx).get(k).await?)
    }
    async fn put_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        v: &[u8],
        ttl: Option<Duration>,
    ) -> Result<(), Failure> {
        Ok(self.within(tx).put(k, v.to_vec(), ttl).await?)
    }
    async fn delete_in(&self, tx: &mut Self::Tx<'_>, k: &str) -> Result<(), Failure> {
        Ok(self.within(tx).delete(k).await?)
    }
    async fn put_if_absent_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        v: &[u8],
    ) -> Result<bool, Failure> {
        Ok(self.within(tx).put_if_absent(k, v.to_vec(), None).await?)
    }
    async fn cas_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        expected: &[u8],
        new: &[u8],
    ) -> Result<bool, Failure> {
        Ok(self
            .within(tx)
            .compare_and_swap(k, expected, new.to_vec(), None)
            .await?)
    }
    async fn cad_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        expected: &[u8],
    ) -> Result<bool, Failure> {
        Ok(self.within(tx).compare_and_delete(k, expected).await?)
    }
    async fn batch_in(&self, tx: &mut Self::Tx<'_>, ops: &[BatchOp]) -> Result<bool, Failure> {
        Ok(self.within(tx).batch(ops).await?)
    }
    async fn scan_in(&self, tx: &mut Self::Tx<'_>, prefix: &str) -> Result<Vec<String>, Failure> {
        let page = self.within(tx).ordered_scan(prefix, None, 1000).await?;
        let values = self
            .within(tx)
            .ordered_scan_values(prefix, None, 1000)
            .await?;
        let keys = page.keys.clone();
        expect(
            values
                .entries
                .iter()
                .map(|(k, _)| k.clone())
                .collect::<Vec<_>>(),
            keys.clone(),
            "ordered_scan_values_in names the keys ordered_scan_in does",
        )?;
        Ok(keys)
    }
    async fn outside_get(&self, k: &str) -> Result<Option<Vec<u8>>, Failure> {
        Ok(KvBackend::get(self, k).await?)
    }
    async fn outside_put(&self, k: &str, v: &[u8]) -> Result<(), Failure> {
        Ok(KvBackend::put(self, k, v.to_vec(), None).await?)
    }
    async fn outside_delete(&self, k: &str) -> Result<(), Failure> {
        Ok(KvBackend::delete(self, k).await?)
    }
}

/// A defect injected into the reference: each is a way a real adapter could be wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TxDefect {
    /// Writes inside the transaction are applied at once, outside it.
    Autocommit,
    /// Reads inside the transaction do not see its own writes.
    NoLocalVisibility,
    /// Rollback applies the writes.
    SwallowedRollback,
    /// A batch that fails a precondition leaves the writes it made before the failure.
    PartialBatch,
    /// A scan inside the transaction shows only committed rows.
    ScanIgnoresTransaction,
}

const DEFECTS: [TxDefect; 5] = [
    TxDefect::PartialBatch,
    TxDefect::ScanIgnoresTransaction,
    TxDefect::Autocommit,
    TxDefect::NoLocalVisibility,
    TxDefect::SwallowedRollback,
];

type Entry = (Vec<u8>, Option<Instant>);

fn live(e: Option<&Entry>) -> Option<Vec<u8>> {
    e.filter(|(_, until)| until.is_none_or(|u| u > Instant::now()))
        .map(|(v, _)| v.clone())
}

#[derive(Default)]
struct Reference {
    committed: Mutex<BTreeMap<String, Entry>>,
    defect: Option<TxDefect>,
}

/// The writes of one reference transaction; `None` is a delete.
#[derive(Default, Clone)]
struct Pending(BTreeMap<String, Option<Entry>>);

impl Reference {
    fn committed(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Entry>> {
        self.committed.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn read(&self, tx: &Pending, k: &str) -> Option<Vec<u8>> {
        if self.defect != Some(TxDefect::NoLocalVisibility)
            && let Some(w) = tx.0.get(k)
        {
            return live(w.as_ref());
        }
        live(self.committed().get(k))
    }
    fn apply(&self, k: String, w: Option<Entry>) {
        match w {
            Some(e) => self.committed().insert(k, e),
            None => self.committed().remove(&k),
        };
    }
    fn write(&self, tx: &mut Pending, k: &str, w: Option<Entry>) {
        if self.defect == Some(TxDefect::Autocommit) {
            self.apply(k.to_string(), w);
        } else {
            tx.0.insert(k.to_string(), w);
        }
    }
}

impl Joined for Reference {
    type Tx<'a> = Pending;

    async fn begin(&self) -> Result<Pending, Failure> {
        Ok(Pending::default())
    }
    async fn commit<'a>(&'a self, tx: Self::Tx<'a>) -> Result<(), Failure> {
        for (k, w) in tx.0 {
            self.apply(k, w);
        }
        Ok(())
    }
    async fn rollback<'a>(&'a self, tx: Self::Tx<'a>) -> Result<(), Failure> {
        if self.defect == Some(TxDefect::SwallowedRollback) {
            return self.commit(tx).await;
        }
        Ok(())
    }
    async fn get_in(&self, tx: &mut Self::Tx<'_>, k: &str) -> Result<Option<Vec<u8>>, Failure> {
        Ok(self.read(tx, k))
    }
    async fn put_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        v: &[u8],
        ttl: Option<Duration>,
    ) -> Result<(), Failure> {
        self.write(tx, k, Some((v.to_vec(), ttl.map(|t| Instant::now() + t))));
        Ok(())
    }
    async fn delete_in(&self, tx: &mut Self::Tx<'_>, k: &str) -> Result<(), Failure> {
        self.write(tx, k, None);
        Ok(())
    }
    async fn put_if_absent_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        v: &[u8],
    ) -> Result<bool, Failure> {
        let won = self.read(tx, k).is_none();
        if won {
            self.write(tx, k, Some((v.to_vec(), None)));
        }
        Ok(won)
    }
    async fn cas_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        expected: &[u8],
        new: &[u8],
    ) -> Result<bool, Failure> {
        let hit = self.read(tx, k).as_deref() == Some(expected);
        if hit {
            self.write(tx, k, Some((new.to_vec(), None)));
        }
        Ok(hit)
    }
    async fn cad_in(
        &self,
        tx: &mut Self::Tx<'_>,
        k: &str,
        expected: &[u8],
    ) -> Result<bool, Failure> {
        let hit = self.read(tx, k).as_deref() == Some(expected);
        if hit {
            self.write(tx, k, None);
        }
        Ok(hit)
    }
    async fn batch_in(&self, tx: &mut Self::Tx<'_>, ops: &[BatchOp]) -> Result<bool, Failure> {
        let before = tx.clone();
        let mut applied = true;
        for op in ops {
            match op {
                BatchOp::Put { key, value, ttl } => self.write(
                    tx,
                    key,
                    Some((value.clone(), ttl.map(|t| Instant::now() + t))),
                ),
                BatchOp::Delete { key } | BatchOp::DeleteErased { key } => {
                    self.write(tx, key, None);
                }
                BatchOp::Require { key, expected } => {
                    if self.read(tx, key) != *expected {
                        applied = false;
                        break;
                    }
                }
            }
        }
        if !applied && self.defect != Some(TxDefect::PartialBatch) {
            *tx = before;
        }
        Ok(applied)
    }
    async fn scan_in(&self, tx: &mut Self::Tx<'_>, prefix: &str) -> Result<Vec<String>, Failure> {
        let mut seen: BTreeMap<String, Option<Vec<u8>>> = self
            .committed()
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(k, e)| (k.clone(), live(Some(e))))
            .collect();
        if self.defect != Some(TxDefect::ScanIgnoresTransaction) {
            for (k, w) in tx.0.iter().filter(|(k, _)| k.starts_with(prefix)) {
                seen.insert(k.clone(), live(w.as_ref()));
            }
        }
        Ok(seen.into_iter().filter_map(|(k, v)| v.map(|_| k)).collect())
    }
    async fn outside_get(&self, k: &str) -> Result<Option<Vec<u8>>, Failure> {
        Ok(live(self.committed().get(k)))
    }
    async fn outside_put(&self, k: &str, v: &[u8]) -> Result<(), Failure> {
        self.apply(k.to_string(), Some((v.to_vec(), None)));
        Ok(())
    }
    async fn outside_delete(&self, k: &str) -> Result<(), Failure> {
        self.apply(k.to_string(), None);
        Ok(())
    }
}

fn expect<T: PartialEq + std::fmt::Debug>(got: T, want: T, what: &str) -> Result<(), Failure> {
    if got == want {
        Ok(())
    } else {
        Err(Failure::Wrong(format!(
            "{what}: got {got:?}, want {want:?}"
        )))
    }
}

fn some(v: &[u8]) -> Option<Vec<u8>> {
    Some(v.to_vec())
}

/// The keys the test writes: three seeded outside before the transaction, two created inside it.
const SEEDED: [&str; 3] = ["swap", "drop", "keep"];
const CREATED: [&str; 2] = ["new", "claimed"];

fn key(name: &str) -> String {
    format!("persistant-conformance/{ID}/{name}")
}

async fn reset<J: Joined>(j: &J) -> Result<(), Failure> {
    for name in CREATED {
        j.outside_delete(&key(name)).await?;
    }
    for name in SEEDED {
        j.outside_put(&key(name), b"seed").await?;
    }
    Ok(())
}

async fn outside_is_untouched<J: Joined>(j: &J, when: &str) -> Result<(), Failure> {
    for name in SEEDED {
        expect(
            j.outside_get(&key(name)).await?,
            some(b"seed"),
            &format!("{when}: {name} from outside"),
        )?;
    }
    for name in CREATED {
        expect(
            j.outside_get(&key(name)).await?,
            None,
            &format!("{when}: {name} from outside"),
        )?;
    }
    Ok(())
}

/// Every operation inside `tx`, each result and the transaction's own view checked.
async fn operations<'a, J: Joined>(j: &'a J, tx: &mut J::Tx<'a>) -> Result<(), Failure> {
    let [swap, drop_, keep] = SEEDED.map(key);
    let [new, claimed] = CREATED.map(key);

    expect(
        j.get_in(tx, &keep).await?,
        some(b"seed"),
        "get a committed key",
    )?;
    j.put_in(tx, &new, b"n1", None).await?;
    expect(j.get_in(tx, &new).await?, some(b"n1"), "get after put")?;

    expect(
        j.put_if_absent_in(tx, &claimed, b"c1").await?,
        true,
        "claim a free key",
    )?;
    expect(
        j.put_if_absent_in(tx, &claimed, b"c2").await?,
        false,
        "claim it again",
    )?;
    expect(
        j.put_if_absent_in(tx, &keep, b"c3").await?,
        false,
        "claim a committed key",
    )?;
    expect(
        j.get_in(tx, &claimed).await?,
        some(b"c1"),
        "the first claim stands",
    )?;

    expect(
        j.cas_in(tx, &swap, b"other", b"s1").await?,
        false,
        "swap, wrong expected",
    )?;
    expect(j.cas_in(tx, &swap, b"seed", b"s2").await?, true, "swap")?;
    expect(j.get_in(tx, &swap).await?, some(b"s2"), "get after swap")?;

    expect(
        j.cad_in(tx, &drop_, b"other").await?,
        false,
        "compare-and-delete, wrong expected",
    )?;
    expect(
        j.cad_in(tx, &drop_, b"seed").await?,
        true,
        "compare-and-delete",
    )?;
    expect(
        j.get_in(tx, &drop_).await?,
        None,
        "get after compare-and-delete",
    )?;

    j.delete_in(tx, &keep).await?;
    expect(j.get_in(tx, &keep).await?, None, "get after delete")?;
    Ok(())
}

const SCAN_KEYS: [&str; 3] = ["scan-1", "scan-2", "scan-seed"];

/// `batch` and the scans inside a transaction: a failed batch leaves the transaction as it was,
/// the scans see the transaction's own rows, and none of it is visible outside until commit.
async fn batch_and_scan<J: Joined>(j: &J) -> Result<(), Failure> {
    let [one, two, seeded] = SCAN_KEYS.map(key);
    let three = key("scan-3");
    let prefix = key("scan-");
    for k in [&one, &two, &three] {
        j.outside_delete(k).await?;
    }
    j.outside_put(&seeded, b"seed").await?;
    let put = |k: &String, v: &[u8]| BatchOp::Put {
        key: k.clone(),
        value: v.to_vec(),
        ttl: None,
    };
    let require = |k: &String, v: Option<&[u8]>| BatchOp::Require {
        key: k.clone(),
        expected: v.map(<[u8]>::to_vec),
    };
    for commit in [false, true] {
        let mut tx = j.begin().await?;
        expect(
            j.batch_in(
                &mut tx,
                &[
                    put(&one, b"1"),
                    require(&seeded, Some(b"seed")),
                    put(&two, b"2"),
                ],
            )
            .await?,
            true,
            "a batch whose precondition holds",
        )?;
        expect(
            j.batch_in(&mut tx, &[put(&three, b"3"), require(&one, Some(b"wrong"))])
                .await?,
            false,
            "a batch whose precondition fails",
        )?;
        expect(
            j.get_in(&mut tx, &three).await?,
            None,
            "a failed batch leaves no write behind",
        )?;
        expect(
            j.get_in(&mut tx, &one).await?,
            some(b"1"),
            "an earlier batch of the transaction stands",
        )?;
        expect(
            j.scan_in(&mut tx, &prefix).await?,
            vec![one.clone(), two.clone(), seeded.clone()],
            "a scan inside the transaction",
        )?;
        j.batch_in(&mut tx, &[BatchOp::Delete { key: two.clone() }])
            .await?;
        expect(
            j.scan_in(&mut tx, &prefix).await?,
            vec![one.clone(), seeded.clone()],
            "a scan after a batch delete",
        )?;
        expect(
            j.outside_get(&one).await?,
            None,
            "a batched put from outside, before the end",
        )?;
        if commit {
            j.commit(tx).await?;
            expect(
                j.outside_get(&one).await?,
                some(b"1"),
                "a batched put after commit",
            )?;
            expect(
                j.outside_get(&two).await?,
                None,
                "a batched delete after commit",
            )?;
        } else {
            j.rollback(tx).await?;
            expect(
                j.outside_get(&one).await?,
                None,
                "a batched put after rollback",
            )?;
        }
    }
    Ok(())
}

async fn run<J: Joined>(j: &J) -> Result<(), Failure> {
    // Rolled back: seen inside, never outside.
    reset(j).await?;
    let mut tx = j.begin().await?;
    operations(j, &mut tx).await?;
    outside_is_untouched(j, "before rollback").await?;
    j.rollback(tx).await?;
    outside_is_untouched(j, "after rollback").await?;

    // Dropped without commit: the same.
    let mut tx = j.begin().await?;
    operations(j, &mut tx).await?;
    drop(tx);
    outside_is_untouched(j, "after a dropped transaction").await?;

    // Committed: everything lands together.
    let mut tx = j.begin().await?;
    operations(j, &mut tx).await?;
    j.commit(tx).await?;
    let [swap, drop_, keep] = SEEDED.map(key);
    let [new, claimed] = CREATED.map(key);
    for (k, want, what) in [
        (&swap, some(b"s2"), "swap"),
        (&drop_, None, "drop"),
        (&keep, None, "keep"),
        (&new, some(b"n1"), "new"),
        (&claimed, some(b"c1"), "claimed"),
    ] {
        expect(
            j.outside_get(k).await?,
            want,
            &format!("after commit: {what}"),
        )?;
    }

    // Expiry is judged as of each statement, not as of the transaction's start.
    let mut tx = j.begin().await?;
    j.put_in(&mut tx, &new, b"brief", Some(TTL)).await?;
    std::thread::sleep(SLEEP);
    expect(
        j.get_in(&mut tx, &new).await?,
        None,
        "an expired key inside the transaction",
    )?;
    j.rollback(tx).await?;

    batch_and_scan(j).await?;
    Ok(())
}

async fn cleanup<J: Joined>(j: &J) {
    for name in SEEDED.iter().chain(CREATED.iter()) {
        let _ = j.outside_delete(&key(name)).await;
    }
    for name in SCAN_KEYS.iter().chain(["scan-3"].iter()) {
        let _ = j.outside_delete(&key(name)).await;
    }
}

/// Certify `kv.in_relational_transaction` for `target` and return its row.
pub async fn certify<R: RelationalBackend + 'static>(
    target: &KvOnRelational<R>,
    config: &Config,
    env: &Config,
) -> Row {
    let positive_passed = run(&Reference::default()).await.is_ok();
    let mut known_bad_failed = true;
    for d in DEFECTS {
        let bad = Reference {
            defect: Some(d),
            ..Default::default()
        };
        if run(&bad).await.is_ok() {
            known_bad_failed = false;
        }
    }
    let controls = Controls {
        positive_passed,
        known_bad_failed,
    };
    let metadata = env.clone().with("test", format!("tx::{ID}"));
    let id = CapabilityId::new(ID).expect("valid id");
    let backend = KvBackend::backend(target);
    let version = KvBackend::version(target);
    let off = |reason: Reason, note: String| Row {
        subject_kind: "capability".to_string(),
        subject: id.clone(),
        backend: backend.to_string(),
        version: version.to_string(),
        config: config.clone(),
        enabled: false,
        reason: Some(reason),
        metadata: metadata.clone(),
        note: note.replace(['\t', '\n'], " "),
        extra: BTreeMap::new(),
    };
    let result = run(target).await;
    cleanup(target).await;
    match result {
        Ok(()) if positive_passed && known_bad_failed => Verdict::Exact
            .into_row(
                id.clone(),
                backend,
                version,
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
        Err(Failure::Backend(m)) => off(Reason::Missing, m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_reference_passes() {
        assert_eq!(run(&Reference::default()).await, Ok(()));
    }

    #[tokio::test]
    async fn every_defect_is_caught_as_wrong() {
        for d in DEFECTS {
            let bad = Reference {
                defect: Some(d),
                ..Default::default()
            };
            let got = run(&bad).await;
            assert!(matches!(got, Err(Failure::Wrong(_))), "{d:?}: {got:?}");
        }
    }
}

#[cfg(test)]
mod mutation_survivor_tests {
    use super::*;

    #[test]
    fn a_future_expiry_is_live_and_a_past_one_is_not() {
        let now = Instant::now();
        let hour = Duration::from_secs(3600);
        let live_entry: Entry = (b"v".to_vec(), Some(now + hour));
        assert_eq!(live(Some(&live_entry)), Some(b"v".to_vec()));
        let forever: Entry = (b"v".to_vec(), None);
        assert_eq!(live(Some(&forever)), Some(b"v".to_vec()));
        let gone: Entry = (b"v".to_vec(), Some(now - Duration::from_millis(1)));
        assert_eq!(live(Some(&gone)), None);
        assert_eq!(live(None), None);
    }

    #[tokio::test]
    async fn the_reference_keeps_a_time_to_live_in_the_future_and_deletes_from_outside() {
        let r = Reference::default();
        let hour = Duration::from_secs(3600);
        let mut tx = r.begin().await.unwrap();
        r.put_in(&mut tx, "a", b"1", Some(hour)).await.unwrap();
        assert_eq!(r.get_in(&mut tx, "a").await.unwrap(), Some(b"1".to_vec()));
        assert!(
            r.batch_in(
                &mut tx,
                &[
                    BatchOp::put("b", b"2".to_vec()),
                    BatchOp::Put {
                        key: "c".to_string(),
                        value: b"3".to_vec(),
                        ttl: Some(hour),
                    }
                ],
            )
            .await
            .unwrap()
        );
        assert_eq!(r.get_in(&mut tx, "c").await.unwrap(), Some(b"3".to_vec()));
        r.commit(tx).await.unwrap();
        assert_eq!(r.outside_get("a").await.unwrap(), Some(b"1".to_vec()));
        assert_eq!(r.outside_get("c").await.unwrap(), Some(b"3".to_vec()));
        r.outside_delete("a").await.unwrap();
        assert_eq!(r.outside_get("a").await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_outside_check_notices_a_changed_seed_and_a_created_key() {
        let r = Reference::default();
        reset(&r).await.unwrap();
        assert_eq!(outside_is_untouched(&r, "start").await, Ok(()));
        r.outside_put(&key(SEEDED[0]), b"changed").await.unwrap();
        assert!(matches!(
            outside_is_untouched(&r, "seed changed").await,
            Err(Failure::Wrong(_))
        ));
        reset(&r).await.unwrap();
        r.outside_put(&key(CREATED[0]), b"early").await.unwrap();
        assert!(matches!(
            outside_is_untouched(&r, "created early").await,
            Err(Failure::Wrong(_))
        ));
    }

    #[tokio::test]
    async fn cleanup_removes_what_a_run_leaves() {
        let r = Reference::default();
        reset(&r).await.unwrap();
        r.outside_put(&key(CREATED[0]), b"x").await.unwrap();
        r.outside_put(&key(SCAN_KEYS[0]), b"x").await.unwrap();
        r.outside_put(&key("scan-3"), b"x").await.unwrap();
        cleanup(&r).await;
        for name in SEEDED.iter().chain(CREATED.iter()).chain(SCAN_KEYS.iter()) {
            assert_eq!(r.outside_get(&key(name)).await.unwrap(), None, "{name}");
        }
        assert_eq!(r.outside_get(&key("scan-3")).await.unwrap(), None);
    }
}
