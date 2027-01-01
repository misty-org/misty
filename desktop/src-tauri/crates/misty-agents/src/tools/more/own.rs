//! What Misty has of its own beside chats and code: workflows with their tables and knowledge, long file work, albums,
//! copies, folders kept the same, goals, undo, shared chats and the issues of Linear and Jira.

use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, ReadSensitivity};

steps! {
    /// Every step the open Misty window carries out with the same code its pages use.
    OwnStep {
        WorkflowsList => ("workflows", "list"),
        WorkflowsGet => ("workflows", "get"),
        WorkflowsBlocks => ("workflows", "blocks"),
        WorkflowsSave => ("workflows", "save"),
        WorkflowsDeploy => ("workflows", "deploy"),
        WorkflowsUndeploy => ("workflows", "undeploy"),
        WorkflowsDelete => ("workflows", "delete"),
        WorkflowsRun => ("workflows", "run"),
        WorkflowsRuns => ("workflows", "runs"),
        WorkflowsRunGet => ("workflows", "run_get"),
        WorkflowsCancel => ("workflows", "cancel"),
        WorkflowsVersions => ("workflows", "versions"),
        TablesList => ("tables", "list"),
        TablesRead => ("tables", "read"),
        TablesSave => ("tables", "save"),
        TablesAddRows => ("tables", "add_rows"),
        TablesSetRow => ("tables", "set_row"),
        TablesRemoveRows => ("tables", "remove_rows"),
        TablesDelete => ("tables", "delete"),
        KnowledgeList => ("knowledge", "list"),
        KnowledgeSearch => ("knowledge", "search"),
        KnowledgeSave => ("knowledge", "save"),
        KnowledgeDocuments => ("knowledge", "documents"),
        KnowledgeRead => ("knowledge", "read"),
        KnowledgeAdd => ("knowledge", "add"),
        KnowledgeRemove => ("knowledge", "remove"),
        KnowledgeDelete => ("knowledge", "delete"),
        JobsList => ("jobs", "list"),
        JobsControl => ("jobs", "control"),
        AlbumsList => ("albums", "list"),
        AlbumsItems => ("albums", "items"),
        AlbumsSave => ("albums", "save"),
        AlbumsAdd => ("albums", "add"),
        AlbumsTakeOut => ("albums", "take_out"),
        AlbumsDelete => ("albums", "delete"),
        CopiesDuplicates => ("copies", "duplicates"),
        CopiesSizes => ("copies", "sizes"),
        CopiesTrash => ("copies", "trash"),
        SyncsList => ("syncs", "list"),
        SyncsAdd => ("syncs", "add"),
        SyncsRun => ("syncs", "run"),
        SyncsRemove => ("syncs", "remove"),
        GoalsGet => ("goals", "get"),
        GoalsSet => ("goals", "set"),
        GoalsControl => ("goals", "control"),
        TurnsList => ("turns", "list"),
        TurnsPreviewUndo => ("turns", "preview_undo"),
        TurnsUndo => ("turns", "undo"),
        BackgroundList => ("background", "list"),
        BackgroundStop => ("background", "stop"),
        ProcessesList => ("processes", "list"),
        ProcessesStop => ("processes", "stop"),
        HistoryList => ("history", "list"),
        HistoryForget => ("history", "forget"),
        VoiceSpeak => ("voice", "speak"),
        VoiceStop => ("voice", "stop"),
        ChatsSharing => ("chats", "sharing"),
        ChatsShare => ("chats", "share"),
        ChatsUnshare => ("chats", "unshare"),
        WorkspacesQueue => ("workspaces", "queue"),
        WorkspacesSend => ("workspaces", "send"),
        WorkspacesCancel => ("workspaces", "cancel"),
        IssuesTrackers => ("issues", "trackers"),
        IssuesSearch => ("issues", "search"),
        IssuesGet => ("issues", "get"),
        IssuesSave => ("issues", "save"),
        SwitchSpace => ("app", "switch_space"),
        UsageGet => ("usage", "get"),
        ForkThread => ("build", "fork_thread"),
        WorktreeLeftovers => ("worktree", "leftovers"),
        WorktreeSweep => ("worktree", "sweep"),
    }
}

const fn step(step: OwnStep, title: &'static str, summary: &'static str) -> ActionSpec {
    row(
        ActionId::Own(step),
        step.names(),
        title,
        summary,
        ActionHome::Window,
        ActionExecution::Window,
    )
}

pub(super) const SPECS: &[ActionSpec] = {
    use OwnStep::*;
    use ReadSensitivity::{Outside, Private};
    &[
        step(WorkflowsList, "List workflows", "List the workflows of Automations, with which are live, when they next run and what stops them").looks(Private),
        step(WorkflowsGet, "Read workflow", "Read a workflow: its blocks, lines and variables").looks(Private).takes(&["workflowId"], &["workflowId"]),
        step(WorkflowsBlocks, "Show workflow blocks", "Say how a workflow is written and which blocks and services there are. With types, the fields of those services. Read it before you write a workflow").looks(Private).takes(&["types"], &[]),
        step(WorkflowsSave, "Save workflow", "Make a workflow, or replace the draft of one. What is live goes on as it was until workflows_deploy. A code block can't use a saved secret when an agent writes it").takes(&["workflowId", "name", "workflow"], &["workflow"]),
        step(WorkflowsDeploy, "Put workflow live", "Put a workflow live, so that its schedule and triggers start it. The owner agrees first when it uses a secret or a connected account").takes(&["workflowId", "number"], &["workflowId"]).starts(),
        step(WorkflowsUndeploy, "Take workflow off", "Take a workflow off, so that nothing starts it by itself").takes(&["workflowId"], &["workflowId"]).repeats(),
        step(WorkflowsDelete, "Delete workflow", "Delete a workflow with its versions and runs").takes(&["workflowId"], &["workflowId"]).loses_for_good(),
        step(WorkflowsRun, "Run workflow", "Run a workflow once: the draft, or the live version. The owner agrees first when it uses a secret or a connected account").shows(Outside).takes(&["workflowId", "live", "input"], &["workflowId"]).starts(),
        step(WorkflowsRuns, "List workflow runs", "List past runs, of one workflow or of all, the newest first").looks(Private).takes(&["workflowId", "status", "limit"], &[]),
        step(WorkflowsRunGet, "Read workflow run", "Read what each block of a run did, and what the run waits for").looks(Outside).takes(&["runId"], &["runId"]),
        step(WorkflowsCancel, "Stop workflow run", "Stop a run that is going on").takes(&["runId"], &["runId"]).repeats(),
        step(WorkflowsVersions, "List workflow versions", "List the versions of a workflow that were live. workflows_deploy with a number brings one back").looks(Private).takes(&["workflowId"], &["workflowId"]),
        step(TablesList, "List tables", "List the tables of Automations with their columns").looks(Private),
        step(TablesRead, "Read table", "Read the rows of a table, a page at a time").looks(Outside).takes(&["tableId", "from"], &["tableId"]),
        step(TablesSave, "Save table", "Make a table, or rename one and set its columns").takes(&["tableId", "name", "columns"], &["name", "columns"]),
        step(TablesAddRows, "Add table rows", "Add rows to a table").takes(&["tableId", "rows"], &["tableId", "rows"]),
        step(TablesSetRow, "Change table row", "Change fields of a row").takes(&["tableId", "rowId", "row"], &["tableId", "rowId", "row"]).repeats(),
        step(TablesRemoveRows, "Delete table rows", "Delete rows of a table").takes(&["tableId", "rowIds"], &["tableId", "rowIds"]).loses_for_good(),
        step(TablesDelete, "Delete table", "Delete a table with its rows").takes(&["tableId"], &["tableId"]).loses_for_good(),
        step(KnowledgeList, "List knowledge bases", "List the knowledge bases of Automations").looks(Private),
        step(KnowledgeSearch, "Search knowledge base", "Find the parts of a knowledge base that fit some words").looks(Outside).takes(&["baseId", "query", "limit"], &["baseId", "query"]),
        step(KnowledgeSave, "Save knowledge base", "Make a knowledge base, or rename one").takes(&["baseId", "name", "description"], &["name"]),
        step(KnowledgeDocuments, "List documents", "List the documents of a knowledge base").looks(Private).takes(&["baseId"], &["baseId"]),
        step(KnowledgeRead, "Read document", "Read a document of a knowledge base").looks(Outside).takes(&["documentId"], &["documentId"]),
        step(KnowledgeAdd, "Add document", "Add a text to a knowledge base").takes(&["baseId", "name", "content"], &["baseId", "name", "content"]),
        step(KnowledgeRemove, "Delete document", "Delete a document of a knowledge base").takes(&["documentId"], &["documentId"]).loses_for_good(),
        step(KnowledgeDelete, "Delete knowledge base", "Delete a knowledge base with its documents").takes(&["baseId"], &["baseId"]).loses_for_good(),
        step(JobsList, "List file work", "List the long work of Files: copies, downloads, syncs, backups and reading for search").looks(Private),
        step(JobsControl, "Control file work", "Pause, go on with or stop long work of Files, or clear the finished list").takes(&["jobId", "op"], &["op"]).repeats(),
        step(AlbumsList, "List albums", "List the albums of Files").looks(Private),
        step(AlbumsItems, "Show album", "List what is in an album").looks(Private).takes(&["albumId"], &["albumId"]),
        step(AlbumsSave, "Save album", "Make an album, or rename one").takes(&["albumId", "name"], &["name"]),
        step(AlbumsAdd, "Add to album", "Add files to an album. They stay where they are").takes(&["albumId", "items"], &["albumId", "items"]).repeats(),
        step(AlbumsTakeOut, "Take out of album", "Take files out of an album. They stay where they are").takes(&["albumId", "items"], &["albumId", "items"]).repeats(),
        step(AlbumsDelete, "Delete album", "Delete an album. Its files stay where they are").takes(&["albumId"], &["albumId"]).loses_for_good(),
        step(CopiesDuplicates, "Find duplicate files", "List files that are the same in the places Misty reads, with where each copy is").looks(Private).takes(&["limit"], &[]),
        step(CopiesSizes, "Show what takes space", "Say how much space each folder and file in a place takes, the largest first").looks(Private).takes(&["storageId", "path"], &["storageId"]),
        step(CopiesTrash, "Trash duplicates", "Move copies of a file to the Trash and keep one. Misty checks first that they are still the same").takes(&["keep", "items"], &["keep", "items"]),
        step(SyncsList, "List synced folders", "List the folders Misty copies from one place to another, and how the last time went").looks(Private),
        step(SyncsAdd, "Keep folder copied", "Keep a folder copied from one place to another").takes(&["from", "fromPath", "to", "toPath"], &["from", "to"]),
        step(SyncsRun, "Copy folder now", "Copy a synced folder now").takes(&["syncId"], &["syncId"]).repeats(),
        step(SyncsRemove, "Stop copying folder", "Stop keeping a folder copied. Both folders stay as they are").takes(&["syncId"], &["syncId"]).repeats(),
        step(GoalsGet, "Show goal", "Show the goal a chat works towards, and what it used so far").looks(Private).takes(&["threadId"], &[]),
        step(GoalsSet, "Set goal", "Give a chat a goal it goes on with by itself until it is reached or its tokens are used. Codex only").takes(&["threadId", "objective", "tokenBudget"], &["objective"]).starts(),
        step(GoalsControl, "Control goal", "Pause a chat's goal, go on with it, or take it away").takes(&["threadId", "op"], &["op"]).repeats(),
        step(TurnsList, "List turns with changes", "List the turns of a chat that changed files, and whether each was undone").looks(Private).takes(&["threadId"], &[]),
        step(TurnsPreviewUndo, "Preview undoing turn", "Say what undoing a turn would do to each file, without doing it").looks(Private).takes(&["threadId", "runId"], &["runId"]),
        step(TurnsUndo, "Undo turn", "Put the files a turn changed back as they were before it. Files the owner changed since are left alone").takes(&["threadId", "runId"], &["runId"]).loses_for_good(),
        step(BackgroundList, "List background work", "List what a chat still has running: commands, helpers, set times, waits and workflows").looks(Private).takes(&["threadId"], &[]),
        step(BackgroundStop, "Stop background work", "Stop one thing a chat has running, or all of it when no workId is given").takes(&["threadId", "kind", "workId"], &[]).repeats(),
        step(ProcessesList, "List Misty's programs", "List the programs Misty runs on this computer, with the processor time and memory each takes").looks(Private),
        step(ProcessesStop, "Stop program", "Stop a program Misty runs, one that processes_list says can be stopped").takes(&["pid", "force"], &["pid"]),
        step(HistoryList, "Search browsing history", "Search the pages the owner visited in Misty's browser. Private tabs are never in it").looks(Private).takes(&["query", "limit"], &[]),
        step(HistoryForget, "Forget visited page", "Take one page out of the browsing history").takes(&["url"], &["url"]).loses_for_good(),
        step(VoiceSpeak, "Say something aloud", "Say a text aloud on this computer, with the owner's own voice settings").takes(&["text"], &["text"]),
        step(VoiceStop, "Stop speaking", "Stop what Misty reads aloud").repeats(),
        step(ChatsSharing, "Show who reads a chat", "Say who a Build chat is shared with").looks(Private).takes(&["threadId"], &["threadId"]),
        step(ChatsShare, "Share chat", "Let members of one Space read a Build chat. The owner agrees first. Replaces who could read it before").takes(&["threadId", "spaceId", "memberIds"], &["threadId", "spaceId", "memberIds"]).reaches_others(),
        step(ChatsUnshare, "Stop sharing chat", "End the sharing of a Build chat").takes(&["threadId"], &["threadId"]).repeats(),
        step(WorkspacesQueue, "Show shared queue", "List what waits and runs in a shared workspace").looks(Outside).takes(&["spaceId", "workspaceId"], &["spaceId", "workspaceId"]),
        step(WorkspacesSend, "Write in shared workspace", "Queue a message in a chat of a shared workspace, where everyone in it reads it. The owner agrees first").takes(&["spaceId", "workspaceId", "chatId", "text"], &["spaceId", "workspaceId", "chatId", "text"]).reaches_others().starts(),
        step(WorkspacesCancel, "Cancel shared message", "Take a message of a shared workspace out of the queue, or stop it. The owner agrees first when it is someone else's").takes(&["spaceId", "workspaceId", "turnId"], &["spaceId", "workspaceId", "turnId"]).reaches_others().repeats(),
        step(IssuesTrackers, "List issue trackers", "Say whether the owner connected Linear and Jira").looks(Private),
        step(IssuesSearch, "Search Linear and Jira", "Find issues in Linear or Jira by words, key or address").looks(Outside).takes(&["tracker", "query"], &["tracker", "query"]),
        step(IssuesGet, "Read Linear or Jira issue", "Read one issue with its description, and the types and states it can have").looks(Outside).takes(&["tracker", "key"], &["tracker", "key"]),
        step(IssuesSave, "Write Linear or Jira issue", "Make an issue in a project, or change one: its title, description, priority and state. The owner agrees first").takes(&["tracker", "key", "project", "title", "description", "priority", "issueType", "state"], &["tracker"]).reaches_others(),
        step(SwitchSpace, "Switch Space on screen", "Show another Space in the owner's window: its Tasks, Social and Library").takes(&["spaceId"], &["spaceId"]).repeats(),
        step(UsageGet, "Show usage limits", "Say how much of each agent program's limit is used and when it starts again").looks(Private).takes(&["fresh"], &[]),
        step(ForkThread, "Fork thread", "Make another thread that knows all of this one so far, in the same folder").takes(&["threadId", "title", "engine"], &["title"]),
        step(WorktreeLeftovers, "List worktrees to clean up", "List the worktrees of every project, whose they are, and which can go without losing anything").looks(Private),
        step(WorktreeSweep, "Clean up worktrees", "Remove worktrees that worktree_leftovers says can go without losing anything. Others are left alone").takes(&["paths"], &["paths"]).loses_for_good(),
    ]
};

fn one_of(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn said(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn whole(least: u32, most: u32, about: &str) -> Value {
    json!({ "type": "integer", "minimum": least, "maximum": most, "description": about })
}

fn texts(about: &str) -> Value {
    json!({
        "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 200, "description": about,
    })
}

/// A file on this computer, or one in a connected storage.
fn place() -> Value {
    json!({
        "type": "object",
        "properties": {
            "storageId": { "type": "string", "description": "From storage_list. Left out for a file of this computer" },
            "path": { "type": "string" },
        },
        "required": ["path"],
        "additionalProperties": false,
    })
}

fn places(about: &str) -> Value {
    json!({
        "type": "array", "items": place(), "minItems": 1, "maxItems": 200, "description": about,
    })
}

pub(super) fn field(step: OwnStep, field: &str) -> Option<Value> {
    use OwnStep as O;
    Some(match (step, field) {
        (_, "threadId") => said("From build_list_threads. This chat if left out"),
        (_, "workflowId") => said("From workflows_list"),
        (_, "tableId") => said("From tables_list"),
        (_, "baseId") => said("From knowledge_list"),
        (_, "documentId") => said("From knowledge_documents"),
        (_, "albumId") => said("From albums_list"),
        (_, "syncId") => said("From syncs_list"),
        (_, "tracker") => one_of(&["linear", "jira"]),
        (O::WorkflowsBlocks, "types") => texts("Services whose fields you need, by their type"),
        (O::WorkflowsSave, "workflow") => json!({
            "type": "object", "description": "blocks, edges and variables, as workflows_blocks says",
        }),
        (O::WorkflowsDeploy, "number") => whole(
            1,
            1_000_000,
            "An earlier version to bring back. Left out, the draft",
        ),
        (O::WorkflowsRun, "live") => {
            json!({ "type": "boolean", "description": "Run the live version, not the draft" })
        }
        (O::WorkflowsRun, "input") => {
            json!({ "type": "object", "description": "What its start block asks for" })
        }
        (O::WorkflowsRuns, "status") => {
            one_of(&["running", "waiting", "done", "failed", "cancelled"])
        }
        (O::WorkflowsRunGet | O::WorkflowsCancel, "runId") => said("From workflows_runs"),
        (O::TurnsPreviewUndo | O::TurnsUndo, "runId") => said("From turns_list"),
        (O::TablesRead, "from") => whole(0, 10_000_000, "How many rows to skip"),
        (O::TablesSave, "columns") => json!({
            "type": "array", "minItems": 1, "maxItems": 100,
            "items": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "type": { "type": "string", "enum": ["text", "number", "boolean", "json"] },
                },
                "required": ["name", "type"],
                "additionalProperties": false,
            },
        }),
        (O::TablesAddRows, "rows") => json!({
            "type": "array", "items": { "type": "object" }, "minItems": 1, "maxItems": 500,
            "description": "Each with its values by column name",
        }),
        (O::TablesSetRow, "row") => {
            json!({ "type": "object", "description": "The new values by column name" })
        }
        (O::TablesSetRow, "rowId") => said("From tables_read"),
        (O::TablesRemoveRows, "rowIds") => texts("From tables_read"),
        (O::JobsControl, "op") => one_of(&["pause", "resume", "cancel", "clear_finished"]),
        (O::JobsControl, "jobId") => said("From jobs_list. Not with clear_finished"),
        (O::AlbumsAdd | O::AlbumsTakeOut, "items") => places("The files"),
        (O::CopiesTrash, "items") => places("The copies to trash, from copies_duplicates"),
        (O::CopiesTrash, "keep") => place(),
        (O::CopiesSizes, "storageId") => said("From storage_list"),
        (O::CopiesSizes, "path") => said("A folder in it. Left out, all of it"),
        (O::SyncsAdd, "from" | "to") => said("A place, from storage_list"),
        (O::SyncsAdd, "fromPath" | "toPath") => said("A folder in it. Left out, all of it"),
        (O::GoalsSet, "objective") => said("What has to be true when it is done"),
        (O::GoalsSet, "tokenBudget") => whole(1_000, 100_000_000, "The most tokens it may use"),
        (O::GoalsControl, "op") => one_of(&["pause", "resume", "clear"]),
        (O::BackgroundStop, "kind") => one_of(&[
            "command",
            "monitor",
            "subagent",
            "task",
            "scheduled_job",
            "wake",
            "workflow",
        ]),
        (O::BackgroundStop, "workId") => said("From background_list, with its kind"),
        (O::ProcessesStop, "pid") => whole(2, u32::MAX, "From processes_list"),
        (O::ProcessesStop, "force") => {
            json!({ "type": "boolean", "description": "End it at once, without letting it save" })
        }
        (O::ChatsShare, "memberIds") => texts("From spaces_members_list"),
        (O::WorkspacesCancel, "turnId") => said("From workspaces_queue"),
        (O::IssuesGet | O::IssuesSave, "key") => {
            said("Such as ENG-123. In issues_save, left out to make an issue")
        }
        (O::IssuesSave, "project") => {
            said("The project's or team's key, such as ENG, to make an issue in it")
        }
        (O::IssuesSave, "priority") => whole(0, 4, "0 for none, 1 for urgent to 4 for low"),
        (O::IssuesSave, "issueType") => said("One of the types issues_get names. Jira only"),
        (O::UsageGet, "fresh") => {
            json!({ "type": "boolean", "description": "Ask the providers now, not what was last heard" })
        }
        (O::ForkThread, "engine") => said("Another agent to go on with. The same one if left out"),
        (O::WorktreeSweep, "paths") => texts("From worktree_leftovers"),
        (O::IssuesSave, "state") => said("One of the states issues_get names"),
        _ => return None,
    })
}
