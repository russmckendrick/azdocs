use std::path::PathBuf;

use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};

// The arg enums below are part of this crate's public API — the desktop builds
// `ReportArgs`/`DiagramArgs` from them — so the trait needed to parse one from
// a string is re-exported rather than making every consumer depend on clap.
pub use clap::ValueEnum as ArgValue;
use clap_complete::Shell;

/// Audit and document an Azure estate using Azure Resource Graph.
///
/// Collects resource data with read-only credentials into a local SQLite
/// database, then exports reports (Markdown, HTML, CSV, XLSX, PDF, DOCX) and
/// diagrams (draw.io, Mermaid, SVG, PNG) without further network access.
#[derive(Debug, Parser)]
#[command(name = "azdocs", version, propagate_version = true)]
pub struct Cli {
    /// Path to the config file (default: ./azdocs.toml, then platform config dir)
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Path to the SQLite database (overrides config)
    #[arg(long, global = true, value_name = "PATH")]
    pub db: Option<PathBuf>,

    /// Tenant reference or tenant UUID; required when selection is ambiguous
    #[arg(long, global = true, value_name = "REFERENCE")]
    pub tenant: Option<String>,

    /// Increase log verbosity (-v info, -vv debug)
    #[arg(short, long, global = true, action = ArgAction::Count)]
    pub verbose: u8,

    /// Disable coloured output
    #[arg(long, global = true)]
    pub no_color: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[cfg(feature = "mcp")]
const MCP_EXAMPLES: &str = "\
Set it up in Claude Code:
  claude mcp add --scope user azdocs -- azdocs mcp

Then ask for what you want, for example:
  \"What changed in our Azure estate since last month?\"

The assistant can read stored snapshots and write exports. It cannot collect
from Azure or see credentials.";

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create an azdocs.toml config file interactively
    Init {
        /// Overwrite an existing config file
        #[arg(long)]
        force: bool,
        /// Fail instead of prompting when values are missing; identity comes
        /// from AZDOCS_TENANT_ID and AZDOCS_CLIENT_ID
        #[arg(long)]
        non_interactive: bool,
        /// Reference the client secret through this environment variable
        /// instead of storing it in the OS credential store
        #[arg(long, value_name = "VAR")]
        secret_env: Option<String>,
    },

    /// Validate config, acquire a token, and run a probe query
    Check {
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },

    /// Inspect, validate, migrate or update configuration securely
    #[command(subcommand)]
    Config(ConfigCommand),

    /// Run the query pack and store the results as a new snapshot
    Collect(CollectArgs),

    /// List, inspect, diff, and prune stored snapshots
    #[command(subcommand)]
    Snapshots(SnapshotsCommand),

    /// Export reports from a stored snapshot
    Report(ReportArgs),

    /// Export diagrams from a stored snapshot
    Diagram(DiagramArgs),

    /// Export starter Infrastructure-as-Code (Bicep, Terraform, Azure CLI) from a stored snapshot
    Iac(IacArgs),

    /// List, inspect, and run individual queries
    #[command(subcommand)]
    Query(QueryCommand),

    /// Browse a stored snapshot in an interactive TUI
    Browse {
        /// Snapshot id or "latest"
        #[arg(long, default_value = "latest")]
        snapshot: String,
    },

    /// Write a sample estate, Contoso, as a database to try azdocs with
    Sample(SampleArgs),

    /// Open the desktop app
    #[cfg(feature = "app")]
    App {
        /// SQLite database to open (default: the configured one)
        database: Option<PathBuf>,
    },

    /// Let an AI assistant read your snapshots: an MCP server on stdin and
    /// stdout, started by the assistant rather than by hand
    #[cfg(feature = "mcp")]
    #[command(after_help = MCP_EXAMPLES)]
    Mcp,

    /// Take website screenshots for the desktop app, which starts this itself
    #[cfg(feature = "app")]
    #[command(hide = true)]
    CaptureHost,

    /// Write the man page to stdout
    #[command(hide = true)]
    Man,

    /// Generate shell completions
    Completions {
        /// Shell to generate completions for
        shell: Shell,
    },
}

#[derive(Debug, Args)]
pub struct SampleArgs {
    /// Database file to write; it must not exist yet
    #[arg(value_name = "FILE")]
    pub path: PathBuf,

    /// Date of the newest snapshot, as YYYY-MM-DD; the others count back from
    /// it (default: this morning)
    #[arg(long, value_name = "DATE")]
    pub date: Option<chrono::NaiveDate>,

    /// Render this estate file instead of Contoso
    #[arg(long, value_name = "FILE")]
    pub estate: Option<PathBuf>,
}

/// How a command prints its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Table,
    Json,
}

/// Which snapshot outcomes make `collect` exit non-zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FailOn {
    /// Exit non-zero when any query failed
    Partial,
    /// Exit non-zero only when every query failed
    Failed,
}

#[derive(Debug, Args)]
pub struct CollectArgs {
    /// Subscription ids to collect (default: all visible to the credential)
    #[arg(long, value_delimiter = ',', value_name = "ID", value_parser = crate::config::document::parse_subscription_id)]
    pub subscriptions: Vec<String>,

    /// Only run queries in these categories
    #[arg(long, value_delimiter = ',', value_name = "CATEGORY")]
    pub categories: Vec<String>,

    /// Only run these named queries
    #[arg(long, value_delimiter = ',', value_name = "NAME")]
    pub queries: Vec<String>,

    /// Skip these named queries
    #[arg(long, value_delimiter = ',', value_name = "NAME")]
    pub skip_queries: Vec<String>,

    /// Free-text note stored with the snapshot
    #[arg(long)]
    pub notes: Option<String>,

    /// Maximum concurrent queries (overrides config)
    #[arg(long, value_parser = crate::config::document::parse_concurrency)]
    pub concurrency: Option<usize>,

    /// List the queries and subscriptions a run would use without contacting
    /// Azure or writing a snapshot
    #[arg(long)]
    pub dry_run: bool,

    /// Print only the final snapshot line
    #[arg(long)]
    pub quiet: bool,

    /// Snapshot outcome that makes the command exit non-zero
    #[arg(long, value_enum, default_value_t = FailOn::Failed)]
    pub fail_on: FailOn,
}

#[derive(Debug, Subcommand)]
pub enum SnapshotsCommand {
    /// List stored snapshots
    List {
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },
    /// Show a snapshot's summary and query run details
    Show {
        /// Snapshot id or "latest"
        #[arg(default_value = "latest")]
        snapshot: String,
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },
    /// Compare two snapshots: added, removed, and changed resources
    Diff {
        /// Older snapshot id
        a: String,
        /// Newer snapshot id or "latest"
        b: String,
        #[arg(long, value_enum, default_value_t = DiffFormat::Table)]
        format: DiffFormat,
    },
    /// Delete one snapshot by id
    Delete {
        /// Snapshot id (or unique prefix)
        snapshot: String,
        /// Do not ask for confirmation
        #[arg(long)]
        yes: bool,
        /// Delete even if the snapshot is still marked running
        #[arg(long)]
        force: bool,
        /// Reclaim file space afterwards
        #[arg(long)]
        vacuum: bool,
    },
    /// Delete old snapshots (running snapshots are never selected)
    Prune {
        /// Keep the most recent N snapshots
        #[arg(long, value_name = "N")]
        keep: Option<usize>,
        /// Delete snapshots older than this many days
        #[arg(long, value_name = "DAYS")]
        older_than: Option<u32>,
        /// Do not ask for confirmation
        #[arg(long)]
        yes: bool,
        /// Reclaim file space afterwards
        #[arg(long)]
        vacuum: bool,
    },
    /// Check database integrity, apply pending migrations and reconcile
    /// abandoned collects
    Verify {
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DiffFormat {
    Table,
    Md,
    Json,
}

#[derive(Debug, Args)]
pub struct ReportArgs {
    /// Snapshot id or "latest"
    #[arg(long, default_value = "latest")]
    pub snapshot: String,

    /// Report format to generate
    #[arg(long, value_enum, default_value_t = ReportFormat::Md)]
    pub format: ReportFormat,

    /// Which report to make, for PDF, Word and PowerPoint
    #[arg(long, value_enum, value_name = "REPORT", default_value_t = PrintedReport::Full)]
    pub report: PrintedReport,

    /// Print everything the report covers, with nothing cut: every resource
    /// and connection, or every finding and its evidence. The overview is
    /// the default
    // The old name asked for a separate technical reference; scripts that
    // pass it still get the detail it held.
    #[arg(long, default_value_t = false, alias = "include-reference")]
    pub everything: bool,

    /// Theme for styled reports (overrides [branding] theme)
    #[arg(long, value_name = "NAME")]
    pub theme: Option<String>,

    /// Output directory (default: ./output)
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,

    /// Restrict the report to one subscription id
    #[arg(long, value_name = "ID")]
    pub subscription: Option<String>,

    /// Restrict the report to one resource group name (needs --subscription
    /// when the name repeats across subscriptions)
    #[arg(long, value_name = "NAME")]
    pub resource_group: Option<String>,

    /// Only include findings at this severity or higher
    #[arg(long, value_enum, value_name = "LEVEL")]
    pub severity: Option<SeverityArg>,
}

impl ReportArgs {
    pub fn depth(&self) -> crate::report::ReportDepth {
        if self.everything {
            crate::report::ReportDepth::Everything
        } else {
            crate::report::ReportDepth::Overview
        }
    }

    pub fn scope(&self) -> crate::report::ReportScope {
        crate::report::ReportScope {
            subscription: self.subscription.clone(),
            resource_group: self.resource_group.clone(),
            min_severity: self.severity.map(Into::into),
        }
    }
}

/// `--report` on the command line; mirrors `report::ReportKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PrintedReport {
    /// What is deployed, where it runs and how it connects
    Infrastructure,
    /// What needs attention, in the order to fix it
    Findings,
    /// Both in one document, with every resource and finding listed behind
    Full,
}

impl From<PrintedReport> for crate::report::ReportKind {
    fn from(value: PrintedReport) -> Self {
        match value {
            PrintedReport::Infrastructure => Self::Infrastructure,
            PrintedReport::Findings => Self::Findings,
            PrintedReport::Full => Self::Full,
        }
    }
}

/// `--severity` on the command line; mirrors `model::Severity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SeverityArg {
    High,
    Medium,
    Low,
    Info,
}

impl From<SeverityArg> for crate::model::Severity {
    fn from(value: SeverityArg) -> Self {
        match value {
            SeverityArg::High => Self::High,
            SeverityArg::Medium => Self::Medium,
            SeverityArg::Low => Self::Low,
            SeverityArg::Info => Self::Info,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ReportFormat {
    Md,
    Html,
    Csv,
    Xlsx,
    Pdf,
    Docx,
    /// A summary to present, for PowerPoint
    Pptx,
    All,
}

#[derive(Debug, Args)]
pub struct DiagramArgs {
    /// Snapshot id or "latest"
    #[arg(long, default_value = "latest")]
    pub snapshot: String,

    /// Diagram type to generate
    #[arg(long = "type", value_enum)]
    pub diagram_type: DiagramType,

    /// Diagram format to generate
    #[arg(long, value_enum, default_value_t = DiagramFormat::Drawio)]
    pub format: DiagramFormat,

    /// Restrict to one subscription id
    #[arg(long, value_name = "ID")]
    pub subscription: Option<String>,

    /// Restrict to one resource group name
    #[arg(long, value_name = "NAME")]
    pub resource_group: Option<String>,

    /// Output file path (default: ./output/azdocs-<type>.<ext>); treated as
    /// a directory for the fan-out types (vnets, resource-groups)
    #[arg(long, value_name = "PATH")]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DiagramType {
    Hierarchy,
    Resources,
    Network,
    /// One diagram per virtual network
    Vnets,
    /// One diagram per resource group
    ResourceGroups,
    /// Multi-sheet draw.io file: an index, networks, regions and each resource group
    Workbook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DiagramFormat {
    Drawio,
    Mermaid,
    Svg,
    Png,
    /// draw.io + Mermaid
    Both,
    /// Every applicable format
    All,
}

impl DiagramType {
    /// The name this type is spelled with on the command line.
    ///
    /// Delegates to clap rather than repeating the kebab-case table, so a path
    /// built from this can never name something `azdocs diagram --type` would
    /// reject. The desktop builds export paths from it too.
    pub fn slug(self) -> String {
        self.to_possible_value()
            // Statically infallible: no variant is `#[value(skip)]`.
            .expect("every DiagramType variant is a clap possible value")
            .get_name()
            .to_owned()
    }
}

impl DiagramType {
    /// Why this type cannot be rendered in `format`, if it cannot.
    ///
    /// Only the workbook restricts anything. Callers decide the policy — the
    /// CLI skips Mermaid with a note when you asked for `all` but errors when
    /// you named it, the desktop always errors because its formats are ticked
    /// explicitly — but the rule and its explanation live here so the two
    /// cannot tell the user different things.
    pub fn unsupported_reason(self, format: DiagramFormat) -> Option<&'static str> {
        (self == Self::Workbook && format == DiagramFormat::Mermaid).then_some(
            "the workbook is a multi-sheet draw.io file and Mermaid has no sheet \
             concept — use drawio, or svg/png for per-sheet rasters",
        )
    }
}

impl DiagramFormat {
    /// File extension for a single-format render.
    ///
    /// `None` for `Both`/`All`, which name a set rather than a format and must
    /// go through [`expand_formats`](crate::commands::diagram::expand_formats)
    /// first. This cannot come from clap: Mermaid is spelled `mermaid` on the
    /// command line but writes `.mmd`.
    pub fn extension(self) -> Option<&'static str> {
        Some(match self {
            Self::Drawio => "drawio",
            Self::Mermaid => "mmd",
            Self::Svg => "svg",
            Self::Png => "png",
            Self::Both | Self::All => return None,
        })
    }
}

#[derive(Debug, Args)]
pub struct IacArgs {
    /// Snapshot id or "latest"
    #[arg(long, default_value = "latest")]
    pub snapshot: String,

    /// IaC format to generate
    #[arg(long, value_enum, default_value_t = IacFormat::All)]
    pub format: IacFormat,

    /// Restrict to one subscription id
    #[arg(long, value_name = "ID")]
    pub subscription: Option<String>,

    /// Restrict to one resource group name
    #[arg(long, value_name = "NAME")]
    pub resource_group: Option<String>,

    /// Output directory (default: ./output)
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
}

impl IacArgs {
    pub fn scope(&self) -> crate::report::ReportScope {
        crate::report::ReportScope {
            subscription: self.subscription.clone(),
            resource_group: self.resource_group.clone(),
            min_severity: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum IacFormat {
    Azcli,
    Bicep,
    Terraform,
    All,
}

#[derive(Debug, Subcommand)]
pub enum QueryCommand {
    /// List available queries (built-in and user-defined)
    List {
        /// Only list queries in this category
        #[arg(long)]
        category: Option<String>,
        #[arg(long, value_enum, default_value_t = OutputFormat::Table)]
        format: OutputFormat,
    },
    /// Print a query's KQL
    Show {
        /// Query name
        name: String,
    },
    /// Run one query live against Azure Resource Graph and print the results
    Run {
        /// Query name, path to a .toml/.kql file, or "-" for stdin
        query: String,
        #[arg(long, value_enum, default_value_t = QueryOutputFormat::Table)]
        format: QueryOutputFormat,
        /// Subscription ids to scope the query to
        #[arg(long, value_delimiter = ',', value_name = "ID", value_parser = crate::config::document::parse_subscription_id)]
        subscriptions: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum QueryOutputFormat {
    Table,
    Json,
    Csv,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Show redacted settings and the resolved tenant values
    Show,
    /// Validate configuration without acquiring Azure credentials
    Validate,
    /// Migrate legacy credentials to a named tenant and the OS credential store
    Migrate {
        #[arg(long, default_value = "default")]
        reference: String,
        #[arg(long, default_value = "Default tenant")]
        name: String,
    },
    /// Replace a tenant secret in the OS credential store (never pass it as an argument)
    SetSecret {
        /// Read a secret from stdin instead of an interactive password prompt
        #[arg(long)]
        stdin: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_asserts_valid_definition() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn collect_parses_comma_separated_subscriptions() {
        let a = "11111111-1111-4111-8111-111111111111";
        let b = "22222222-2222-4222-8222-222222222222";
        let cli = Cli::parse_from(["azdocs", "collect", "--subscriptions", &format!("{a},{b}")]);
        let Command::Collect(args) = cli.command else {
            panic!("expected collect subcommand");
        };
        assert_eq!(args.subscriptions, vec![a, b]);
    }

    #[test]
    fn unit_collect_rejects_concurrency_outside_range() {
        for value in ["0", "65"] {
            assert!(
                Cli::try_parse_from(["azdocs", "collect", "--concurrency", value]).is_err(),
                "{value} must be rejected"
            );
        }
        assert!(Cli::try_parse_from(["azdocs", "collect", "--concurrency", "8"]).is_ok());
    }

    #[test]
    fn unit_collect_rejects_non_uuid_subscription() {
        assert!(Cli::try_parse_from(["azdocs", "collect", "--subscriptions", "prod"]).is_err());
        assert!(
            Cli::try_parse_from([
                "azdocs",
                "collect",
                "--subscriptions",
                "11111111-1111-4111-8111-111111111111"
            ])
            .is_ok()
        );
    }

    #[test]
    fn unit_collect_defaults_fail_on_to_failed() {
        let cli = Cli::parse_from(["azdocs", "collect"]);
        let Command::Collect(args) = cli.command else {
            panic!("expected collect subcommand");
        };
        assert_eq!(args.fail_on, FailOn::Failed);
        assert!(!args.dry_run && !args.quiet);
    }

    #[test]
    fn diagram_requires_type() {
        let result = Cli::try_parse_from(["azdocs", "diagram"]);
        assert!(result.is_err());
    }

    #[test]
    fn report_parses_scope_flags() {
        let cli = Cli::parse_from([
            "azdocs",
            "report",
            "--subscription",
            "sub-1",
            "--resource-group",
            "RG-App",
            "--severity",
            "medium",
        ]);
        let Command::Report(args) = cli.command else {
            panic!("expected report subcommand");
        };
        let scope = args.scope();
        assert_eq!(scope.subscription.as_deref(), Some("sub-1"));
        assert_eq!(scope.resource_group.as_deref(), Some("RG-App"));
        assert_eq!(scope.min_severity, Some(crate::model::Severity::Medium));
    }

    #[test]
    fn report_parses_theme_override() {
        let cli = Cli::parse_from(["azdocs", "report", "--theme", "house-style"]);
        let Command::Report(args) = cli.command else {
            panic!("expected report subcommand");
        };

        assert_eq!(args.theme.as_deref(), Some("house-style"));
    }

    #[test]
    fn iac_defaults_to_all_and_parses_scope() {
        let cli = Cli::parse_from([
            "azdocs",
            "iac",
            "--subscription",
            "sub-prod",
            "--resource-group",
            "rg-app",
        ]);
        let Command::Iac(args) = cli.command else {
            panic!("expected iac subcommand");
        };
        assert_eq!(args.format, IacFormat::All);
        assert_eq!(args.snapshot, "latest");
        assert_eq!(args.subscription.as_deref(), Some("sub-prod"));
        assert_eq!(args.resource_group.as_deref(), Some("rg-app"));
    }
}
