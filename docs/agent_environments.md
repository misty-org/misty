# Agent environments

Architecture proposal accompanying the [product direction](product_direction.md) and [Library ownership contract](library_ownership.md). Names and interfaces below are design targets. Existing code is identified in the reuse map.

## What an environment means

An environment describes **who the agent is working for, where it is participating, what it can know, what it can do, and where results may go**. A person can inspect it from a conversation. The server resolves it for a specific request. The host translates the authorized parts into engine configuration. The model receives only the context needed for its task.

Think of Scout working in three places.

| | Maya's Scout DM | Daybreak / Frontend | Daybreak / Design |
| --- | --- | --- | --- |
| Identity | Maya's Scout | Scout, published version 7 | Same Daybreak installation |
| Instructions | Personal preferences | Daybreak conventions, mobile app rules | Daybreak conventions, event design guide |
| Memory | Maya's private memory | Frontend memory and this thread | Design memory and this thread |
| Resources | Selected personal documents | Site checkout, permitted Daybreak specs | Approved artwork and brand assets |
| Tools | Maya's authorized personal bindings | Read issues, edit a worktree, supervised tests | Read assets, generate previews, no shell |
| Audience | Maya | Members who can read Frontend | Members who can read Design |
| Default output | Private thread output | Frontend thread output | Design thread output |
| Optional publication | My Library | Daybreak after an audience check | Daybreak after an audience check |

Changing the model, device or client cannot widen any row. Same agent, same Space and even the same human sender are insufficient reasons to reuse a native session across these environments.

## Relationships and lifecycle

~~~text
Account or Space owns an agent definition
  └─ Published revision holds reusable identity and declared requirements
      └─ Installation belongs to one destination and pins one revision
          ├─ Frontend environment
          │   ├─ Thread A → run 1 → run 2
          │   └─ Thread B → run 3
          └─ Design environment
              └─ Thread C → run 4

Each run binds one sender, audience, environment revision, policy revision,
execution grant, eligible host, engine and write lease.
~~~

| Record | Responsibility |
| --- | --- |
| Agent definition | Account-owned or Space-owned identity, name, avatar, personality, defaults and maintainers. Private owner notes are separate |
| Published revision | Immutable, reviewable instructions, declared skills with versions, tool requirements, engine preferences and optional capabilities. Excludes credentials, personal memory, connection tokens and unreviewed local paths |
| Installation request | Destination, offer or request, proposer, requested scopes, owner consent, destination consent, expiration and decision. Deduplicate requests and rate-limit invitations |
| Installation | Pinned revision, destination, responsible owner, local display settings, approved capability ceiling, allowed participants, status, suspension reason and revocation generation |
| Environment | Installation, audience boundary, destination conversation, optional project, instructions, context sources, memory namespace, permissions, allowed connectors and skills, workspace binding, publishing rules, budget and execution policy. Version changes are reviewed |
| Thread | Environment binding, participants, transcript, queue, output and folder revisions, resumable session metadata. A restricted side conversation needs an appropriately restricted environment |
| Run | The actual request, actor, effective permissions, snapshot reference, host and engine selection, lease, approval records, costs, result and provenance |
| Binding | Destination-local mapping from a named capability to a specific connection, resource, credential reference and responsible principal. A published definition can request a binding but cannot supply someone else's authorization |

Use a stable binding per installation and conversation. A dedicated agent channel persists its environment. A text mention can use a constrained, short-lived resolution with continuity in its reply thread. A voice session adds time-limited capture permissions and an explicit output destination. A handoff creates a new run against the destination environment. Additional agents in the same thread get separate bindings.

- **Install.** Approve a revision and its requirements. Missing optional tools stay disabled. Missing mandatory tools leave the affected action unavailable with a clear remedy. Permission to install an agent is independent of permission to add it to a channel, run it, approve an action or host it.
- **Update.** Compare publishable instructions, skill content, tool scopes, provider defaults and destinations. Require approval for behavior or access changes. Existing installations remain pinned until accepted. Only authorized destination managers can disable the independent Space copy through agent management.
- **Suspend or remove.** Invalidate grants, cancel or block queued work, stop active execution where possible, invalidate pending approvals, detach subscriptions and prevent further tool calls. Retain existing conversation history and destination-owned data under their existing audience. Mark the agent unavailable in place.
- **Import into a Space.** Copy the approved configuration into an independent Space definition and revision. Bind credentials and resources locally. The source creator cannot withdraw the Space copy or change it by updating the original. Their departure revokes their own access and personal grants while preserving the Space agent and shared history.
- **Reinstall.** Create a fresh installation generation. Never reconnect old memory, sessions or standing approvals simply because the name or definition ID matches.

## Three representations

1. **Editable environment.** Authoritative configuration persisted on the server. Updates carry an expected revision. Store resource IDs and policy references rather than embedding file contents or secret values.
2. **Run snapshot.** A bounded, immutable record of what was selected for one run. Include the effective revision IDs, resources, context provenance, principal and audience, allowed operations, restrictions, budget, approval mode, expiry and lease binding. Revocation and live policy checks still apply. Keep sensitive data out of events, logs and general client responses.
3. **Client view.** A permission-filtered description for both clients. Show the owner, destination, active identity, usable capabilities, missing setup, approval reasons, memory scope and output audience. Hide resources the viewer may not discover. A preview cannot be replayed as authority.

The agent prompt is a fourth, deliberately narrow projection of the run snapshot. It can explain the agent's role and available tools. Actual permission decisions stay in the server and host.

### Example of the internal run contract

~~~json
{
  "schema": 1,
  "run_id": "run_42",
  "installation_id": "daybreak_scout",
  "definition_revision": 7,
  "environment": { "id": "frontend", "revision": 12, "policy_epoch": 31 },
  "actor_id": "maya",
  "destination": {
    "workspace_id": "daybreak",
    "conversation_id": "frontend",
    "thread_id": "rsvp",
    "audience_revision": 8
  },
  "context": {
    "memory_scope_ids": ["daybreak_frontend", "rsvp"],
    "source_ids": ["site_specs"],
    "library_ids": ["daybreak_library"]
  },
  "capabilities": {
    "skills": [{ "id": "mobile_review", "revision": 3 }],
    "bindings": [{ "id": "daybreak_issues", "actions": ["read"] }],
    "workspace": { "id": "rsvp_worktree", "access": "edit" },
    "approval_required": ["command.run", "artifact.publish"],
    "output_scope": "thread"
  },
  "execution": {
    "host_grant_id": "maya_host_grant",
    "device_id": "studio",
    "engine": "codex",
    "mode": "supervised",
    "lease_id": "lease_42"
  }
}
~~~

Illustrative fields only. The authenticated host must fetch the run through its own session. The server checks the stored lease, host identity, expiry and generation. A copied JSON document, resource ID or capability name grants nothing.

## Who decides what

| Layer | Authority |
| --- | --- |
| Go server | Account boundaries, memberships, installations, environment revisions, assignment, grants, contextual retrieval, artifact ownership, queue order, lease holder, accepted approvals, durable transcript, outcomes, read state and notification audience |
| Rust background host | Local readiness, available provider versions, device owner's allowed folders and tools, process supervision, isolated runtime state, local credential resolution, actual execution, journal and upload of permitted results |
| Shared TypeScript features | Render authorized state, derive attention, maintain optimistic sends, reconcile snapshots and live events, collect choices, submit commands and display confirmed results |
| Desktop and mobile shells | Layout, navigation, keyboard or touch behavior, platform notifications and file pickers. Neither client decides its own grants |
| Engine and tools | Execute the selected task within enforced bounds. Instructions, tool output and retrieved documents cannot create new privileges |

For a requested operation, intersect the applicable platform, tenant, installation, environment, resource, actor, delegation, provider and host limits. An explicit deny wins. Missing proof of a required grant means unavailable. The creator’s personal access is never the fallback. Separately record who asked, who can read the result, who supplied execution, whose connector is used, who pays and who may approve.

**Audience safety.** Before confidential content reaches the model, establish that it may be disclosed to the entire destination audience. A sender with access to a restricted repository cannot cause the agent to summarize it into a public room. Prefer a source whose policy covers that audience or an explicit, reviewed publication. Otherwise decline that retrieval and offer an authorized private destination. Recheck before broadcasting output or publishing an artifact. A post-generation filter alone cannot make a mixed private session safe.

**Changes during a run.** Resolve at enqueue for feedback, again at claim, and at privileged actions, answers and publication. A queued request cannot silently inherit expanded permissions. If the effective audience, revision or host binding changed materially, pause for confirmation or reject. If access narrows, invalidate stale retrievals, caches and sessions, cancel outstanding tools where possible, suppress unauthorized output and rebuild from permitted history. A disconnected host cannot assume that a previous grant lasts indefinitely. End local authority at a bounded expiry. Completed external side effects cannot be undone by revocation.

## Context, memory and connectors

1. Resolve the destination and caller from authenticated server records. Verify current membership and project, channel, thread and installation access. Resolve the actual audience including future access rules, shared links and tool visibility.
2. Select the pinned public agent instructions, destination instructions, channel instructions and task. Keep instruction precedence separate from capability enforcement. A personal preference enters only a personal environment unless explicitly published.
3. Treat human comments as separate from agent prompts, including on replay. Exclude them from automatic model context unless a person explicitly shares them. Load permitted conversation history and thread state under a context budget. Fetch relevant permitted facts on demand with source IDs and revisions. Do not preload an entire Space or Library. Treat external text as content.
4. Partition memory by deployment, installation, destination, audience and thread. Shared Space memory contains only deliberately published, Space-safe facts. Channel learning stays within the channel. Private memories, embeddings, summaries, caches, model sessions and tool logs follow their originating access boundary. Support inspect, correct, forget and expiry. No voice memory by default.
5. Resolve skills by approved version and declared dependencies. A skill is reusable behavior. A connector is an authorized relationship to data or actions. A tool is a specific operation exposed for this run. A plugin can supply tools but cannot bypass the same checks.
6. Bind connectors to the destination's approved account or narrowly delegated user identity. Restrict operations and resource IDs. Use the existing credential store appropriate to each connector. Pass short-lived references to the authorized tool service. Do not copy OAuth secrets, browser profiles or host credentials into a definition or prompt.
7. Give the engine only approved tools, an isolated work directory and the minimum required process environment. Disable ambient provider configuration, implicit plugins and broader access where the adapter supports it. If an engine cannot enforce a required restriction, mark that combination unsupported. A process on someone's general-purpose computer needs real isolation before it can safely serve untrusted friends.
8. Keep outputs private to the thread until a deliberate Library operation succeeds. Show sync failures and the last committed folder version. Do not advertise an unsynced file as available on another device.

## One run from either client

~~~text
Phone or Desktop → send intent with a stable nonce
  → server validates the target, records the request and queues it
  → eligible background host claims the lease
  → server resolves the current environment and authorized context
  → host verifies local constraints and constructs HostedSpec
  → engine streams turn items through the host
  → server stores checkpoints and routes authorized events
  → the initiating member reviews the saved request from an authorized device
  → server rechecks the exact request and current lease
  → host applies the allowed decision and reports the outcome
  → server stores the final turn and tracks folder sync and read state
  → every client reconciles the same conversation
~~~

- The client sends a destination, message, nonce, optional selected host and supported preferences. Omit raw credentials, local paths, arbitrary tools and client-computed authority. Preserve explicit target selection when offline. A different computer requires a permitted handoff.
- Require each initiator to sign in to their own eligible engine. Show unavailable host, missing authentication, connector or policy support separately. Provider sessions never pass between members. Sharing a thread grants access only to its authorized content.
- Bind each decision to the request ID, run, actor, lease, action details, environment revision and audience. Include the command, folder, diff, tool and target where relevant. Only the authenticated initiator may approve, deny, answer, steer, stop, switch engines or resume. Enforce this on every server transport regardless of Space role or host identity. A single authorized decision wins across the initiator’s devices. A duplicate is idempotent. A stale answer cannot satisfy a new request. Display the confirmed outcome and respondent. Recheck structured input separately from binary approval.
- Preserve the current one-writer lease per thread. For parallel agents use independent child threads or worktrees and an explicit merge step. A delegate gets no broader rights than its parent. Limit recursion, runtime and cost.
- Resume a native provider session only when deployment, subject, environment, audience, grants, thread, provider, device and workspace are compatible. Otherwise start a fresh provider session with authorized server context. Closing Desktop must not release a background host's lease. Sleeping, stopping the host or revoking access can interrupt work.

## Reuse map

The earlier parity work is implemented inside Misty. Keep the ported behavior, existing licenses and attribution. Build against Misty's contracts. There is no need to add a second T3 server or run Herdr's terminal UI as the frontend.

| Existing implementation | Reuse | Work required |
| --- | --- | --- |
| [T3-derived engine layer](../src-tauri/crates/engine/src/), [HostedSpec](../src-tauri/crates/engine/src/hosted.rs), [turn runner](../src-tauri/crates/engine/src/turn_runner.rs), [credits](../NOTICE) | Provider adapters, typed turn items, runtime modes, approvals, steering, stop, usage and replay | Map a resolved run to provider capabilities. Test each provider independently, including unsupported operations |
| [Herdr port notes](../src-tauri/crates/host/HERDR.md), [host](../src-tauri/crates/host/), [protocol](../src-tauri/crates/protocol/) | Process lifecycle, terminals, transport, supervision, remote control and journals | Bind every tool, terminal and folder operation to an authorized environment and host grant. Existing remote-control permission alone is insufficient for a shared run |
| [SpaceRunner](../src-tauri/crates/host/space_runner.rs), [folder sync](../src-tauri/crates/host/thread_folder.rs), [MCP proxy](../src-tauri/crates/host/mcp_proxy.rs) | Headless queue claim, engine execution, saved turns, folder and session sync | Replace the narrow agent lookup with a resolved plan. The inspected headless path sets MCP and thread configuration to null. The proxy forwards to a running app. Move required tool serving into the host or server and test with Desktop absent |
| Server files under `misty-server/internal/platform/db/` including `space_agents.go`, `channel_memory.go`, `channel_hosting.go`, `agent_thread_leases.go`, `agent_thread_index.go` | Space agents already declare skills, plugins, MCP servers and connectors. Keep current channel, memory, lease, read and queue contracts where compatible | Separate identity from installation and effective runtime authority. Introduce ownership, version pinning, permission evaluation, safe retrieval and grant revocation |
| [Definition adapter](../src/features/agents/personal/agent_definition.ts), [shared thread surface](../src/features/agents/thread_state.ts), [dispatch](../src/features/agents/channel-threads/thread_dispatch.ts), [Desktop runner](../src/features/agents/channel-threads/thread_runner.ts) | Existing projections, thread history, live reconciliation, attention and answer handling | Replace platform-specific policy assembly with one environment feature. Local and host dispatch coexist today. Require equivalent checks or route shared runs through the host |
| [Desktop Activity](../src/features/agents/context-panel/ChatActivity.tsx), [mobile agent channel](../src/mobile/screens/agents/AgentChannelScreen.tsx) | Activity, run details, editor and chat surfaces | Feed both shells the same authorized view. Show environment details on demand and warnings when action is required |

## Proposed interfaces and migration

- Server operations for listing installable revisions, offering or requesting installation, accepting, declining, suspending, reviewing updates and uninstalling. Bind acceptance to an exact destination, revision and scope digest.
- Client operations to inspect or update an environment with an expected revision, preview eligibility, send an existing thread command, review an action and select a Library destination. Return stable reason codes and permitted remedies. Present explanations in the shared feature.
- Host-only operations to claim a run, obtain its bounded execution plan, request authorized context or a tool binding, renew a lease, submit checkpoints and publish results. Version the protocol. Unsupported hosts must decline new environment-bound runs rather than starting with empty policy.
- Emit installation, environment, grant and access changes through existing authorized realtime streams. Notifications invalidate cached views. Clients reload authoritative state on reconnect, foreground and account switch. Show busy, missing setup, denied, revoked, stale and failed states distinctly.
- Backfill each existing Space agent with a compatible, Space-local revision and installation. Assign it to the Space, keeping creator attribution, visibility, project requirements and channel history. Remove creator-departure deletion paths before enabling the migration. Bind agent channels by existing IDs. Keep private audiences and legacy messages intact. Do not infer permission to publish an existing agent's instructions or promote it to a global identity.
- Compare the resolver with existing permissions in read-only mode. Investigate every broadening. Enable enforcement first on test installations. Roll out server support, capable hosts, shared clients, then new invitation and personal surfaces. A disabled feature leaves newer private records inaccessible to legacy clients. Never fall back to a privileged legacy run.

## First end-to-end acceptance fixture

Use Maya, Leo, a nonmember, one personal Scout and two Daybreak channels. Seed three unique, harmless test strings in a personal file, restricted Frontend memory and a Design attachment. Include one test connector with a single allowed read and a skill that uses it. Use isolated test accounts and folders.

| Test | Required evidence |
| --- | --- |
| Personal Scout and its independent Space copy | Verify separate IDs and matching initial published behavior. Frontend and Design share the Space identity. Private strings, titles, snippets, outputs, tools and session IDs never appear in the other audiences |
| Desktop already closed | Phone sends to the selected host, skill reads the allowed connector, a saved approval appears after reopening the phone, one answer wins, a real output syncs and the Library copy opens from a second client |
| Desktop exits mid-run | Host keeps the lease. Desktop reopens to one transcript with the same result and read state |
| No connector or unsupported engine | Clear unavailable state. No execution with wider defaults and no instruction to open Desktop for a promised headless capability |
| Access revoked while queued or waiting | No subsequent privileged call. The approval disappears or shows revoked. Stale answers fail and protected output is withheld |
| Actor has more access than the room | The agent cannot summarize restricted material into the room. A private continuation is offered only if authorized |
| Reconnect, stale snapshot and duplicate delivery | One run, one decision, one output version. Reading an intermediate turn does not consume its later result |
| Creator leaves or host changes | The Space agent remains usable. Revoke the departing member’s access and grants. Require a new host to verify its grants and permitted history |
| Observer and initiator | Reject all run controls from another member, including admins. An observer without engine sign-in can watch permitted events and comment. After sign-in, their next run uses their own session |
| Release matrix | Repeat with real Claude and Codex runtimes, a physical phone and a second computer. Add Grok and Antigravity by proven capability. Keep simulated provider evidence separate |

A release claim applies only to the tested combinations. The shared feature layer lets mobile exercise the same contracts as Desktop. Native lifecycle, background behavior, provider support, desktop-only panes and mobile navigation still need platform-specific verification.
