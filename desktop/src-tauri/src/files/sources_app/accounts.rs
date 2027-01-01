//! Changing an S3, WebDAV or SFTP account that was added. It keeps its id, and with it the tags,
//! syncs and saved tabs that go by that. A secret the person left empty stays the one that is
//! saved, unless the account now has another address: a saved password is never sent to a server it
//! wasn't given for. Nothing is saved until the new details let Misty in.
use super::*;

/// The secrets a changed account signs in with.
fn kept_secrets(
    saved: Secrets,
    was: &BTreeMap<String, String>,
    request: &CloudRequest,
) -> Result<Secrets, String> {
    let address = |options: &BTreeMap<String, String>| {
        let endpoint = options.get("endpoint").map(String::as_str).unwrap_or("");
        endpoint.trim().trim_end_matches('/').to_owned()
    };
    let moved = address(was) != address(&request.options);
    let mut secrets = request.secrets.clone();
    // Only one of the two signs in to SFTP, and the other has no reason to stay.
    let unused = match request.service.as_str() {
        "sftp" if request.options.contains_key("key") => "password",
        "sftp" => "passphrase",
        _ => "",
    };
    secrets.remove(unused);
    for (key, secret) in saved {
        if key == unused || secrets.contains_key(&key) {
            continue;
        }
        if moved {
            return Err(
                "The address is another one now, so write its password or keys again.".into(),
            );
        }
        secrets.insert(key, secret);
    }
    Ok(secrets)
}

/// Whether a place shows other files after a change, and not just the same ones by another way.
fn leads_elsewhere(was: &Origin, now: &Origin) -> bool {
    let place = |origin: &Origin| match origin {
        Origin::Cloud {
            service,
            root,
            options,
            ..
        } => {
            let get = |key: &str| options.get(key).cloned().unwrap_or_default();
            // Without a folder, SFTP opens the home folder of whoever signs in.
            let home = (service == "sftp" && !root.starts_with('/')).then(|| get("user"));
            Some((get("endpoint"), get("bucket"), root.clone(), home))
        }
        Origin::Local { .. } => None,
    };
    place(was) != place(now)
}

pub(super) async fn change(id: SourceId, mut request: CloudRequest) -> Result<Source, String> {
    let named = id.clone();
    let (source, saved) =
        blocking(move || Ok((source_named(&named.0)?, saved_secrets(&named)?))).await?;
    let Origin::Cloud {
        service, options, ..
    } = &source.origin
    else {
        return Err("That place has no account to change.".into());
    };
    if *service != request.service {
        return Err("That place is at another kind of storage.".into());
    }
    request.secrets = kept_secrets(saved.clone(), options, &request)?;
    let account = signed_in(&mut request).await?;
    let changed_source = blocking(move || {
        let sources = sources()?;
        let origin = Origin::Cloud {
            service: request.service,
            account,
            root: request.root,
            options: request.options,
        };
        let elsewhere = leads_elsewhere(&source.origin, &origin);
        let _turn = secrets_turn();
        // The place may have been removed while the new details were tried.
        source_named(&id.0)?;
        save_secrets(&id, &request.secrets)?;
        if let Err(error) = sources.set_origin(&id, request.name.trim(), &origin, elsewhere) {
            let _ = save_secrets(&id, &saved);
            return Err(text(error));
        }
        if source.contents != request.contents {
            sources.set_contents(&id, request.contents).map_err(text)?;
        }
        if elsewhere {
            let _ = misty_core::files::fs::remove_dir_all(copies::opened_dir(&id));
        }
        source_named(&id.0)
    })
    .await?;
    index::changed(&changed_source)?;
    changed();
    Ok(changed_source)
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
