use covalos_browser_bridge::policy::{OriginDecision, OriginPolicy};

#[test]
fn allows_loopback_on_any_port() {
    let policy = OriginPolicy::new();
    for url in [
        "http://localhost",
        "http://localhost:0",
        "http://localhost:3000/path?who=user@host#fragment",
        "https://LOCALHOST:65535",
        "http://127.0.0.1:5173",
        "https://[::1]:8443/",
        "http://[0:0:0:0:0:0:0:1]:80/",
    ] {
        assert_eq!(policy.check(url), OriginDecision::Allowed, "{url}");
    }
}

#[test]
fn blocks_unsafe_urls_even_when_approval_is_attempted() {
    let mut policy = OriginPolicy::new();
    for url in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "data:text/html,hi",
        "blob:http://localhost/id",
        "http://localhost.evil.com",
        "http://LOCALHOST.evil.com.",
        "http://foo.localhost",
        "http://localhost.",
        "http://127.0.0.1.example.com",
        "http://user:pass@localhost:3000",
        "http://localhost@evil.com",
        "http://@localhost",
        "http://local%68ost",
        "http://localhost\t.evil.com",
        "http://localhost\\@evil.com",
        "http:////localhost",
        "http://localhost:65536",
        "http://[::1]evil.com",
        "http://127.1",
        "http://0177.0.0.1",
        "http://0x7f000001",
    ] {
        assert_eq!(policy.check(url), OriginDecision::Blocked, "{url}");
        assert!(!policy.approve(url), "{url}");
    }
}

#[test]
fn scopes_approval_to_scheme_host_and_effective_port() {
    let mut policy = OriginPolicy::new();
    assert_eq!(
        policy.check("https://example.com"),
        OriginDecision::RequiresApproval
    );
    assert!(policy.approve("HTTPS://EXAMPLE.COM:0443/approved"));
    assert_eq!(
        policy.check("https://example.com/other"),
        OriginDecision::Allowed
    );

    for url in [
        "http://example.com:443",
        "https://example.com:444",
        "https://sub.example.com",
        "http://192.0.2.10:3000",
        "http://[2001:db8::1]:3000",
    ] {
        assert_eq!(policy.check(url), OriginDecision::RequiresApproval, "{url}");
    }

    assert!(policy.revoke("https://example.com:443"));
    assert_eq!(
        policy.check("https://example.com"),
        OriginDecision::RequiresApproval
    );
}
