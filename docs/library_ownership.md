# Personal and shared Libraries

Part of the [Misty product direction](product_direction.md). This is a proposed storage, sharing and migration contract for the [agent environment](agent_environments.md) and both clients.

## The promise

A person should always be able to answer three questions before saving or sharing something. **Where will it live? Who can see it? Will future edits follow it?**

My Library belongs to one account on one server. Each Space has its own Library. An agent can create an item on someone's behalf, but owning or installing the agent gives no authority over that item. A global Library screen is an authorized view across these locations. There is no global bucket with a common membership.

| Object | Authoritative home | Default audience | What makes it visible elsewhere |
| --- | --- | --- | --- |
| Thread output | The versioned thread folder, including `outputs/` | People authorized to read that thread | A deliberate save, copy or approved handoff |
| Attachment | Its message and conversation | The message audience | A separate share or save where allowed |
| Personal artifact | My Library | Owner only | A revocable grant or an independent copy |
| Space artifact | That Space's Library | Existing Space-wide read rules until a narrower audience is explicitly supported | An authorized grant or export. Existing write access alone does not authorize external sharing |
| Shared with me, Recent, Starred, agent and project filters | Views of existing IDs | Original checks on every read | These views never own files or expand access |
| Connector result | The source service and its binding | Only a destination permitted to receive those results | Explicit export if the source and destination policies permit it |

## User flows

**Output → Save.** Keep a new output in the thread until someone chooses Save to Library or a previously approved publishing rule applies. The picker shows the exact destination and audience. A personal thread suggests My Library. A shared conversation suggests the current Space only if the audience is compatible. An agent in a Space cannot choose the requester's private Library on its own.

**Private Space work → Publish.** A Single, restricted channel or group may have fewer readers than the Space Library. The picker should say “Everyone in Daybreak can read this copy.” Require an authorized person to review this expansion. If publishing is forbidden, explain why. Do not silently export Space data into My Library as a fallback.

**Share → Link.** The owner retains the original. Start with authenticated, named recipients and read-only access. A live link follows the current version. A pinned link follows one version and still checks authorization. Neither grants earlier history, related messages, the rest of the folder or an agent's context. A recipient cannot re-share by default. Revocation stops future access to the original. It cannot recall bytes already downloaded.

**Share → Send a copy.** Copy the chosen immutable version into the destination. Require source read and export rights, destination create rights, sufficient quota, and confirmation of the resulting audience. The new artifact has a new ID, version 1 and independent history. The source remains unchanged. A private source path, prompt, thread title or owner-only metadata must not appear in the destination. Later source edits, deletion and grant revocation do not change the authorized copy.

**Shared work → Continue elsewhere.** Select individual messages, outputs or a reviewed summary. Show the destination's audience and a preview. Create a new thread there and resolve its own environment. Exclude the original session, hidden messages, memory, raw tool logs, credentials and folder history. If only a link was shared, do not embed private content in a preview for people who cannot open it.

**Worked example.** Maya saves poster v3 in My Library and sends a copy to Daybreak. Daybreak owns v1 of its copy. Maya changes her original to v4. Sam sees Daybreak v1. If Maya explicitly shares a live link with Leo, Leo sees v4 until the grant is revoked. Daybreak's agent can use the Daybreak copy when authorized. Leo's personal grant does not let a shared agent use Maya's original.

## Storage proposal

Reuse Space-backed artifact versions, uploads and collaborative editing. Introduce a personal scope provisioned internally for each account. A personal scope may use the existing Space storage key if the isolation checks below hold. It is never a joinable or discoverable community.

| Proposed record | Key fields and invariants |
| --- | --- |
| Workspace | Stable ID, kind personal or shared, owner, lifecycle. At most one active personal scope per account per deployment. Provision idempotently under concurrent sign-ins |
| Library | Stable ID, workspace ID, quota policy. One default Library per workspace. Initially map an existing Space directly to its Library without moving blobs |
| Artifact and version | Single owning Library, immutable version ID, content reference, author, optional installation and thread provenance, current revision. Start from the existing Space artifact and version records |
| Share grant | Artifact ID, principal, read or edit, live or pinned version, issuer, expiration, revocation and generation. All reads resolve the owning scope first |
| Copy operation | Actor, source version, destination, idempotency key, audience confirmation, result artifact ID. Record provenance privately only where both policies permit it |
| Personal view | Account, item ID, state such as star or recently opened. Joining this table never bypasses access checks |

**Personal scope safeguards.** Enforce the kind in the database and every server path that admits members, transfers ownership, issues invites, lists public Spaces, publishes presence, provisions default channels, starts orchestrators, exports account data or applies billing. Existing Space roles and public grants must not reach a personal scope. If the existing Space machinery cannot enforce this, use a separate owner record pointing at the same version and blob services. Do not add exceptions to the ordinary Space membership checks to make global search work.

**Human DMs and groups.** Conversations own their attachments independently of any member’s personal Library. Before adding someone, explain that new human members see the entire group history, including messages, reactions, shared attachments and agent outputs. A link to a separately protected item still requires access. Each participant may save a permitted copy to their own Library. Agent context starts at the point of invitation unless earlier material is explicitly shared.

**Server behavior.** Keep existing per-Space APIs for compatibility. Add a server-side authorized Library list, cursor-paged aggregate search, an audience preview for the selected operation, a version-copy mutation and later grant creation, listing and revocation. These are proposed operations, not current endpoints. The server derives the actor from the session. It rechecks membership, destination, expected version and policy at commit. A preview is informational.

- Apply authorization before ranking, counting or producing filenames, snippets, thumbnails, autocomplete and download references. Filter all search and embedding indexes identically. Opaque identifiers alone do not grant access.
- Use the same decision for version history, restore, download, agent tools, exports, preview generation and live document room joins and saves. On revocation remove presence and close affected subscriptions. Bound any outstanding download URL lifetime and reauthorize long transfers where supported.
- Use compare-and-set for revisions and refuse stale saves. A live document copy starts from a committed version. Show pending edits and ask the user to save rather than racing an active editor.
- Reserve destination quota before copying. Stage content, verify it, then publish metadata and accounting atomically. Retry the same idempotency key without duplicating a version or charge. Retire abandoned uploads. A shared blob reference must survive deletion of either independent artifact.
- Partition caches, offline queues, previews, recent results and search by deployment, principal and resource scope. Clear revoked data on reconciliation. In offline mode, avoid stale shared content where access cannot be checked. Never replay a share against a changed audience.
- Rewinding a thread can change its working outputs. Never rewind another owner's copy, or overwrite newer shared edits. Require an explicit version restore where an artifact has diverged.
- The default agent action is to create an output. Saving, exporting, granting access and deleting are independent permissions. Keep deletion human-controlled. A channel instruction on its own cannot authorize publication.

## Implementation map

The sibling server currently filters artifact lists by Space in `misty-server/internal/platform/db/space_artifact_reads.go`. Extend `space_artifacts.go`, `space_artifact_writes.go`, `space_artifact_uploads.go`, `space_library_downloads.go` and `internal/collab/gate.go` around one reusable access decision. Audit storage reconciliation, cached references and affected push and realtime payloads.

On both clients, generalize the existing [artifact gateway](../src/features/spaces/artifacts/artifact_gateway.ts) and [artifact hooks](../src/features/spaces/artifacts/use_space_artifacts.ts) behind a common Library feature. Keep the [version panel](../src/features/spaces/artifacts/ArtifactVersionPanel.tsx), [mobile viewer](../src/features/spaces/artifacts/MobileArtifactViewer.tsx) and [Desktop page](../src/features/spaces/artifacts/ArtifactsPage.tsx) as consumers. The same destination picker model must power the composer, thread Outputs, search, Files and document editors.

## Rollout and proof

1. Mark all existing Spaces as shared. Verify artifact IDs, version counts, latest hashes, names, quotas and read and write results against the previous API. Never move legacy Single content into a personal scope automatically.
2. Add a private Library for test accounts with no team memberships. Ensure it cannot be invited into, searched by others, listed as a team or counted as an extra community. Verify export, deletion, backup and restore separately.
3. Ship personal saves, Space saves and independent copies before live cross-scope grants. Keep direct links member-only until room authorization, downloads and revocation all support grants.
4. Test a private poster and a Space poster with the same name. Check cross-account results, unauthorized direct access by ID, private preview leakage, concurrent edits, full quota, retry after network loss, source deletion after copying, and access loss during an open live room.
5. Disable new writes per feature flag if a check fails. Preserve all new ownership records and personal data. Old clients must not discover personal scopes through ordinary Space lists. Never roll back by making private content shared.
