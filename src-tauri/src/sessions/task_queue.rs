//! Durable idempotent `task_execution_queue` backed by `misty.db` `EventSink`.
//!
//! Guarantees:
//! - Never conflates thread/terminal creation with execution start (`queued` -> `claimed`
//!   -> `session_bound` -> `invoked` -> `running`).
//! - Deduplicates repeated dispatches via `idempotency_key` + `command_receipts`.
//! - Supports multiple concurrent agents on the same task & checkout.










#[cfg(test)]
mod tests {
    

}
