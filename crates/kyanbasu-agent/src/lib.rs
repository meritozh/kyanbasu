//! Agent transport and command-line bridge.

#[test]
fn package_name() {
    assert_eq!(env!("CARGO_PKG_NAME"), "kyanbasu-agent");
}
