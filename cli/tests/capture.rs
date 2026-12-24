#![cfg(feature = "app")]

//! Website capture by the real program: it opens the system's webview, so it
//! needs a graphical session and is run on its own.
//!
//! cargo test -p azdocs-cli --features app --test capture -- --ignored

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use azdocs::model::SnapshotStatus;
use azdocs::model::websites::{CaptureStatus, EndpointStatus, WebsiteEndpoint};
use azdocs::store::Store;
use serde_json::{Value, json};

/// A site whose finished page can only come from running its script, waiting
/// for a slow image and starting without cookies.
fn site() -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut connection in server.incoming().flatten() {
            std::thread::spawn(move || {
                let mut buffer = [0; 4096];
                let n = connection.read(&mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..n]).into_owned();
                let (code, kind, body) = match request.split_whitespace().nth(1).unwrap_or("/") {
                    "/redirect" => ("302 Found\r\nLocation: /", "text/plain", String::new()),
                    "/asset.svg" => {
                        std::thread::sleep(Duration::from_millis(700));
                        ("200 OK", "image/svg+xml", ASSET.to_owned())
                    }
                    "/never" => return std::thread::sleep(Duration::from_secs(40)),
                    "/error" => ("503 Service Unavailable", "text/html", page("503")),
                    _ => ("200 OK", "text/html", page("200")),
                };
                let _ = connection.write_all(
                    format!(
                        "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                );
            });
        }
    });
    base
}

const ASSET: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='40'><rect width='100' height='40' fill='#cd8038'/></svg>";

fn page(code: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><style>body{{margin:0;background:#eef3f5;color:#172936;font:22px system-ui}}header{{background:#172936;color:white;padding:35px 70px}}main{{padding:65px 70px}}h1{{font-size:64px;margin:25px 0}}.status{{background:#666666;color:white;padding:25px;max-width:700px}}.grid{{display:flex;gap:25px;margin-top:40px}}.grid p{{background:white;padding:35px;flex:1}}</style></head><body><header>AZDOCS NATIVE CAPTURE FIXTURE</header><main><div id="paint" style="position:absolute;left:1000px;top:700px;width:100px;height:50px;background:#666"></div><p>Local test website · {code}</p><img src="/asset.svg" width="100" height="40" style="position:absolute;left:1250px;top:160px"><h1 id="heading">Waiting for JavaScript</h1><div class="status" id="status">Loading application</div><div class="grid"><p>Static Web App</p><p>App Service</p><p>Front Door</p></div></main><script>const cleanSession=!document.cookie; document.cookie='fixture=seen;path=/';setTimeout(()=>{{document.getElementById('paint').style.background=document.getElementById('status').style.background=cleanSession?'#18755a':'#cc0000';document.getElementById('heading').textContent='Website evidence, saved.';document.getElementById('status').textContent='JavaScript rendered · no browser driver';}},600);</script></body></html>"#
    )
}

fn seed(path: &Path, base: &str, pages: &[&str]) -> String {
    let store = Store::open(path).unwrap();
    let snapshot = store.create_snapshot("capture", None).unwrap();
    store
        .set_snapshot_status(&snapshot.id, SnapshotStatus::Complete)
        .unwrap();
    let endpoints: Vec<_> = pages
        .iter()
        .map(|page| WebsiteEndpoint {
            resource_id: "/capture/site".into(),
            resource_name: "Capture fixture".into(),
            source: (*page).into(),
            hostname: Some("127.0.0.1".into()),
            url: Some(format!("{base}{page}")),
            status: EndpointStatus::Ready,
        })
        .collect();
    store
        .save_website_inventory(&snapshot.id, &endpoints, &[])
        .unwrap();
    snapshot.id
}

fn start(path: &Path, request: &Value) -> Child {
    let mut host = Command::new(env!("CARGO_BIN_EXE_azdocs"))
        .arg("capture-host")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(host.stdin.as_mut().unwrap(), "{}", json!([path, request])).unwrap();
    host
}

fn finish(mut host: Child) -> Value {
    let stdin = host.stdin.take();
    let mut text = String::new();
    host.stdout
        .take()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    drop(stdin);
    assert!(host.wait().unwrap().success(), "{text}");
    serde_json::from_str(&text).expect("stdout is only the summary")
}

#[test]
#[ignore = "opens the system webview; needs a graphical session"]
fn unit_capture_saves_the_finished_page_when_a_site_loads_slowly() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sites.db");
    let snapshot = seed(&path, &site(), &["/", "/redirect", "/error"]);
    let summary = finish(start(&path, &json!({ "snapshotId": snapshot })));
    let sites = Store::open(&path)
        .unwrap()
        .website_captures(&snapshot, true)
        .unwrap();
    assert_eq!(
        summary["captured"],
        3,
        "{summary} {:?}",
        sites.first().map(|s| &s.error)
    );
    assert_eq!(sites.len(), 3);
    for site in sites {
        assert_eq!(site.status, CaptureStatus::Captured);
        let image = image::load_from_memory(&site.png).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), (1440, 900));
        assert_eq!(
            image.get_pixel(1020, 720).0,
            [24, 117, 90],
            "script and session"
        );
        assert_eq!(
            image.get_pixel(1270, 180).0,
            [205, 128, 56],
            "delayed image"
        );
    }
}

#[test]
#[ignore = "opens the system webview; needs a graphical session"]
fn unit_capture_stops_when_the_app_lets_go_of_stdin() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sites.db");
    let snapshot = seed(&path, &site(), &["/never"]);
    let mut host = start(&path, &json!({ "snapshotId": snapshot }));
    let started = Instant::now();
    std::thread::sleep(Duration::from_secs(2));
    drop(host.stdin.take());
    let summary = finish(host);
    assert_eq!(summary["cancelled"], true);
    assert!(started.elapsed() < Duration::from_secs(15));
}

#[test]
#[ignore = "opens the system webview; needs a graphical session"]
fn unit_capture_refuses_an_address_that_is_not_in_the_snapshot() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("sites.db");
    let snapshot = seed(&path, &site(), &["/"]);
    let request = json!({ "snapshotId": snapshot, "urls": ["https://example.com/"] });
    let host = start(&path, &request).wait_with_output().unwrap();
    assert!(!host.status.success());
    assert!(host.stdout.is_empty());
}
