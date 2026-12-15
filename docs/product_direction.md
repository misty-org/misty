# Misty product direction

**Decision record · December 2026 · Target experience**

Misty is a place to spend time with people and make things together. Someone who never runs an agent should still love the chat, calls and shared work. Someone who works alone should be able to start a conversation with an agent before joining a Space. Bringing friends into the work should never require handing over a personal account, computer or conversation history.

This is the product brief for future work. The [environment design](agent_environments.md) and [Library ownership plan](library_ownership.md) describe proposed contracts. The reuse map in the environment design identifies the code that exists today. Earlier T3 Code and Herdr parity plans remain engineering references. Their feature lists do not determine the navigation hierarchy.

## Product principles

| Concept | What people should understand |
| --- | --- |
| Home | The people and agents I talk to, my recent work, my Library and my Spaces |
| Friends | Relationships that survive leaving a Space. A friend gets no implicit access to my files, agents or computers |
| Spaces | Communities with their own membership, categories, channels, projects, agents and Library |
| Members | Humans and agents appear together. Space agents belong to the Space and are managed through its permissions |
| Text channels | Everyday conversation. Invite an agent into a discussion with a mention or reply |
| Voice channels | Places to hang out. An agent only hears, sees or records what participants explicitly authorize |
| Agent channels | Shared places to work with a primary agent. Other people can follow, contribute and review within their permissions |
| Threads | A piece of work with its own history, working files, outputs and continuation point |
| Projects | A way to organize goals, tasks and resources. They can constrain access without owning every channel or artifact |
| Library | One place to find things, with an unmistakable owner and audience on every item |
| Environment | The context, tools, limits and responsibilities of a specific agent working in a specific place |
| Computers | Where work executes. Show the choice when it affects an action or something needs attention |

## A story the product should support

1. Maya talks to Scout privately about an event. Scout creates two draft posters. They are thread outputs. Maya saves one to My Library.
2. Sam invites Maya to Daybreak. Maya sees who is there, joins #launch and reacts to a message. No engine setup interrupts her.
3. Sam requests Scout. Maya offers a published version. An authorized Daybreak member accepts its instructions, proposed tools and allowed destinations. Scout appears in Members. Nothing from the private conversation moves.
4. Maya sends a copy of one poster to Daybreak Library. She sees the audience before confirming. She can keep revising her original independently.
5. Leo mentions Scout in #launch about the mobile RSVP button. Scout answers using context safe for that channel. The team opens a linked thread in Frontend to continue. Only the selected context crosses over.
6. Maya starts a new run in Frontend using her own authenticated engine. With Desktop closed, she reviews Scout’s proposed change on her phone. Leo follows the shared stream and comments. Only Maya can answer the request.
7. Scout also works in Design. Its identity stays recognizable. The Design environment has different tools, memory and files. It cannot retrieve private Frontend material.
8. Maya leaves Daybreak. She keeps her personal Scout and original poster. Daybreak keeps its independent Scout, shared history, memory and permitted outputs. Maya loses access to Daybreak.

## Conversation behavior

| Place | How an agent joins | Default context and continuity |
| --- | --- | --- |
| Personal agent message | Start from an agent profile or Home | A private personal installation, private threads and explicitly allowed personal resources |
| Human DM or group | Participants invite an agent under the conversation rules | New human group members see full history. An invited agent starts at its visible join point unless earlier material is explicitly shared. Library grants remain separate |
| Space text channel | Mention an installed agent or reply to its work | A bounded portion of the permitted discussion. Follow-ups use the same visible thread. No background processing of every message by default |
| Agent channel | Create a channel, pick an installed agent or add one inline | Send addresses the primary agent. A separate Comment button and Desktop shortcut post a subtly marked human message inline without invoking the agent |
| Voice channel | Invite a visible participant and select a mode | Begin with push-to-address and associated text. Note taking, proactive participation and screen observation require separate consent. Stop capture on withdrawal or departure and pause when a new participant needs to consent |
| Restricted Space work | Start a restricted channel or an existing private Single | Keep the work in its Space. A private audience does not move ownership to the personal Library |

New agent channels default to multiplayer under the parent audience. For existing Single channels, preserve the original private audience, history and IDs. Never widen an audience during migration. For new sharing actions, default to creating a separate conversation with selected content. Changing access to an existing history requires a distinct review.

One agent may work in many places. Start with one primary agent per agent channel. Support explicit mentions of additional agents once each has a separate environment, visible attribution, bounded delegation and isolated writes. Do not allow automatic mention loops.

## Invitations and ownership

- People can create personal agents. Authorized members can create Space-owned agents. An agent profile shows who maintains it, its published instructions summary, requested tools and where it is active when that information is visible to the viewer.
- Discovery defaults to private. A person can offer an agent, allow friends to request it, or make a published version discoverable. Discovery, private use, installation and permission to host runs are separate choices.
- The owner accepts a specific publication and destination. A Space member with installation rights accepts the incoming scope. When one person has both rights, one confirmation suffices. Requests can expire, be declined, withdrawn or blocked.
- The request states who asked, why, where the agent will appear, what data it can read or publish, and who will supply execution. Show requests in Activity. Avoid duplicate requests for the same installation.
- Installation makes the agent available in Members, mentions, permissions and the channel picker. Creating a dedicated channel is optional. Installing an agent never converts a DM into a channel.
- Importing an agent creates a Space-owned copy of the approved configuration. The source and copy evolve independently. Creator attribution grants no continuing privileges. Leaving the Space has no effect on its agent. Personal conversations, credentials, connections, memory and provider sessions stay private.

## Who can control a run

Only the initiating member can approve, deny, answer, steer, stop, change engines or resume their run, from any of their authorized devices. Resource permissions still apply. Other members with access can follow the shared stream and comment without signing in to an engine. Once the run ends, another member can start a new run using their own authenticated engine and authorized thread history.

## Mobile and Desktop

Keep one shared feature implementation and use platform-appropriate layouts from `@misty/ui`. On mobile, resume the last accessible conversation after the server validates it. Explicit links, notification opens and current user navigation take priority. On Desktop, preserve parallel work, keyboard navigation and side panels. A phone should be able to complete the same shared action without the Desktop window.

| Surface | Phone experience | Desktop equivalent |
| --- | --- | --- |
| First day | Join from an invitation, meet people, choose channels, start solo or create a Space. Ask about a computer only when execution needs one | Same choices and invitation state, expanded setup when requested |
| Home and Spaces | Space rail, user-defined categories, channel list, voice presence, agent faces and nested threads | Existing sidebar with the same ordering, unread and activity selectors |
| Messages | Friends, private agents and groups. Label an existing Space Direct with its Space until global messaging ships | Personal inbox and resumable conversations |
| Chat | People, timestamps, replies, reactions and shared media first. Agent work collapses into an attributed update and a link | Same timeline plus optional work panes |
| Agent thread | Same message rhythm. Expand steps, outputs, plans, questions and diffs. Put run choices near the composer. Open Environment from thread details | Shared turn items plus Activity, Environment and Toolkit |
| Activity | Mentions, replies, invitations, approvals and results. Needs you filters to actionable items. Open the exact source | Inbox, Hub, app badge and sidebar use the same server-backed projections |
| Search and Library | Search across allowed people, chats, files and work. Show the owner and audience before opening or sharing | Same results, filters, previews, version history and sharing actions |
| You and settings | Profile and status first. Personal agents, notification preferences, privacy, connections and sessions live here | Account settings, agent editor and host controls |
| Space settings | Members, roles, agent requests, environments, channels and Library permissions | Same mutations and permission explanations |

The proposed phone tabs are Home, Messages, Activity, Search and You. Keep Library reachable from Home, Space navigation, Search and the attachment picker. Test that people can find it before locking the tab order. The mobile concept in the workspace at `mobile-qa/misty-mobile.html` uses sample data. Its fixed categories and global DMs are illustrative.

## Delivery sequence

Each milestone should work on both clients before adding the next major interaction. The order below is a recommendation, not a delivery date.

| Step | Deliverable | Exit condition |
| --- | --- | --- |
| 0. Protect current users | Inventory Single, Direct, Multi, channel memory, folder, artifact, tool and host access. Capture fixtures for two accounts, two Spaces and a private channel | Loaded and unopened threads, membership, artifacts and approval audiences have a before-and-after comparison |
| 1. Establish ownership | Provision private personal scopes, preserve existing Space Libraries, expose a scoped Library picker and explicit copy of one version. Add the environment resolver in comparison mode for existing agents | My Library works before joining a Space. Space members cannot list personal items. Existing channel access and versions are unchanged |
| 2. Prove one complete run | One personal agent, one invited Space installation, two different channel environments, one read-only connector and one skill. Enforce the resolved plan in the host | Desktop is closed before sending. A phone can run, review, resume and save. A revoked connector and a private file are denied. Run the same fixture from Desktop |
| 3. Put collaboration first | Ship the channel list, conversation, member profile, agent picker, approval review, unified Activity and Library destination picker. Include the invite and solo onboarding paths | A new user can chat without configuring a computer. A teammate can find Scout, request it, mention it and follow a shared thread |
| 4. Complete personal and social features | Friends, requests, blocking, global DMs, group membership, conversation-scoped agent invitations, revocable Library grants, profile and settings | Leaving a Space preserves friendships and global DMs. An old Space Direct stays associated with its original Space. Revoked items disappear from search and live rooms |
| 5. Extend participation | Opt-in voice, shared screen assistance, explicit handoffs, multiple agents and automation under the same rules | Participants can see and stop capture. Delegation cannot widen access. Concurrent runs cannot corrupt one working folder |

**Parallel work.** The UI team can build against recorded responses for allowed, unavailable, stale and denied states during steps 1 and 2. Use the existing shared store and a fixture adapter. Replace the adapter with the real endpoint before release. Keep host-specific imports out of mobile.

**Release evidence.** Run Go access and migration tests against a fresh and an upgraded database, Rust host and adapter tests, shared client contract tests, both production bundles and real-device journeys. Record the server version, host version, engine, installation revision, run ID and result. Keep prompts, secrets and file contents out of test logs. A successful scripted engine replay alone does not certify a real provider or OS.

**Choices to validate with users.** Test the Library entry point, the default audience shown before publishing, the human-only reply affordance in an agent channel and when to show permission detail. Treat personal isolation, explicit sharing and existing private history as fixed constraints.
