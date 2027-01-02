//! Workspace guard: `serde_json` keeps object keys in insertion order.
//!
//! The sandbox engine turns on `serde_json/preserve_order`, and Cargo feature
//! unification spreads it to every crate built next to it. The workspace enables
//! the feature itself so behaviour does not depend on which crates are built.

#[test]
fn json_objects_keep_insertion_order() {
    let value = serde_json::json!({"zulu": 1, "alpha": 2});

    assert_eq!(
        value.to_string(),
        r#"{"zulu":1,"alpha":2}"#,
        "root Cargo.toml must enable serde_json's `preserve_order`"
    );
}
