// SPDX-License-Identifier: Apache-2.0

use yrs::{ReadTxn, StateVector, TransactionMut, Update, WriteTxn};

pub fn apply_update(
    txn: &mut TransactionMut,
    update: Update,
) -> Result<(), yrs::error::UpdateError> {
    let before = txn.state_vector();
    txn.apply_update(update)?;
    retry_pending(txn, &before)
}

fn retry_pending(
    txn: &mut TransactionMut,
    before: &StateVector,
) -> Result<(), yrs::error::UpdateError> {
    let mut seen = before.clone();
    loop {
        let has_pending = txn.store().pending_update().is_some();
        let now = txn.state_vector();
        if !has_pending || now == seen {
            return Ok(());
        }
        seen = now;
        if let Some(pending) = txn.prune_pending() {
            txn.apply_update(pending)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, Text, Transact};

    fn diff(doc: &Doc, since: &StateVector) -> Vec<u8> {
        doc.transact().encode_state_as_update_v1(since)
    }

    fn decode(bytes: &[u8]) -> Update {
        Update::decode_v1(bytes).unwrap()
    }

    #[test]
    fn a_dependency_cycle_in_a_pending_update_is_integrated_once_its_cause_arrives() {
        let b = Doc::with_client_id(1);
        let a = Doc::with_client_id(2);
        let tb = b.get_or_insert_text("t");
        let ta = a.get_or_insert_text("t");
        tb.insert(&mut b.transact_mut(), 0, "bbb");
        let b0 = diff(&b, &StateVector::default());
        a.transact_mut().apply_update(decode(&b0)).unwrap();
        ta.insert(&mut a.transact_mut(), 0, "a");
        let from_a = diff(&a, &b.transact().state_vector());
        b.transact_mut().apply_update(decode(&from_a)).unwrap();
        let mut sv = StateVector::default();
        sv.set_max(yrs::block::ClientID::new(1), 3);
        tb.insert(&mut b.transact_mut(), 0, "c");
        let cycle = diff(&b, &sv);

        let want = tb.get_string(&b.transact());
        for fixed in [false, true] {
            let peer = Doc::with_client_id(3);
            let t = peer.get_or_insert_text("t");
            for u in [&cycle, &b0] {
                let u = decode(u);
                let mut txn = peer.transact_mut();
                if fixed {
                    apply_update(&mut txn, u).unwrap();
                } else {
                    txn.apply_update(u).unwrap();
                }
            }
            let txn = peer.transact();
            if fixed {
                assert_eq!(t.get_string(&txn), want);
                assert!(txn.store().pending_update().is_none());
            } else {
                assert!(
                    txn.store().pending_update().is_some(),
                    "yrs no longer strands it"
                );
            }
        }
    }
}
