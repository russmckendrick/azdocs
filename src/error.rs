use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}")]
    Invalid(String),
    #[error("credential store: {0}")]
    Secret(String),
    #[error("configuration changed on disk; reload before saving")]
    Conflict,
    #[error("no config file found (tried: {})", paths_tried.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))]
    NotFound { paths_tried: Vec<PathBuf> },
    #[error("failed to read config file {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to parse config file {path}: {source}")]
    Parse {
        path: PathBuf,
        source: Box<ConfigParseError>,
    },
    #[error("missing required config value `{0}` (set it in azdocs.toml or via {1})")]
    MissingValue(&'static str, &'static str),
    #[error("invalid branding color `{value}` for `{field}` (expected #rrggbb)")]
    InvalidColor { field: &'static str, value: String },
    #[error("failed to read branding logo {path}: {source}")]
    LogoRead {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(
        "unsupported branding logo format `{path}` (expected .png, .jpg, .jpeg, .gif, or .svg)"
    )]
    LogoFormat { path: PathBuf },
    #[error("failed to read branding font dir {path}: {source}")]
    FontDirRead {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    Theme(#[from] ThemeError),
    #[error(transparent)]
    Labels(#[from] LabelsError),
}

#[derive(Debug, thiserror::Error)]
pub enum LabelsError {
    #[error("unknown labels `{name}` (available: {available})")]
    Unknown { name: String, available: String },
    #[error("failed to parse labels {path}: {source}")]
    Parse {
        path: String,
        source: Box<toml::de::Error>,
    },
    #[error("failed to read user labels dir {path}: {source}")]
    ReadDir {
        path: String,
        source: std::io::Error,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("unknown theme `{name}` (available: {available})")]
    Unknown { name: String, available: String },
    #[error("failed to parse theme {path}: {source}")]
    Parse {
        path: String,
        source: Box<toml::de::Error>,
    },
    #[error("failed to read user theme dir {path}: {source}")]
    ReadDir {
        path: String,
        source: std::io::Error,
    },
    #[error("invalid color expression `{expr}` for `{field}` ({reason})")]
    Color {
        field: String,
        expr: String,
        reason: String,
    },
    #[error(
        "theme `{theme}` names cover background `{file}`, which does not exist (available: {available})"
    )]
    UnknownBackground {
        theme: String,
        file: String,
        available: String,
    },
    #[error(
        "theme `{theme}` cover background `{file}` has an unknown placeholder `{{{{{placeholder}}}}}`"
    )]
    BackgroundPlaceholder {
        theme: String,
        file: String,
        placeholder: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("token request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("token endpoint returned HTTP {status}: {detail}")]
    Rejected { status: u16, detail: String },
    #[error("invalid token response: {0}")]
    InvalidResponse(String),
}

#[derive(Debug, thiserror::Error)]
pub enum ArgError {
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error("resource graph request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("resource graph returned HTTP {status}: {detail}")]
    Api { status: u16, detail: String },
    #[error("still throttled after {attempts} attempts")]
    ThrottledOut { attempts: u32 },
    #[error("gave up after {attempts} attempts; last failure: {last}")]
    RetriesExhausted { attempts: u32, last: Box<ArgError> },
    #[error("invalid resource graph response: {0}")]
    InvalidResponse(String),
    #[error("resource graph returned incomplete results without a continuation token")]
    Truncated,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("this database contains multiple tenants; select one with --tenant")]
    TenantSelectionRequired,
    #[error("cannot compare snapshots from different tenants")]
    CrossTenantComparison,
    #[error("invalid stored evidence metadata: {0}")]
    Json(#[from] serde_json::Error),
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("snapshot `{0}` not found")]
    SnapshotNotFound(String),
    #[error("no snapshots stored yet — run `azdocs collect` first")]
    NoSnapshots,
    #[error("database {0} does not exist — run `azdocs collect` first")]
    DatabaseMissing(PathBuf),
    #[error(
        "database schema version {found} is newer than this azdocs supports ({supported}); upgrade azdocs"
    )]
    SchemaTooNew { found: usize, supported: usize },
    #[error(
        "database schema version {found} needs migrating to {required}; run `azdocs snapshots verify` or any collect"
    )]
    MigrationRequired { found: usize, required: usize },
    #[error("stored snapshot `{snapshot}` is still being written")]
    SnapshotRunning { snapshot: String },
}

/// A stored value this build cannot decode. Surfaced through
/// `rusqlite::Error::FromSqlConversionFailure` so callers see the column.
#[derive(Debug, thiserror::Error)]
#[error("cannot decode stored {column}: `{value}`")]
pub struct StoreDecodeError {
    pub column: &'static str,
    pub value: String,
}

#[derive(Debug, thiserror::Error)]
pub enum DiagramError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("invalid SVG: {0}")]
    Svg(#[from] usvg::Error),
    #[error("cannot allocate a {width}x{height} pixel buffer")]
    Pixmap { width: u32, height: u32 },
    #[error("PNG encoding failed: {0}")]
    PngEncode(String),
}

#[derive(Debug, thiserror::Error)]
pub enum IacError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("failed to write IaC file {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to serialise JSON value: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum QueryPackError {
    #[error("failed to parse query definition {path}: {source}")]
    Parse {
        path: String,
        source: Box<toml::de::Error>,
    },
    #[error("query definition {path}: {reason}")]
    Invalid { path: String, reason: String },
    #[error("duplicate query name `{name}` ({first} and {second})")]
    Duplicate {
        name: String,
        first: String,
        second: String,
    },
    #[error("failed to read user query dir {path}: {source}")]
    ReadDir {
        path: String,
        source: std::io::Error,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum KqlError {
    #[error("cannot read the query: {0}")]
    Syntax(String),
    #[error("the sample's query engine does not know {0}")]
    Unsupported(String),
}

/// The sample estate's files are edited by hand, so each says where to look.
#[derive(Debug, thiserror::Error)]
pub enum SampleError {
    #[error("failed to read {file}: {source}")]
    Read {
        file: String,
        source: std::io::Error,
    },
    #[error("failed to parse {file}: {source}")]
    Parse {
        file: String,
        source: Box<toml::de::Error>,
    },
    #[error("{entry}: {problem}")]
    Entry { entry: String, problem: String },
    #[error("query `{query}`: {source}")]
    Query { query: String, source: KqlError },
    #[error(transparent)]
    Pack(#[from] QueryPackError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Each reads on after "was not installed:" or "could not look for updates:".
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("GitHub could not be reached")]
    Unreachable(#[source] reqwest::Error),
    #[error("GitHub did not answer in time")]
    Quiet(#[source] reqwest::Error),
    #[error("GitHub answered with HTTP {0}")]
    Status(u16),
    #[error("GitHub’s answer made no sense")]
    Answer,
    #[error("what GitHub sent is far too large")]
    TooLarge,
    #[error("this release has no Mac app with a checksum")]
    NoImage,
    #[error("the download could not be saved: {0}")]
    Save(#[source] std::io::Error),
    #[error("the download does not match its checksum, so it was not used")]
    Checksum,
    #[error("the download has no app in it")]
    NoApp,
    #[error("the download is not the version it should be")]
    WrongApp,
    #[error("the new app’s signature is not valid")]
    Signature,
    #[error("this copy is not signed, so an update cannot be checked against it")]
    Unsigned,
    #[error("the new app is signed by someone else")]
    OtherSigner,
    #[error("macOS would not open the new app")]
    Refused,
    #[error("this account cannot change {0}")]
    Folder(String),
    #[error("{program} would not run: {source}")]
    Tool {
        program: &'static str,
        source: std::io::Error,
    },
}

impl From<reqwest::Error> for UpdateError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Quiet(error)
        } else {
            Self::Unreachable(error)
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("invalid TOML or unknown field at line {line}, column {column}")]
pub struct ConfigParseError {
    pub line: usize,
    pub column: usize,
}
impl ConfigParseError {
    pub fn new(error: &toml::de::Error, input: &str) -> Self {
        let offset = error
            .span()
            .map(|span| span.start)
            .unwrap_or(0)
            .min(input.len());
        let prefix = &input.as_bytes()[..offset];
        let line = prefix.iter().filter(|b| **b == b'\n').count() + 1;
        let column = prefix
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(offset + 1, |last| offset - last);
        Self { line, column }
    }
}
