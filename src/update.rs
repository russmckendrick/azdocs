//! Finding a newer release of azdocs, and putting it in place.
//!
//! Only the desktop app asks. Nothing here reads the store, the configuration
//! or a credential, and the request says nothing about any of them.
//!
//! A Mac app that was put in place by hand can replace itself. The disk image
//! is checked against its published checksum, and the app inside against the
//! installed one's signature, before anything is moved. A copy that Homebrew or
//! a system package installed is left to them.

use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use crate::error::UpdateError;

type Result<T> = std::result::Result<T, UpdateError>;

const LATEST: &str = "https://api.github.com/repos/russmckendrick/azdocs/releases/latest";
/// Every file and page of a release is under this.
const PUBLISHED: &str = "https://github.com/russmckendrick/azdocs/releases/";
/// The page of the latest release.
pub const RELEASES: &str = "https://github.com/russmckendrick/azdocs/releases/latest";
/// What updates a copy that Homebrew installed.
pub const UPGRADE: &str = "brew upgrade --cask azdocs";

/// The names the release workflow gives the disk image and the app in it.
const IMAGE: &str = "azdocs-desktop-macos-arm64.dmg";
const APP: &str = "azdocs.app";
const IDENTIFIER: &str = "dev.azdocs.desktop";
/// The cask, and the one it replaced after 0.4.
const CASKS: [&str; 2] = ["azdocs", "azdocs-desktop"];
/// Where Homebrew lives: on Apple silicon, then on Intel.
const BREW: [&str; 2] = ["/opt/homebrew", "/usr/local"];

/// Far more than either needs.
const MOST_IMAGE: u64 = 512 * 1024 * 1024;
const MOST_TEXT: u64 = 2 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(30);

/// A version as releases are tagged: three whole numbers. A tag with anything
/// after them is not one that is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|p| {
            let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| p.parse().ok()).flatten()
        });
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// The version of this build.
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self(0, 0, 0))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// Its page on GitHub, with its notes and files.
    pub page: String,
    /// The disk image's size in bytes, or 0 when it is not known.
    pub size: u64,
    /// The disk image and its checksum file, if the release has both.
    image: Option<(String, String)>,
}

impl Release {
    pub fn new(version: Version, size: u64) -> Self {
        Self {
            version,
            page: RELEASES.to_owned(),
            size,
            image: None,
        }
    }
}

/// How this copy was installed, which says how it is updated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// A Mac app put in place by hand. It replaces itself.
    Direct(PathBuf),
    /// From the Homebrew cask.
    Homebrew,
    /// From the Windows installer, the DEB package or an archive.
    Package,
    /// Run by macOS from a temporary copy, as it does for an app opened from
    /// its disk image. It has to be moved to Applications first.
    Translocated,
    /// Run from a build folder.
    Development,
}

impl Install {
    /// How the running program was installed.
    pub fn find() -> Self {
        if cfg!(debug_assertions) {
            return Self::Development;
        }
        // Started through Homebrew's link, the path is the link's.
        match std::env::current_exe().and_then(|exe| exe.canonicalize()) {
            Ok(exe) => Self::of(&exe, &BREW.map(Path::new), cfg!(target_os = "macos")),
            Err(_) => Self::Development,
        }
    }

    fn of(exe: &Path, brew: &[&Path], mac: bool) -> Self {
        let inside = |name: &str| exe.components().any(|c| c.as_os_str() == name);
        if inside("target") {
            return Self::Development;
        }
        if !mac {
            return Self::Package;
        }
        // It is at Name.app/Contents/MacOS/name.
        let bundle = exe
            .ancestors()
            .nth(3)
            .filter(|b| b.extension().is_some_and(|e| e == "app"));
        let Some(bundle) = bundle else {
            return Self::Development;
        };
        if inside("AppTranslocation") {
            return Self::Translocated;
        }
        let in_applications = bundle.parent().is_some_and(|p| p.ends_with("Applications"));
        if in_applications && brew.iter().any(|prefix| has_cask(prefix)) {
            Self::Homebrew
        } else {
            Self::Direct(bundle.to_path_buf())
        }
    }

    /// Whether a newer release is worth looking for.
    pub fn can_check(&self) -> bool {
        matches!(self, Self::Direct(_) | Self::Homebrew | Self::Package)
    }
}

fn has_cask(prefix: &Path) -> bool {
    CASKS.iter().any(|cask| {
        // Removing a cask can leave its hidden metadata folder.
        std::fs::read_dir(prefix.join("Caskroom").join(cask)).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|e| !e.file_name().to_string_lossy().starts_with('.'))
        })
    })
}

#[derive(Deserialize)]
struct Answer {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Asks GitHub, and fetches from it.
pub struct Updater {
    client: reqwest::Client,
    latest: String,
    published: String,
}

impl Updater {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: client().https_only(true).build()?,
            latest: LATEST.to_owned(),
            published: PUBLISHED.to_owned(),
        })
    }

    /// The latest release, if it is newer than `current`.
    pub async fn check(&self, current: Version) -> Result<Option<Release>> {
        let release = self.read(&self.text(&self.latest).await?)?;
        Ok(Some(release).filter(|r| r.version > current))
    }

    fn read(&self, json: &str) -> Result<Release> {
        let answer: Answer = serde_json::from_str(json).map_err(|_| UpdateError::Answer)?;
        if answer.draft || answer.prerelease {
            return Err(UpdateError::Answer);
        }
        let version = Version::parse(&answer.tag_name).ok_or(UpdateError::Answer)?;
        // One is opened in a browser and the others are fetched, so all have to
        // be where they are expected.
        let ours = |url: &str| url.starts_with(&self.published);
        let page = Some(answer.html_url)
            .filter(|page| ours(page))
            .unwrap_or_else(|| RELEASES.to_owned());
        let find = |name: &str| {
            answer
                .assets
                .iter()
                .find(|a| a.name == name && ours(&a.browser_download_url))
        };
        let image = find(IMAGE);
        let sum = find(&format!("{IMAGE}.sha256"));
        Ok(Release {
            version,
            page,
            size: image.map_or(0, |a| a.size),
            image: image.zip(sum).map(|(image, sum)| {
                (
                    image.browser_download_url.clone(),
                    sum.browser_download_url.clone(),
                )
            }),
        })
    }

    async fn get(&self, url: &str) -> Result<reqwest::Response> {
        let response = self.client.get(url).send().await?;
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(UpdateError::Status(response.status().as_u16()))
        }
    }

    async fn text(&self, url: &str) -> Result<String> {
        let mut response = self.get(url).await?;
        let mut bytes = Vec::new();
        while let Some(part) = response.chunk().await? {
            bytes.extend_from_slice(&part);
            if bytes.len() as u64 > MOST_TEXT {
                return Err(UpdateError::TooLarge);
            }
        }
        String::from_utf8(bytes).map_err(|_| UpdateError::Answer)
    }

    /// Fetch the disk image into `folder` and check it against its checksum,
    /// saying how many bytes have come. One that does not match is not kept.
    pub async fn download(
        &self,
        release: &Release,
        folder: &Path,
        progress: impl FnMut(u64),
    ) -> Result<PathBuf> {
        let (image, sum) = release.image.as_ref().ok_or(UpdateError::NoImage)?;
        let wanted = sum_in(&self.text(sum).await?).ok_or(UpdateError::Checksum)?;
        let path = folder.join(IMAGE);
        let result = self.fetch(image, &path, progress).await;
        if let Ok(found) = &result
            && *found == wanted
        {
            return Ok(path);
        }
        let _ = std::fs::remove_file(&path);
        result.and(Err(UpdateError::Checksum))
    }

    /// Gives the hash of what was written.
    async fn fetch(&self, url: &str, to: &Path, mut progress: impl FnMut(u64)) -> Result<String> {
        let mut response = self.get(url).await?;
        let mut file = std::fs::File::create(to).map_err(UpdateError::Save)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        while let Some(part) = response.chunk().await? {
            size += part.len() as u64;
            if size > MOST_IMAGE {
                return Err(UpdateError::TooLarge);
            }
            hash.update(&part);
            file.write_all(&part).map_err(UpdateError::Save)?;
            progress(size);
        }
        file.sync_all().map_err(UpdateError::Save)?;
        Ok(hex::encode(hash.finalize()))
    }
}

/// No version in the name: a request says only that some copy asked.
fn client() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent("azdocs")
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(PATIENCE)
        .read_timeout(PATIENCE)
}

/// The SHA-256 in the image's checksum file: a hash, then the image's name.
fn sum_in(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let hash = words.next()?;
        let named = words.next()?.trim_start_matches('*');
        let is_hash = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        (is_hash && named == IMAGE).then(|| hash.to_ascii_lowercase())
    })
}

/// Put the app in the disk image in place of the one at `bundle`. It has to be
/// azdocs, at the right version, signed by whoever signed the installed one,
/// and an app that macOS would open. If anything fails the installed one stays.
///
/// This blocks. The tools it runs are all part of macOS.
pub fn install(image: &Path, bundle: &Path, version: Version) -> Result<()> {
    let mount = Mount::open(image)?;
    let new = mount.0.join(APP);
    if !new.is_dir() {
        return Err(UpdateError::NoApp);
    }
    check_app(&new, bundle, IDENTIFIER, version)?;
    swap(&new, bundle)
}

fn check_app(new: &Path, bundle: &Path, identifier: &str, version: Version) -> Result<()> {
    let info = |key: &str| -> Result<String> {
        let ask = ["-extract", key, "raw", "-o", "-"];
        let said = run("/usr/bin/plutil", &ask, &new.join("Contents/Info.plist"))?;
        Ok(String::from_utf8_lossy(&said.stdout).trim().to_owned())
    };
    if info("CFBundleIdentifier")? != identifier
        || Version::parse(&info("CFBundleShortVersionString")?) != Some(version)
    {
        return Err(UpdateError::WrongApp);
    }
    let verify = ["--verify", "--deep", "--strict"];
    if !run("/usr/bin/codesign", &verify, new)?.status.success() {
        return Err(UpdateError::Signature);
    }
    let team = team_of(bundle).ok_or(UpdateError::Unsigned)?;
    if team_of(new).is_none_or(|t| t != team) {
        return Err(UpdateError::OtherSigner);
    }
    let assess = ["--assess", "--type", "execute"];
    if !run("/usr/sbin/spctl", &assess, new)?.status.success() {
        return Err(UpdateError::Refused);
    }
    Ok(())
}

/// The team that signed an app, if a registered developer did.
fn team_of(app: &Path) -> Option<String> {
    let said = run("/usr/bin/codesign", &["-dv", "--verbose=2"], app).ok()?;
    String::from_utf8_lossy(&said.stderr)
        .lines()
        .find_map(|l| l.strip_prefix("TeamIdentifier="))
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != "not set")
        .map(Into::into)
}

/// Copy the new app beside the old one, then swap them by renaming. If the new
/// one cannot be moved in, the old one is put back.
fn swap(new: &Path, bundle: &Path) -> Result<()> {
    let (Some(folder), Some(name)) = (bundle.parent(), bundle.file_name()) else {
        return Err(UpdateError::NoApp);
    };
    let name = name.to_string_lossy();
    let ready = folder.join(format!(".{name}.new"));
    let aside = folder.join(format!(".{name}.old"));
    let clear = |path: &Path| match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    let cannot = |_| UpdateError::Folder(folder.display().to_string());
    clear(&ready).map_err(cannot)?;
    clear(&aside).map_err(cannot)?;
    let copied = Command::new("/usr/bin/ditto")
        .args([new, &ready])
        .output()
        .is_ok_and(|said| said.status.success());
    let moved = copied && std::fs::rename(bundle, &aside).is_ok();
    if moved && std::fs::rename(&ready, bundle).is_ok() {
        let _ = clear(&aside);
        return Ok(());
    }
    if moved {
        let _ = std::fs::rename(&aside, bundle);
    }
    let _ = clear(&ready);
    Err(UpdateError::Folder(folder.display().to_string()))
}

fn run(program: &'static str, args: &[&str], path: &Path) -> Result<Output> {
    Command::new(program)
        .args(args)
        .arg(path)
        .output()
        .map_err(|source| UpdateError::Tool { program, source })
}

/// A disk image, closed again when this goes.
struct Mount(PathBuf);

impl Mount {
    fn open(image: &Path) -> Result<Self> {
        let at = image.with_extension("mount");
        let point = at.to_string_lossy();
        let args = [
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
            &point,
        ];
        if !run("/usr/bin/hdiutil", &args, image)?.status.success() {
            return Err(UpdateError::NoApp);
        }
        Ok(Self(at))
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        let _ = run("/usr/bin/hdiutil", &["detach", "-force", "-quiet"], &self.0);
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    fn at(base: &str) -> Updater {
        Updater {
            client: client().build().unwrap(),
            latest: format!("{base}/latest"),
            published: format!("{base}/"),
        }
    }

    fn answer(tag: &str, base: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"{base}/tag/{tag}","assets":[
            {{"name":"{IMAGE}","size":5,"browser_download_url":"{base}/image"}},
            {{"name":"{IMAGE}.sha256","browser_download_url":"{base}/sum"}}]}}"#
        )
    }

    async fn serve(server: &MockServer, at: &str, status: u16, body: &str) {
        Mock::given(path(at))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(server)
            .await;
    }

    #[test]
    fn unit_version_orders_by_number_and_refuses_other_tags() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("v1.10.0") > v("1.9.9"));
        assert_eq!(v("v1.2.3").to_string(), "1.2.3");
        for bad in ["", "v", "1.2", "1.2.3.4", "1.2.3-beta", "1..3", "-1.2.3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert_ne!(Version::current(), Version(0, 0, 0));
    }

    #[test]
    fn unit_release_uses_only_addresses_under_the_project() {
        let updater = Updater::new().unwrap();
        let here = PUBLISHED.trim_end_matches('/');
        let release = updater.read(&answer("v9.0.0", here)).unwrap();
        assert_eq!((release.version, release.size), (Version(9, 0, 0), 5));
        assert!(release.image.is_some());
        assert_eq!(release.page, format!("{PUBLISHED}tag/v9.0.0"));

        let plain = here.replace("https", "http");
        for other in ["https://github.com/someone/azdocs/releases", &plain] {
            let release = updater.read(&answer("v9.0.0", other)).unwrap();
            assert_eq!(release.image, None, "{other}");
            assert_eq!(release.page, RELEASES);
        }
    }

    #[test]
    fn unit_release_is_refused_when_unfinished_or_unreadable() {
        let updater = Updater::new().unwrap();
        let draft = answer("v9.0.0", "x").replacen('{', r#"{"draft":true,"#, 1);
        let early = answer("v9.0.0", "x").replacen('{', r#"{"prerelease":true,"#, 1);
        for bad in [&draft, &early, &answer("nightly", "x"), "<html>"] {
            assert!(matches!(updater.read(bad), Err(UpdateError::Answer)));
        }
    }

    #[tokio::test]
    async fn unit_check_offers_only_a_newer_release() {
        let server = MockServer::start().await;
        serve(&server, "/latest", 200, &answer("v2.0.0", &server.uri())).await;
        let updater = at(&server.uri());
        let found = updater.check(Version(1, 9, 9)).await.unwrap();
        assert_eq!(found.unwrap().version, Version(2, 0, 0));
        assert_eq!(updater.check(Version(2, 0, 0)).await.unwrap(), None);
        assert_eq!(updater.check(Version(2, 0, 1)).await.unwrap(), None);
    }

    #[tokio::test]
    async fn unit_request_says_nothing_about_this_copy() {
        let server = MockServer::start().await;
        serve(&server, "/latest", 200, &answer("v2.0.0", &server.uri())).await;
        at(&server.uri()).check(Version(1, 0, 0)).await.unwrap();
        let asked = &server.received_requests().await.unwrap()[0];
        assert_eq!(asked.headers["user-agent"], "azdocs");
        assert!(asked.url.query().is_none() && asked.body.is_empty());
    }

    #[tokio::test]
    async fn unit_check_says_what_went_wrong() {
        let server = MockServer::start().await;
        serve(&server, "/latest", 403, "slow down").await;
        let failed = at(&server.uri()).check(Version(1, 0, 0)).await;
        assert!(matches!(failed, Err(UpdateError::Status(403))));
        let gone = at("http://127.0.0.1:1").check(Version(1, 0, 0)).await;
        assert!(matches!(gone, Err(UpdateError::Unreachable(_))));
    }

    #[test]
    fn unit_checksum_is_for_the_file_it_names() {
        let hash = "A".repeat(64);
        let text = format!("{}  other.dmg\n{hash}  {IMAGE}\n", "b".repeat(64));
        assert_eq!(sum_in(&text), Some("a".repeat(64)));
        assert_eq!(sum_in(&hash), None);
        assert_eq!(sum_in(&format!("abc  {IMAGE}")), None);
    }

    #[tokio::test]
    async fn unit_download_is_kept_only_when_it_matches_its_checksum() {
        let right = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        for (sum, kept) in [(right.to_owned(), true), ("0".repeat(64), false)] {
            let server = MockServer::start().await;
            serve(&server, "/image", 200, "hello").await;
            serve(&server, "/sum", 200, &format!("{sum}  {IMAGE}\n")).await;
            let updater = at(&server.uri());
            let release = updater.read(&answer("v9.0.0", &server.uri())).unwrap();
            let folder = tempfile::tempdir().unwrap();
            let mut got = 0;
            let result = updater.download(&release, folder.path(), |n| got = n).await;
            assert_eq!(got, 5);
            if kept {
                assert_eq!(std::fs::read(result.unwrap()).unwrap(), b"hello");
            } else {
                assert!(matches!(result, Err(UpdateError::Checksum)));
                assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
            }
        }
    }

    #[test]
    fn unit_install_kind_follows_where_the_program_is() {
        let brew = tempfile::tempdir().unwrap();
        let find = |exe: &str, mac| Install::of(Path::new(exe), &[brew.path()], mac);
        let exe = "/Applications/azdocs.app/Contents/MacOS/azdocs";
        let direct = Install::Direct("/Applications/azdocs.app".into());
        assert_eq!(find(exe, true), direct);
        for cask in CASKS {
            // What is left once a cask has been removed.
            let room = brew.path().join("Caskroom").join(cask);
            std::fs::create_dir_all(room.join(".metadata")).unwrap();
            assert_eq!(find(exe, true), direct);
            std::fs::create_dir_all(room.join("1.0.0")).unwrap();
            assert_eq!(find(exe, true), Install::Homebrew);
            std::fs::remove_dir_all(room).unwrap();
        }
        assert_eq!(find("/usr/bin/azdocs", false), Install::Package);
        let built = "/code/target/bundle/azdocs.app/Contents/MacOS/azdocs";
        assert_eq!(find(built, true), Install::Development);
        assert_eq!(
            find("/code/target/release/azdocs", false),
            Install::Development
        );
        let moved = "/private/var/T/AppTranslocation/1/d/azdocs.app/Contents/MacOS/azdocs";
        assert_eq!(find(moved, true), Install::Translocated);
        assert!(!Install::Translocated.can_check());
    }

    #[cfg(target_os = "macos")]
    mod mac {
        use super::*;

        fn apps(dir: &Path) -> (PathBuf, PathBuf) {
            let (old, new) = (dir.join(APP), dir.join("image").join(APP));
            for (app, text) in [(&old, "old"), (&new, "new")] {
                std::fs::create_dir_all(app.join("Contents")).unwrap();
                std::fs::write(app.join("file"), text).unwrap();
            }
            (old, new)
        }

        fn pack(folder: &Path, image: &Path) {
            let made = Command::new("/usr/bin/hdiutil")
                .args(["create", "-quiet", "-fs", "HFS+", "-srcfolder"])
                .args([folder, image])
                .status();
            assert!(made.unwrap().success());
        }

        fn text(app: &Path) -> String {
            std::fs::read_to_string(app.join("file")).unwrap()
        }

        #[test]
        fn unit_install_refuses_an_app_nobody_signed() {
            let dir = tempfile::tempdir().unwrap();
            let (old, new) = apps(dir.path());
            let plist = format!(
                r#"<plist version="1.0"><dict><key>CFBundleShortVersionString</key>
                <string>9.0.0</string><key>CFBundleIdentifier</key>
                <string>{IDENTIFIER}</string></dict></plist>"#
            );
            std::fs::write(new.join("Contents/Info.plist"), plist).unwrap();
            let image = dir.path().join(IMAGE);
            pack(&dir.path().join("image"), &image);

            let wrong = install(&image, &old, Version(9, 1, 0));
            assert!(matches!(wrong, Err(UpdateError::WrongApp)));
            let unsigned = install(&image, &old, Version(9, 0, 0));
            assert!(matches!(unsigned, Err(UpdateError::Signature)));
            assert_eq!(text(&old), "old");
            // The old app, the image and what it was made from: it was closed.
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        }

        #[test]
        fn unit_swap_replaces_the_app_or_leaves_it_alone() {
            let dir = tempfile::tempdir().unwrap();
            let (old, new) = apps(dir.path());
            swap(&new, &old).unwrap();
            assert_eq!(text(&old), "new");
            assert!(swap(&dir.path().join("none.app"), &old).is_err());
            assert_eq!(text(&old), "new");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        }

        /// Runs the checks for real, over a copy of an app that a registered
        /// developer signed and Apple notarised:
        /// `AZDOCS_SIGNED_APP=/Applications/Some.app cargo test --lib signed -- --ignored`
        #[test]
        #[ignore = "needs a signed and notarised app"]
        fn unit_install_accepts_a_signed_app_from_the_same_team() {
            let app = PathBuf::from(std::env::var_os("AZDOCS_SIGNED_APP").unwrap());
            let dir = tempfile::tempdir().unwrap();
            let (old, inside) = (dir.path().join(APP), dir.path().join("image"));
            std::fs::create_dir(&inside).unwrap();
            for to in [&old, &inside.join(APP)] {
                let copied = Command::new("/usr/bin/ditto").args([&app, to]).status();
                assert!(copied.unwrap().success());
            }
            let ask = |key: &str| {
                let args = ["-extract", key, "raw", "-o", "-"];
                let said = run("/usr/bin/plutil", &args, &old.join("Contents/Info.plist"));
                String::from_utf8(said.unwrap().stdout).unwrap()
            };
            let version = Version::parse(&ask("CFBundleShortVersionString")).unwrap();
            let id = ask("CFBundleIdentifier");
            let image = dir.path().join(IMAGE);
            pack(&inside, &image);

            let mount = Mount::open(&image).unwrap();
            let new = mount.0.join(APP);
            check_app(&new, &old, id.trim(), version).unwrap();
            // The same app is not azdocs, and not an update to a copy nobody signed.
            let other = check_app(&new, &old, "someone.else", version);
            assert!(matches!(other, Err(UpdateError::WrongApp)));
            let (plain, _) = apps(&dir.path().join("plain"));
            let unsigned = check_app(&new, &plain, id.trim(), version);
            assert!(matches!(unsigned, Err(UpdateError::Unsigned)));

            swap(&new, &old).unwrap();
            let verify = ["--verify", "--deep", "--strict"];
            let said = run("/usr/bin/codesign", &verify, &old).unwrap();
            assert!(said.status.success());
        }
    }

    /// `cargo test --lib live -- --ignored`
    #[tokio::test]
    #[ignore = "asks GitHub"]
    async fn unit_live_release_has_an_app_and_a_checksum() {
        let found = Updater::new().unwrap().check(Version(0, 0, 0)).await;
        let release = found.unwrap().unwrap();
        assert!(release.image.is_some() && release.size > 1_000_000);
        assert!(release.page.starts_with(PUBLISHED));
    }
}
