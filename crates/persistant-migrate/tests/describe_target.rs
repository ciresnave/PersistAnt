// SPDX-License-Identifier: MIT OR Apache-2.0
//! `describe_target` decides whether a migration run needs `--allow-remote`, and prints the target.
//! It must read a URL the way the driver does, and when it cannot it must say remote and print
//! nothing. Each test below fails on the code without the matching change in `describe_target`.

use persistant_migrate::describe_target;

#[test]
fn local_means_a_loopback_address() {
    for url in [
        "postgres://u@127.example.test/d",
        "postgres://u@127.0.0.1.nip.io/d",
        "mysql://u@127.1/d",
    ] {
        assert!(!describe_target(url).local, "{url}");
    }
    for url in [
        "postgres://u@127.0.0.1/d",
        "postgres://u@127.9.8.7/d",
        "postgres://u@[::1]/d",
    ] {
        assert!(describe_target(url).local, "{url}");
    }
}

#[test]
fn host_and_hostaddr_are_read_as_sqlx_reads_them() {
    assert!(!describe_target("postgres://u@localhost/d?hostaddr=203.0.113.9").local);
    assert!(!describe_target("postgres://u@localhost/d?host=localhost&host=db.example").local);
    assert!(describe_target("postgres://u@db.example/d?host=db.example&host=localhost").local);
    assert!(describe_target("postgres://u@db.example/d?hostaddr=127.0.0.1").local);
    assert!(!describe_target("postgres://u@db.example/d?hostaddr=127.example.test").local);
}

#[test]
fn userinfo_with_unencoded_reserved_characters_is_not_printed() {
    for url in [
        "postgres://app:hunt/er2@db.example/prod",
        "postgres://app:hunter?2@db.example/prod",
        "postgres://app:hunter#2@db.example/prod",
        "mysql://app:99/er2@db.example/prod",
    ] {
        let t = describe_target(url);
        assert!(!t.local, "{url}");
        for secret in ["hunt", "hunter", "er2", "99", "app"] {
            assert!(
                !t.display.contains(secret),
                "{secret} visible for {url}: {}",
                t.display
            );
        }
    }
}

#[test]
fn a_password_in_a_url_with_no_host_is_not_printed() {
    for url in [
        "postgres://app:hunter?2/prod",
        "postgres://app:hunter#2/prod",
        "postgres://app:hunter/2",
        "postgres://app:hunter",
    ] {
        let t = describe_target(url);
        assert_eq!(t.display, "(unreadable URL)", "{url}");
        assert!(!t.local, "{url}");
    }
}

#[test]
fn a_fragment_is_not_printed() {
    let t = describe_target("postgres://u@db.example/d?hostaddr=127.0.0.1#fragsecret");
    assert!(!t.display.contains("fragsecret"), "{}", t.display);
    assert!(t.local);
    let t = describe_target("postgres://u@db.example/d#fragsecret");
    assert_eq!(t.display, "postgres://u@db.example/d");
}

#[test]
fn well_formed_urls_keep_their_display() {
    let t = describe_target("postgres://app:pw@db.example:5432/prod?options=a@b");
    assert_eq!(t.display, "postgres://app@db.example:5432/prod");
    assert!(!t.local);
    let t = describe_target("postgres://db.example:5432/prod?options=a@b");
    assert_eq!(t.display, "postgres://db.example:5432/prod");
    let t = describe_target("postgres://u:p%40ss@h.example/d");
    assert_eq!(t.display, "postgres://u@h.example/d");
}
