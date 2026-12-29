use pugplay::db::Db;
use pugplay::update::{check, due, newer, newest, version, EVERY, RETRY};

/// As GitHub answers, with everything PugPlay doesn't read left out.
const RELEASES: &str = r#"[
  {"tag_name":"v0.9.0","draft":true,"prerelease":false,"assets":[{"name":"PugPlay_0.9.0_x64-setup.exe"}]},
  {"tag_name":"v0.8.0","draft":false,"prerelease":false,"assets":[]},
  {"tag_name":"nightly","draft":false,"prerelease":true,"assets":[{"name":"PugPlay_1.0.0_x64-setup.exe"}]},
  {"tag_name":"v0.2.0","draft":false,"prerelease":true,"assets":[{"name":"PugPlay_0.2.0_x64-setup.exe"}]},
  {"tag_name":"v0.10.0","draft":false,"prerelease":true,"assets":[{"name":"PugPlay_0.10.0_x64-setup.exe"}]}]"#;

#[test]
fn versions_are_numbers() {
    assert!(version("v0.10.0") > version("0.9.12"));
    for bad in ["", "v1", "1.2", "1.2.3.4", "1.2.x", "1.2.+3", "1.2.3-beta", "<b>1.2.3"] {
        assert_eq!(version(bad), None, "{bad}");
    }
}

#[test]
fn the_newest_release_with_an_installer_counts() {
    assert_eq!(newest(RELEASES.as_bytes()), Some((0, 10, 0)));
    for bad in ["", "{}", "[]", r#"{"message":"rate limit"}"#] {
        assert_eq!(newest(bad.as_bytes()), None);
    }
}

#[test]
fn asks_once_a_day_and_only_tells_about_newer_ones() {
    let db = Db::memory().unwrap();
    assert!(due(&db, 1000) && newer(&db, "0.2.0").is_none());
    check(&db, 1000, &|| Some(RELEASES.into())).unwrap();
    assert!(!due(&db, 1000 + EVERY - 1) && due(&db, 1000 + EVERY) && due(&db, 10));
    assert_eq!(newer(&db, "0.2.0").as_deref(), Some("0.10.0"));
    // Gone once it is installed.
    assert!(newer(&db, "0.10.0").is_none() && newer(&db, "1.0.0").is_none());
    // Failing keeps what is known and tries again sooner.
    check(&db, 5000, &|| None).unwrap();
    assert!(newer(&db, "0.2.0").is_some() && due(&db, 5000 + RETRY));
}
