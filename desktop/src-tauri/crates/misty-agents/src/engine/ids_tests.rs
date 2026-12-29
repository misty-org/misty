use super::*;

#[test]
fn native_ids_make_stable_item_ids() {
    let turn = TurnId::from("t1");
    let a = derive_item_id(&turn, "command", Some("toolu_01ABC"), 3);
    let b = derive_item_id(&turn, "command", Some("toolu_01ABC"), 9);
    assert_eq!(a, b);
    assert_eq!(a.as_str(), "item:t1:command:toolu_01ABC");
}

#[test]
fn items_without_native_ids_use_their_ordinal() {
    let turn = TurnId::from("t1");
    assert_eq!(
        derive_item_id(&turn, "assistant_message", None, 2).as_str(),
        "item:t1:assistant_message:#2"
    );
    assert_eq!(
        derive_item_id(&turn, "assistant_message", Some(""), 2).as_str(),
        "item:t1:assistant_message:#2"
    );
}

#[test]
fn awkward_native_ids_are_hashed() {
    let turn = TurnId::from("t1");
    let id = derive_item_id(&turn, "tool", Some("call:with/slashes and spaces"), 0);
    let key = id.as_str().rsplit(':').next().unwrap();
    assert!(key.starts_with('h'));
    assert_eq!(key.len(), 33);
    assert_eq!(
        id,
        derive_item_id(&turn, "tool", Some("call:with/slashes and spaces"), 5)
    );
    let long = "x".repeat(200);
    assert!(native_key(&long).starts_with('h'));
}

#[test]
fn the_same_native_id_in_two_turns_makes_two_items() {
    let a = derive_item_id(&TurnId::from("t1"), "command", Some("call_1"), 0);
    let b = derive_item_id(&TurnId::from("t2"), "command", Some("call_1"), 0);
    assert_ne!(a, b);
}

#[test]
fn request_ids_are_derived_the_same_way() {
    let turn = TurnId::from("t1");
    assert_eq!(
        derive_request_id(&turn, Some("abc-1"), 0).as_str(),
        "request:t1:abc-1"
    );
    assert_eq!(derive_request_id(&turn, None, 4).as_str(), "request:t1:#4");
}

#[test]
fn ids_serialize_as_plain_strings() {
    assert_eq!(
        serde_json::to_value(ItemId::from("a")).unwrap(),
        serde_json::json!("a")
    );
    let native = NativeRef::Strong("toolu_1".into());
    assert_eq!(
        serde_json::to_value(&native).unwrap(),
        serde_json::json!({ "strength": "strong", "id": "toolu_1" })
    );
    assert!(native.is_strong());
    assert_eq!(native.id(), "toolu_1");
}
