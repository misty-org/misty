pub(crate) fn new_op_id() -> String {
    format!("files-{}", uuid::Uuid::new_v4())
}
