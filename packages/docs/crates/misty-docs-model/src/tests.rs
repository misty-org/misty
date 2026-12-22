use super::*;

#[test]
fn node_id_uses_fixed_lowercase_hex() {
    let id = NodeId::from_parts(1, 2).unwrap();
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, "\"00000000000000010000000000000002\"");
    assert_eq!(serde_json::from_str::<NodeId>(&json).unwrap(), id);
    assert!(
        "0000000000000001000000000000000A"
            .parse::<NodeId>()
            .is_err()
    );
}
