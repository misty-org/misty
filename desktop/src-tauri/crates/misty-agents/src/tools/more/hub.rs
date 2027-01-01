//! What an agent looks at and changes in the Hub: what the owner set up for their agents and computers.

use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, ReadSensitivity};

steps! {
    /// Every step of the Hub the open Misty window carries out. Permits, device trust and sign-ins aren't among them:
    /// only the owner changes those.
    HubStep {
        ExtensionsList => ("extensions", "list"),
        ExtensionsGet => ("extensions", "get"),
        ExtensionsRepos => ("extensions", "repos"),
        ExtensionsScanRepo => ("extensions", "scan_repo"),
        ExtensionsAddRepo => ("extensions", "add_repo"),
        ExtensionsRemoveRepo => ("extensions", "remove_repo"),
        ExtensionsInstall => ("extensions", "install"),
        ExtensionsSetEnabled => ("extensions", "set_enabled"),
        ExtensionsUpdate => ("extensions", "update"),
        ExtensionsRemove => ("extensions", "remove"),
        EnginesList => ("engines", "list"),
        EnginesGet => ("engines", "get"),
        EnginesSetEnabled => ("engines", "set_enabled"),
        EnginesUpdate => ("engines", "update"),
        EnginesConfigure => ("engines", "configure"),
        EnginesUseChannel => ("engines", "use_channel"),
        EnginesRemoveChannel => ("engines", "remove_channel"),
        EnginesUpdateAccount => ("engines", "update_account"),
        EnginesGuide => ("engines", "guide"),
        EnginesSetGuide => ("engines", "set_guide"),
        StorageList => ("storage", "list"),
        StorageUpdate => ("storage", "update"),
        StorageRescan => ("storage", "rescan"),
        StorageDisconnect => ("storage", "disconnect"),
        StorageBackups => ("storage", "backups"),
        StorageSetBackups => ("storage", "set_backups"),
        StorageBackUp => ("storage", "back_up"),
        GitStatus => ("git", "status"),
        GitUpdate => ("git", "update"),
        GitSetPrefix => ("git", "set_prefix"),
        DevicesList => ("devices", "list"),
        DevicesAddServer => ("devices", "add_server"),
        DevicesRemoveServer => ("devices", "remove_server"),
        ServerStatus => ("server", "status"),
        ServerSync => ("server", "sync"),
        ServerBackUp => ("server", "back_up"),
        ServerUpdate => ("server", "update"),
        HealthReport => ("health", "report"),
        HubOpen => ("hub", "open"),
    }
}

const fn step(step: HubStep, title: &'static str, summary: &'static str) -> ActionSpec {
    row(
        ActionId::Hub(step),
        step.names(),
        title,
        summary,
        ActionHome::Window,
        ActionExecution::Window,
    )
}

pub(super) const SPECS: &[ActionSpec] = {
    use HubStep::*;
    use ReadSensitivity::{Outside, Private};
    &[
        step(ExtensionsList, "List extensions", "List the installed skills, MCP servers and Chrome extensions, or the ones that can be added or updated").looks(Outside).takes(&["kind", "view", "query"], &[]),
        step(ExtensionsGet, "Get extension", "Get what an extension does, where it came from, and its instructions").looks(Outside).takes(&["extensionId"], &["extensionId"]),
        step(ExtensionsRepos, "List extension repositories", "List the repositories the owner added, whose extensions can be installed").looks(Private),
        step(ExtensionsScanRepo, "Check extension repository", "Read a GitHub repository and say which extensions it has and what Misty's check found. Nothing is added").looks(Outside).takes(&["url"], &["url"]),
        step(ExtensionsAddRepo, "Add extension repository", "Add a repository that was checked, so that its extensions can be installed. The owner sees what the check found and agrees first").takes(&["url", "commit"], &["url", "commit"]).repeats(),
        step(ExtensionsRemoveRepo, "Remove extension repository", "Take a repository away, with the extensions installed from it").takes(&["url"], &["url"]).loses_for_good(),
        step(ExtensionsInstall, "Install extension", "Install an extension from the Hub's list. The owner agrees first to one that runs a program, and signs in themselves where it is needed").takes(&["extensionId", "agents"], &["extensionId"]).repeats(),
        step(ExtensionsSetEnabled, "Turn extension on or off", "Turn an installed extension on or off, for every agent program or for some").takes(&["extensionId", "enabled", "agents"], &["extensionId", "enabled"]).repeats(),
        step(ExtensionsUpdate, "Update extension", "Bring an extension to its newest version, together with the others from its repository").takes(&["extensionId"], &["extensionId"]).repeats(),
        step(ExtensionsRemove, "Remove extension", "Take an extension away, or sign a connected app out. MCP servers from mcp_add go with mcp_remove").takes(&["extensionId"], &["extensionId"]).loses_for_good(),
        step(EnginesList, "List agent programs", "List the agent programs, with their version, whether Misty offers them, and whether the owner is signed in").looks(Private),
        step(EnginesGet, "Get agent program", "Get an agent program's models, versions, channels and accounts. Keys are never shown").looks(Private).takes(&["engine"], &["engine"]),
        step(EnginesSetEnabled, "Turn agent program on or off", "Say whether Misty offers an agent program").takes(&["engine", "enabled"], &["engine", "enabled"]).repeats(),
        step(EnginesUpdate, "Update agent program", "Install an agent program, or bring it to the newest or a given version").takes(&["engine", "version"], &["engine"]).repeats(),
        step(EnginesConfigure, "Set up agent program", "Say whether an agent program updates by itself, and which models to offer besides its own").takes(&["engine", "autoUpdate", "models"], &["engine"]).repeats(),
        step(EnginesUseChannel, "Use channel", "Pick which of the saved channels an agent program uses: its own sign-in, or a provider the owner added").takes(&["engine", "channelId"], &["engine", "channelId"]).repeats(),
        step(EnginesRemoveChannel, "Remove channel", "Forget a channel of an agent program, with its key").takes(&["engine", "channelId"], &["engine", "channelId"]).loses_for_good(),
        step(EnginesUpdateAccount, "Update agent account", "Rename one of the owner's accounts for an agent program, or turn it on or off").takes(&["engine", "accountId", "name", "enabled"], &["engine", "accountId"]).repeats(),
        step(EnginesGuide, "Read model guide", "Read the owner's guide for picking an agent program, model and effort").looks(Private),
        step(EnginesSetGuide, "Write model guide", "Replace the guide for picking an agent program, model and effort, for all work or for one folder").takes(&["text", "path"], &["text"]).repeats(),
        step(StorageList, "List connected storage", "List the places in Files and the connected storage, and which storage can be connected").looks(Private),
        step(StorageUpdate, "Update storage", "Rename a place or storage, or say whether Misty reads its contents for search and keeps earlier versions").takes(&["storageId", "name", "searchContents", "keepVersions"], &["storageId"]).repeats(),
        step(StorageRescan, "Look at storage again", "Read a place or storage again, so that search knows what changed").takes(&["storageId"], &["storageId"]).repeats(),
        step(StorageDisconnect, "Disconnect storage", "Disconnect a storage, or take a place out of Files. Its files stay where they are").takes(&["storageId"], &["storageId"]).loses_for_good(),
        step(StorageBackups, "Show backups", "Say where Misty's own data is backed up, how often, and when it last was").looks(Private),
        step(StorageSetBackups, "Set up backups", "Say whether Misty's own data is backed up every day, and with earlier versions of files").takes(&["daily", "keepVersions"], &[]).repeats(),
        step(StorageBackUp, "Back up now", "Back up Misty's own data to the folder the owner chose").repeats(),
        step(GitStatus, "Show Git setup", "Say whether Git, the GitHub and the GitLab command work, and how worktrees and written instructions are set up").looks(Private),
        step(GitUpdate, "Change Git setup", "Change the instructions for commit messages, pull requests and review guides, or when finished worktrees are cleaned up").takes(&["writingInstructions", "guideInstructions", "cleanUp", "cleanUpAfterDays"], &[]).repeats(),
        step(GitSetPrefix, "Set branch prefix", "Set what the new branches of one repository start with. Left out, it follows the owner's usual one").takes(&["path", "prefix"], &["path"]).repeats(),
        step(DevicesList, "List devices", "List the account's computers and phones, and the saved SSH servers").looks(Private),
        step(DevicesAddServer, "Save SSH server", "Save a server that this computer reaches with SSH, so that projects on it can be opened").takes(&["name", "target"], &["name", "target"]).repeats(),
        step(DevicesRemoveServer, "Forget SSH server", "Take a saved SSH server off the list. Nothing on it changes").takes(&["name"], &["name"]).loses_for_good(),
        step(ServerStatus, "Show server", "Say which server Misty uses, how it is doing, and what still has to sync").looks(Private),
        step(ServerSync, "Sync now", "Send what still waits on this computer to the server").repeats(),
        step(ServerBackUp, "Back up server", "Start a backup of the owner's own server"),
        step(ServerUpdate, "Update server", "Start the update of the owner's own server to the newest version. Misty backs it up first"),
        step(HealthReport, "Show health report", "Say what works and what doesn't on this computer: agent programs, Git, file access, memory and space").looks(Private),
        step(HubOpen, "Open part of the Hub", "Show the owner a part of the Hub, for what only they can do: sign in, connect, enter a key, allow").takes(&["section"], &["section"]).repeats(),
    ]
};

/// The parts of the Hub and their sections, as `hubRoute.ts` in the desktop app names them.
const SECTIONS: &[&str] = &[
    "extensions",
    "agents",
    "permits",
    "devices",
    "storage",
    "git",
    "server",
    "health",
    "mcp-servers",
    "connected-apps",
    "models",
    "engines-clis",
    "engines-channels",
    "agents-buddy",
    "voice-transcription",
    "agents-behavior",
    "agents-reach",
    "agents-spending",
    "agents-exceptions",
    "agents-guard",
    "agents-own-rules",
    "agents-answers",
    "agents-outside",
    "agents-record",
    "agents-pages",
    "agents-permissions",
    "agents-approvals",
    "agents-folders",
    "agents-lending",
    "agents-sandbox",
    "bot-controls",
    "connections",
    "access",
    "mobile-pairing",
    "device-hub",
    "files-access",
    "files-google-drive",
    "files-onedrive",
    "files-dropbox",
    "files-s3",
    "files-webdav",
    "files-sftp",
    "files-versions",
    "files-backups",
    "source-control",
    "diffs",
    "worktrees",
    "maintenance",
    "diagnostics",
];

fn one_of(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn said(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn yes_or_no(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

pub(super) fn field(step: HubStep, field: &str) -> Option<Value> {
    use HubStep as H;
    Some(match (step, field) {
        (H::ExtensionsList, "kind") => one_of(&["skill", "mcp", "chrome"]),
        (H::ExtensionsList, "view") => one_of(&["installed", "available", "updates"]),
        (_, "extensionId") => said("From extensions_list"),
        (_, "agents") => json!({
            "type": "array", "items": { "type": "string" },
            "description": "Agent programs, from engines_list. Left out, all of them",
        }),
        (H::ExtensionsScanRepo, "url") => said("The address of a GitHub repository"),
        (H::ExtensionsAddRepo, "url") => said("The one you checked"),
        (H::ExtensionsAddRepo, "commit") => said("From extensions_scan_repo"),
        (H::ExtensionsRemoveRepo, "url") => said("From extensions_repos"),
        (_, "engine") => said("From engines_list"),
        (_, "version") => said("From engines_get. Left out, the newest"),
        (_, "autoUpdate") => yes_or_no("Misty keeps its own copy of the program up to date"),
        (_, "models") => json!({
            "type": "array", "items": { "type": "string" },
            "description": "Model IDs to offer besides the program's own. They replace the ones added before",
        }),
        (_, "channelId" | "accountId") => said("From engines_get"),
        (H::EnginesSetGuide, "text") => {
            said("Plain Markdown without secrets. Empty takes the guide away")
        }
        (H::EnginesSetGuide, "path") => said("The folder it is for. Left out, all work"),
        (_, "storageId") => said("From storage_list"),
        (_, "searchContents") => yes_or_no("Search also looks inside its files"),
        (H::StorageUpdate, "keepVersions") => {
            yes_or_no("Misty keeps earlier versions of its files")
        }
        (_, "keepVersions") => yes_or_no("Earlier versions of files are backed up too"),
        (_, "daily") => yes_or_no("Every day, once the owner chose a folder"),
        (_, "writingInstructions") => {
            said("For commit messages and pull requests. Used when app.git.writing_style is custom")
        }
        (_, "guideInstructions") => said("For review guides"),
        (_, "cleanUp") => {
            yes_or_no("Remove worktrees by themselves once they are merged, clean and unused")
        }
        (_, "cleanUpAfterDays") => json!({
            "type": "integer", "minimum": 1, "maximum": 365,
            "description": "How long a worktree must be unused",
        }),
        (H::GitSetPrefix, "path") => said("The repository's folder, from git_status"),
        (H::GitSetPrefix, "prefix") => said("Such as ada, for ada/fix-login. Empty is no prefix"),
        (H::DevicesAddServer, "target") => {
            said("What SSH uses, such as dev@buildbox. The owner's own SSH keys are used")
        }
        (H::DevicesRemoveServer, "name") => said("From devices_list"),
        (_, "section") => one_of(SECTIONS),
        _ => return None,
    })
}
