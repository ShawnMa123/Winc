//! `web` 的测试：离线禁用网络拉取、失败归类，以及错误输出里的用户名和密码不外露。

use super::*;

#[test]
fn credentials_in_addresses_are_hidden() {
    assert_eq!(
        redact("curl: (5) bad proxy http://u:p@proxy.corp:8080/ and https://a@b"),
        "curl: (5) bad proxy http://proxy.corp:8080/ and https://b"
    );
    assert_eq!(redact("mail me at a@b.c"), "mail me at a@b.c");
    assert_eq!(
        redact("see https://winc.si/x?a=b@c"),
        "see https://winc.si/x?a=b@c"
    );
    assert_eq!(
        Failure::from_curl(Some(3), "curl: (3) http://u:p@x", false),
        Failure::Other("curl: (3) http://x".to_owned())
    );
}

#[test]
fn offline_build_rejects_all_fetch_calls() {
    assert_eq!(fetch("https://winc.si/", 5, None), Err(Failure::Network));
    assert_eq!(
        fetch_with("https://winc.si/", &["Accept: */*"], 5, Some(1024)),
        Err(Failure::Network)
    );
    assert_eq!(
        fetch_secret(
            "https://api.github.com/",
            &[],
            "Authorization: Bearer test",
            5,
            Some(1024),
        ),
        Err(SecretFailure::Failed(Failure::Network))
    );
}
