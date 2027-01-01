#[derive(Clone, Copy)]
pub(super) struct FileSpec {
    pub(super) path: &'static str,
    pub(super) names: &'static [&'static str],
}

pub(super) const FILES: &[FileSpec] = &[
    FileSpec {
        path: "storage.env",
        names: &["R2_ACCESS_KEY", "R2_SECRET_KEY"],
    },
    FileSpec {
        path: "observability.env",
        names: &["MISTY_METRICS_TOKEN"],
    },
    FileSpec {
        path: "cloudflare.env",
        names: &[
            "CLOUDFLARE_API_TOKEN",
            "CLOUDFLARE_TUNNEL_TOKEN",
            "CLOUDFLARE_ANALYTICS_TOKEN",
            "R2_ENDPOINT",
            "R2_BUCKET",
        ],
    },
    FileSpec {
        path: "oauth.env",
        names: &["GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET"],
    },
    FileSpec {
        path: "mailjet.env",
        names: &["MAILJET_API_KEY", "MAILJET_SECRET_KEY", "MISTY_EMAIL_FROM"],
    },
    FileSpec {
        path: "database.env",
        names: &[
            "DB_NAME",
            "DB_USER",
            "DB_MIGRATION_USER",
            "DB_PORT",
            "DB_PASSWORD",
            "DB_MIGRATION_PASSWORD",
        ],
    },
    FileSpec {
        path: "livekit.env",
        names: &[
            "MISTY_LIVEKIT_TCP_PORT",
            "MISTY_LIVEKIT_UDP_PORT",
            "MISTY_LIVEKIT_TURN_UDP_PORT",
            "LIVEKIT_API_SECRET",
        ],
    },
    FileSpec {
        path: "spaces.env",
        names: &["SPACE_LINK_ENCRYPTION_KEY"],
    },
    FileSpec {
        path: "apns.env",
        names: &[
            "APNS_TEAM_ID",
            "APNS_KEY_ID",
            "APNS_BUNDLE_ID",
            "APNS_PRIVATE_KEY",
        ],
    },
    FileSpec {
        path: "misty.env",
        names: &[
            "MISTY_PORT",
            "MISTY_AUTH_SIGNING_KEY",
            "MISTY_AUTH_SIGNING_KEY_PREVIOUS",
            "MISTY_PUSH_VAPID_KEY",
            "MISTY_OPERATOR_TOKEN",
        ],
    },
];

pub(super) const RETIRED: &[&str] = &[
    "AI_GATEWAY_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "NVIDIA_API_KEY",
    "SONIOX_API_KEY",
    "OLLAMA_API_KEY",
    "OPENAI_COMPATIBLE_API_KEY",
    "OPENROUTER_API_KEY",
    "ELEVENLABS_API_KEY",
    "VERCEL_OIDC_TOKEN",
    "MISTY_AGENT_MODEL",
    "MISTY_AGENT_RUNTIME_URL",
    "MISTY_AGENT_RUNTIME_CONTROL_SECRET",
    "MISTY_COMPOSIO_API_KEY",
];

pub(super) const REQUIRED: &[(&str, &str)] = &[
    (
        "CLOUDFLARE_API_TOKEN",
        "misty dev env set CLOUDFLARE_API_TOKEN",
    ),
    (
        "CLOUDFLARE_TUNNEL_TOKEN",
        "misty dev setup cloudflare --hostname <api hostname> --apply",
    ),
    (
        "R2_ACCESS_KEY",
        "misty dev setup cloudflare --apply makes the development bucket",
    ),
    (
        "R2_SECRET_KEY",
        "misty dev setup cloudflare --apply makes the development bucket",
    ),
    ("DB_PASSWORD", "misty dev setup server makes it"),
    ("DB_MIGRATION_PASSWORD", "misty dev setup server makes it"),
    ("LIVEKIT_API_SECRET", "misty dev setup server makes it"),
    (
        "MISTY_OPERATOR_TOKEN",
        "misty dev setup server makes it, or moves it from runtime.env",
    ),
];

pub(super) const EMAIL_SECRETS: [&str; 2] = ["MAILJET_API_KEY", "MAILJET_SECRET_KEY"];

pub(super) const EMAIL_NAMES: [&str; 3] =
    ["MAILJET_API_KEY", "MAILJET_SECRET_KEY", "MISTY_EMAIL_FROM"];

pub(super) const GOOGLE_NAMES: [&str; 2] = ["GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET"];

#[cfg(test)]
pub(super) const APNS_NAMES: [&str; 4] = [
    "APNS_TEAM_ID",
    "APNS_KEY_ID",
    "APNS_BUNDLE_ID",
    "APNS_PRIVATE_KEY",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Always,
    Development,
    Production,
    Optional,
}

pub const SERVER_SETTINGS: &[(&str, Need, &str)] = &[
    (
        "MISTY_URL",
        Need::Always,
        "the API's DNS name, such as api.example.com",
    ),
    (
        "MISTY_OWNER_EMAIL",
        Need::Optional,
        "the owner's email address",
    ),
    ("MISTY_OPEN_SIGNUP", Need::Always, "on or off"),
    ("MISTY_EMAIL", Need::Always, "on or off"),
    (
        "MISTY_SIGNUP_LIMITS",
        Need::Always,
        "a limits object in JSON, or unlimited",
    ),
    (
        "MISTY_SPACE_LEVELS",
        Need::Always,
        "a levels object in JSON, or unlimited",
    ),
    (
        "MISTY_MIN_APP_VERSION",
        Need::Always,
        "a version such as 0.1.0",
    ),
    ("MISTY_HOST_PORT", Need::Always, "a port, such as 8081"),
    (
        "MISTY_API_IMAGE",
        Need::Production,
        "ghcr.io/misty-org/misty-server-api:<commit>",
    ),
    (
        "MISTY_TOOLS_IMAGE",
        Need::Production,
        "ghcr.io/misty-org/misty-server-tools:<commit>",
    ),
];

pub const PROVIDER_SETTINGS: &[(&str, Need, &str)] = &[
    (
        "GOOGLE_CLIENT_ID",
        Need::Optional,
        "the Google OAuth client's ID",
    ),
    (
        "DB_NAME",
        Need::Always,
        "the database's name, such as misty",
    ),
    (
        "DB_USER",
        Need::Always,
        "the API's database role, such as misty_app",
    ),
    (
        "DB_MIGRATION_USER",
        Need::Always,
        "the role that owns the schema, such as misty",
    ),
    (
        "MISTY_PORT",
        Need::Always,
        "the API's port on the Docker network, such as 8080",
    ),
    (
        "MISTY_LIVEKIT_TCP_PORT",
        Need::Always,
        "a port, such as 7881",
    ),
    (
        "MISTY_LIVEKIT_UDP_PORT",
        Need::Always,
        "a port, such as 7882",
    ),
    (
        "MISTY_LIVEKIT_TURN_UDP_PORT",
        Need::Always,
        "a port, such as 3478",
    ),
    (
        "DB_PORT",
        Need::Development,
        "the development database's host port, such as 5435",
    ),
    (
        "R2_ENDPOINT",
        Need::Development,
        "misty dev setup cloudflare --apply makes the development bucket",
    ),
    (
        "R2_BUCKET",
        Need::Development,
        "misty dev setup cloudflare --apply makes the development bucket",
    ),
];

pub const DEVELOPMENT_DEFAULTS: [(&str, &str); 8] = [
    ("MISTY_PORT", "8080"),
    ("DB_NAME", "misty_server"),
    ("DB_USER", "misty_app"),
    ("DB_MIGRATION_USER", "misty"),
    ("DB_PORT", "5435"),
    ("MISTY_LIVEKIT_TCP_PORT", "7881"),
    ("MISTY_LIVEKIT_UDP_PORT", "7882"),
    ("MISTY_LIVEKIT_TURN_UDP_PORT", "3478"),
];

pub const RETIRED_CLIENT_FILES: [&str; 3] = ["gdrive.env", "onedrive.env", "dropbox.env"];

pub fn server_names() -> impl Iterator<Item = &'static str> {
    SERVER_SETTINGS.iter().map(|(name, _, _)| *name)
}

pub fn is_server_name(name: &str) -> bool {
    server_names().any(|known| known == name)
}

pub(super) const REMOVED: &[(&str, &str)] = &[
    (
        "MISTY_RELAY",
        "there is no relay: Misty's computers no longer connect to each other",
    ),
    (
        "MISTY_RELAY_HTTP_PORT",
        "there is no relay: Misty's computers no longer connect to each other",
    ),
    (
        "IROH_RELAY_ACCESS_TOKEN",
        "there is no relay: Misty's computers no longer connect to each other",
    ),
    ("MISTY_CALLS", "calls always run"),
    (
        "MISTY_BLOB_DIR",
        "files are always kept in the bucket (R2_*)",
    ),
    (
        "MISTY_BLOB_SIGNING_KEY",
        "files are always kept in the bucket (R2_*)",
    ),
    (
        "MISTY_ALLOWED_EMAILS",
        "signing up takes an invitation unless MISTY_OPEN_SIGNUP=on",
    ),
    ("MISTY_RELEASE_CHANNEL", "health reports MISTY_ENVIRONMENT"),
    (
        "MISTY_ALLOWED_ORIGINS",
        "the allowed origins are fixed in the server",
    ),
    (
        "MISTY_DEV_ALLOWED_ORIGINS",
        "the allowed origins are fixed in the server",
    ),
    (
        "MISTY_R2_ALLOWED_ORIGINS",
        "the bucket's allowed origins are fixed in the CLI",
    ),
    (
        "MISTY_WEBSITE_URL",
        "the website's address is fixed in the server",
    ),
    (
        "MISTY_COLLAB_URL",
        "the server works it out from its own address",
    ),
    (
        "MISTY_COLLAB_SELF_URL",
        "the server works it out from its own address",
    ),
    (
        "GOOGLE_SIGN_IN_REDIRECT_URL",
        "it is always <API>/auth/google/callback",
    ),
    (
        "TRUST_PROXY_HEADERS",
        "the server always sits behind cloudflared",
    ),
    (
        "TRUSTED_PROXY_CIDRS",
        "the server always sits behind cloudflared",
    ),
    ("DB_MAX_OPEN_CONNS", "the server fixes its connection pool"),
    ("DB_MAX_IDLE_CONNS", "the server fixes its connection pool"),
    (
        "DB_CONN_MAX_LIFETIME",
        "the server fixes its connection pool",
    ),
    (
        "DB_CONN_MAX_IDLE_TIME",
        "the server fixes its connection pool",
    ),
    ("PORT", "the API always listens on 8080"),
    ("MAILJET_FROM_NAME", "email always comes from Misty"),
    (
        "MAILJET_API_BASE_URL",
        "the server always uses Mailjet's own address",
    ),
    (
        "MAILJET_FROM_EMAIL",
        "the sender is MISTY_EMAIL_FROM in mailjet.env",
    ),
    (
        "CLOUDFLARE_ACCOUNT_ID",
        "setup finds it from the token and the hostname",
    ),
    (
        "CLOUDFLARE_ZONE_ID",
        "setup finds it from the token and the hostname",
    ),
    (
        "MISTY_TUNNEL_EXTRA_INGRESS",
        "the server's tunnel carries only the API",
    ),
    ("MISTY_DATA_DIR", "setup always uses /var/lib/misty/pgdata"),
    ("DOCUMENT_SIGNING_KEY", "nothing signs documents any more"),
    (
        "MISTY_DEV_API_TUNNEL_HOSTNAME",
        "the CLI reads the host from MISTY_URL",
    ),
    (
        "MISTY_DEV_API_ORIGIN",
        "the origin is https:// and MISTY_URL, so there is nothing to set",
    ),
    (
        "MISTY_CLOUDFLARE_TUNNEL_NAME",
        "the tunnel is named after the hostname; misty dev setup cloudflare --tunnel-name picks another",
    ),
    ("MISTY_ENVIRONMENT", "Compose sets it"),
    ("MISTY_INSTANCE_NAME", "nothing reads it"),
    ("MISTY_PUBLIC_URL", "nothing reads it"),
    (
        "MISTY_PUBLIC_API_URL",
        "the server works it out from its hostname",
    ),
    ("DB_HOST", "the database's address is fixed in Compose"),
    ("DB_SSLMODE", "the database is reached on Docker's own network"),
    (
        "MISTY_EGRESS_MAX_BYTES_PER_IDENTITY_DAY",
        "the server fixes its limits",
    ),
    (
        "MISTY_EGRESS_MAX_BYTES_PER_DAY",
        "the server fixes its limits",
    ),
    (
        "MISTY_LIBRARY_MAX_FILE_BYTES",
        "the server fixes its limits",
    ),
    (
        "MISTY_CHAT_ATTACHMENT_MAX_FILE_BYTES",
        "the server fixes its limits",
    ),
    (
        "MISTY_NOTE_ATTACHMENT_MAX_FILE_BYTES",
        "the server fixes its limits",
    ),
    (
        "MISTY_DRAWING_ASSET_MAX_FILE_BYTES",
        "the server fixes its limits",
    ),
    (
        "MISTY_R2_UPLOAD_URL_TTL",
        "the server fixes how long file links last",
    ),
    (
        "MISTY_R2_DOWNLOAD_URL_TTL",
        "the server fixes how long file links last",
    ),
];

pub(super) const REMOVED_IN_SHELL: [&str; 3] =
    ["MISTY_TUNNEL_EXTRA_INGRESS", "MISTY_CALLS", "MISTY_RELAY"];

pub(super) const LEFTOVER_FILES: [(&str, &str); 9] = [
    (
        "runtime.env",
        "nothing reads it: MISTY_OPERATOR_TOKEN lives in misty.env and the rest goes in misty.conf [server] or in its provider's file (misty dev setup server moves them); delete it",
    ),
    (
        "compose.env",
        "nothing reads it: MISTY_API_IMAGE and MISTY_TOOLS_IMAGE go in misty.conf [server] (misty dev setup server moves them); delete it",
    ),
    ("core.env", "nothing reads it; delete it"),
    ("crypto/documents.env", "nothing reads it; delete it"),
    (
        "crypto/database.env",
        "it belongs directly in this folder: move it up (mv crypto/database.env database.env)",
    ),
    (
        "crypto/livekit.env",
        "it belongs directly in this folder: move it up (mv crypto/livekit.env livekit.env)",
    ),
    (
        "crypto/spaces.env",
        "it belongs directly in this folder: move it up (mv crypto/spaces.env spaces.env)",
    ),
    (
        "crypto/misty.env",
        "it belongs directly in this folder: move it up (mv crypto/misty.env misty.env)",
    ),
    (
        "crypto/iroh-relay.env",
        "nothing reads it: there is no relay any more; delete it",
    ),
];

pub(super) const IGNORED_FILES: &[&str] = &["crypto/journal.env"];

pub(super) fn ignored(name: &str) -> bool {
    name.starts_with("JOURNAL_COLLAB_")
        || matches!(
            name,
            "PARTYKIT_HOST"
                | "MISTY_CLOUDFLARE_WORKER_HOST"
                | "MISTY_CLOUDFLARE_WORKER_NAME"
                | "MISTY_DEV_CALLS_HOSTNAME"
        )
}
