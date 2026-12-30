use super::*;

#[test]
fn a_program_is_named_by_its_agent_account_and_thread() {
    let key = session_key("ana", "chat-1", "claude");
    assert_eq!(key, "claude\nana\nchat-1\ntickets");
    assert_eq!(thread_of(&key), "claude\nana\nchat-1");
}
