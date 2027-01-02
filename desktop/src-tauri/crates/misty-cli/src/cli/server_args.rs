use super::*;

#[derive(Debug, Args)]
pub(super) struct Server {
    #[command(subcommand)]
    pub(super) command: ServerCommand,
}

#[derive(Debug, Subcommand)]
pub(super) enum ServerCommand {
    /// Start every local service, wait for readiness, and return with a status summary.
    Up {
        #[arg(long)]
        no_build: bool,
        /// Stream underlying build output.
        #[arg(long)]
        verbose: bool,
        /// Also open the dashboard in your browser. It needs the cloud extension.
        #[arg(long)]
        gui: bool,
    },
    /// Show service health and any unfinished or failed setup jobs. `misty server status` is about the server the app
    /// uses.
    #[command(alias = "status")]
    Health,
    Url,
    /// Stop every local service.
    Down {
        /// Also delete the server's data volumes.
        #[arg(long)]
        volumes: bool,
    },
    /// Show recent service logs; add --follow to stream.
    Logs {
        service: Option<String>,
        #[arg(long)]
        follow: bool,
        #[arg(long, default_value_t = 100)]
        tail: u32,
    },
    /// Read and settle what people reported, on the development server or, with --ssh, on one you
    /// deployed. Reports hold private messages, so they are shown here and saved nowhere.
    Reports(server::reports::Reports),
    /// Run the Go suite against a test database in the development stack's PostgreSQL.
    Test {
        /// Use a disposable PostgreSQL container instead, as the git hooks do.
        #[arg(long)]
        isolated: bool,
        /// Arguments for go test, such as ./internal/... -run Name.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
    /// Run goose on the server's migrations, e.g. `misty server goose up`.
    Goose {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true)]
        arguments: Vec<String>,
    },
    /// Run the whole production stack against a fake Cloudflare API, then remove it.
    StackTest,
    R2 {
        #[command(subcommand)]
        command: R2Command,
    },
}

#[derive(Debug, Subcommand)]
pub(super) enum R2Command {
    ConfigureCors {
        #[arg(long)]
        apply: bool,
    },
}
