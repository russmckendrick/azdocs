#![cfg(feature = "app")]

//! Contoso's websites: built from their content file, served from this machine
//! and photographed by the real program. Run it after changing what they say:
//!
//! cargo test -p azdocs-cli --features app --test sample_websites -- --ignored

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use azdocs::model::SnapshotStatus;
use azdocs::model::websites::{EndpointStatus, WebsiteEndpoint};
use azdocs::store::Store;
use serde_json::json;

/// Write every page to `site`, to serve and to open in a browser.
fn build(root: &Path, site: &Path) -> Vec<String> {
    let folder = root.join("data/sample/websites");
    let read = |path: PathBuf| {
        std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
    };
    let content: toml::Table = toml::from_str(&read(folder.join("content.toml"))).unwrap();
    let tokens = read(root.join("desktop/gpui/assets/tokens.css"));
    let source = read(folder.join("page.html"));
    let mut templates = minijinja::Environment::new();
    // A setting the content has misspelt stops here, not as a blank space.
    templates.set_undefined_behavior(minijinja::UndefinedBehavior::SemiStrict);
    templates.add_template("page.html", &source).unwrap();
    let template = templates.get_template("page.html").unwrap();

    std::fs::create_dir_all(site.join("fonts")).unwrap();
    for face in ["Regular", "SemiBold", "Bold"] {
        let name = format!("Inter-{face}.ttf");
        std::fs::copy(
            root.join("data/fonts").join(&name),
            site.join("fonts").join(&name),
        )
        .unwrap();
    }
    let mut hosts = Vec::new();
    for page in content["pages"].as_array().unwrap() {
        let mut given = content.clone();
        given.remove("pages");
        given.insert("page".into(), page.clone());
        given.insert("tokens".into(), tokens.clone().into());
        let host = page["host"].as_str().unwrap();
        let html = template
            .render(given)
            .unwrap_or_else(|err| panic!("{host}: {err:#}"));
        std::fs::write(site.join(format!("{host}.html")), html).unwrap();
        hosts.push(host.to_owned());
    }
    hosts
}

/// The same picture in fewer bytes, because azdocs carries all of them.
fn smaller(png: &[u8]) -> Vec<u8> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let picture = image::load_from_memory(png).unwrap().to_rgb8();
    [FilterType::NoFilter, FilterType::Up, FilterType::Adaptive]
        .into_iter()
        .map(|filter| {
            let mut out = Vec::new();
            let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Best, filter);
            picture.write_with_encoder(encoder).unwrap();
            out
        })
        .min_by_key(Vec::len)
        .unwrap()
}

fn serve(site: PathBuf) -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut connection in server.incoming().flatten() {
            let mut buffer = [0; 4096];
            let read = connection.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let asked = request.split_whitespace().nth(1).unwrap_or("/");
            let kind = if asked.ends_with(".ttf") {
                "font/ttf"
            } else {
                "text/html; charset=utf-8"
            };
            let (code, body) = match std::fs::read(site.join(asked.trim_start_matches('/'))) {
                Ok(body) => ("200 OK", body),
                Err(_) => ("404 Not Found", Vec::new()),
            };
            let head = format!(
                "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n",
                body.len()
            );
            let _ = connection.write_all(head.as_bytes());
            let _ = connection.write_all(&body);
        }
    });
    base
}

#[test]
#[ignore = "writes the sample's website pictures; needs a graphical session"]
fn photographs_every_sample_website() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let site = root.join("output/preview/websites");
    let hosts = build(root, &site);
    let base = serve(site.clone());

    let folder = tempfile::tempdir().unwrap();
    let database = folder.path().join("sites.db");
    let store = Store::open(&database).unwrap();
    let snapshot = store.create_snapshot("websites", None).unwrap();
    store
        .set_snapshot_status(&snapshot.id, SnapshotStatus::Complete)
        .unwrap();
    let address = |host: &str| format!("{base}/{host}.html");
    let endpoints: Vec<_> = hosts
        .iter()
        .map(|host| WebsiteEndpoint {
            resource_id: format!("/{host}"),
            resource_name: host.clone(),
            source: "default".into(),
            hostname: Some("127.0.0.1".into()),
            url: Some(address(host)),
            status: EndpointStatus::Ready,
        })
        .collect();
    store
        .save_website_inventory(&snapshot.id, &endpoints, &[])
        .unwrap();

    let mut camera = Command::new(env!("CARGO_BIN_EXE_azdocs"))
        .arg("capture-host")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Letting go of stdin cancels, so it is held until the program has ended.
    let mut stdin = camera.stdin.take().unwrap();
    let request = json!([database, { "snapshotId": snapshot.id }]);
    writeln!(stdin, "{request}").unwrap();
    assert!(camera.wait().unwrap().success());
    drop(stdin);

    let pictures = root.join("data/sample/websites/pictures");
    std::fs::create_dir_all(&pictures).unwrap();
    for host in &hosts {
        let png = store
            .website_png(&snapshot.id, &address(host))
            .unwrap()
            .unwrap_or_else(|| panic!("{host} was not photographed"));
        let png = smaller(&png);
        std::fs::write(pictures.join(format!("{host}.png")), &png).unwrap();
        println!("{host}: {} KB", png.len() / 1024);
    }
    println!("The pages are in {}", site.display());
}
