// SPDX-License-Identifier: MIT OR Apache-2.0
//! Do acknowledged writes survive the server process being killed? Starts its own containers, so it
//! needs Docker and `PERSISTANT_TEST_REDIS_IMAGE` (`redis:8`); without it the test returns at once.
//!
//! This is the death of the **process**. It says nothing about a power cut or an operating system
//! crash, where `appendfsync` decides what reached the disk.

use persistant_kv::KvBackend;
use persistant_redis::{RedisKv, RedisOptions};
use std::process::Command;
use std::time::Duration;

const WRITES: u64 = 500;

fn docker(args: &[&str]) -> String {
    let out = Command::new("docker").args(args).output().unwrap();
    assert!(
        out.status.success(),
        "docker {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// A container that is removed when the test ends, passed or not.
struct Server(String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = Command::new("docker").args(["rm", "-f", &self.0]).output();
    }
}

impl Server {
    fn start(image: &str, name: &str, settings: &[&str]) -> Server {
        let name = format!("persistant-test-{name}-{}", std::process::id());
        let mut args = vec!["run", "-d", "--name", &name, "-p", "127.0.0.1::6379", image];
        args.extend_from_slice(settings);
        docker(&args);
        Server(name)
    }

    /// Open a store, waiting for the server to answer. The port changes when a container restarts.
    async fn open(&self) -> RedisKv {
        let mut last = None;
        for _ in 0..100 {
            let port = docker(&["port", &self.0, "6379/tcp"]);
            let url = format!("redis://{}", port.lines().next().unwrap().trim());
            match RedisKv::open_with(&url, RedisOptions::new().allow_plaintext()).await {
                Ok(kv) => return kv,
                Err(e) => last = Some(e),
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the server did not answer: {last:?}");
    }

    /// Write, kill the server without warning, start it again, and say how many writes are there.
    async fn survivors_of_a_kill(&self) -> u64 {
        let kv = self.open().await;
        for i in 0..WRITES {
            kv.put(&format!("k/{i}"), b"v".to_vec(), None)
                .await
                .unwrap();
        }
        assert_eq!(kv.count("k/").await.unwrap(), WRITES);
        drop(kv);
        docker(&["kill", "--signal", "KILL", &self.0]);
        docker(&["start", &self.0]);
        self.open().await.count("k/").await.unwrap()
    }
}

#[tokio::test]
async fn acknowledged_writes_survive_a_killed_server_only_with_the_append_only_file() {
    let Ok(image) = std::env::var("PERSISTANT_TEST_REDIS_IMAGE") else {
        eprintln!("skipped: PERSISTANT_TEST_REDIS_IMAGE is not set");
        return;
    };
    for fsync in ["always", "everysec"] {
        let server = Server::start(
            &image,
            fsync,
            &["--appendonly", "yes", "--appendfsync", fsync],
        );
        assert_eq!(server.survivors_of_a_kill().await, WRITES, "{fsync}");
    }
    // The control: with nothing written to disk the same kill loses every key.
    let server = Server::start(&image, "nodisk", &["--appendonly", "no", "--save", ""]);
    assert_eq!(server.survivors_of_a_kill().await, 0);
}
