use super::*;
use std::{
    net::TcpListener,
    path::PathBuf,
    sync::{atomic::AtomicUsize, Arc},
};

const BODY: &[u8] = b"0123456789abcdefghij";

fn response(status: &str, headers: &str, length: usize, body: &[u8]) -> Vec<u8> {
    let mut r = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\nConnection: close\r\n\r\n"
    )
    .into_bytes();
    r.extend_from_slice(body);
    r
}
fn status(s: &str) -> Vec<u8> {
    response(s, "", 0, b"")
}
fn normal(range: Option<usize>) -> Vec<u8> {
    match range {
        None => response("200 OK", "", BODY.len(), BODY),
        Some(f) if f < BODY.len() => {
            let header = format!(
                "Content-Range: bytes {f}-{}/{}\r\n",
                BODY.len() - 1,
                BODY.len()
            );
            response("206 Partial Content", &header, BODY.len() - f, &BODY[f..])
        }
        Some(_) => status("416 Range Not Satisfiable"),
    }
}
fn serve(
    reply: impl Fn(usize, Option<usize>) -> Vec<u8> + Send + 'static,
) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/f", l.local_addr().unwrap());
    let hits = Arc::new(AtomicUsize::new(0));
    let count = hits.clone();
    thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let (mut req, mut b) = (Vec::new(), [0u8]);
            while !req.ends_with(b"\r\n\r\n") && s.read(&mut b).unwrap() == 1 {
                req.push(b[0]);
            }
            let req = String::from_utf8_lossy(&req).to_lowercase();
            let from = req
                .split("range: bytes=")
                .nth(1)
                .and_then(|r| r.split('-').next()?.parse().ok());
            let _ = s.write_all(&reply(count.fetch_add(1, Ordering::SeqCst), from));
        }
    });
    (url, hits)
}
fn local(u: &Url) -> bool {
    u.host_str() == Some("127.0.0.1")
}
fn downloader(free_space: fn(&Path) -> io::Result<u64>) -> Downloader {
    Downloader {
        client: catalog::client(local).unwrap(),
        allow: local,
        free_space,
        delay: Duration::from_millis(1),
    }
}
fn dest(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rd-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("f.ipsw")
}
fn part(d: &Path) -> PathBuf {
    d.with_file_name("f.ipsw.part")
}
fn good() -> String {
    format!("{:x}", Sha1::digest(BODY))
}
fn get(url: &str, d: &Path) -> Result<(), Error> {
    downloader(|_| Ok(u64::MAX)).download(url, &good(), d, &AtomicBool::new(false), &mut |_| {})
}
fn assert_complete(d: &Path) {
    assert_eq!(fs::read(d).unwrap(), BODY);
    assert!(!part(d).exists());
}

#[test]
fn succeeds() {
    let (url, _) = serve(|_, r| normal(r));
    let d = dest("ok");
    get(&url, &d).unwrap();
    assert_complete(&d);
}
#[test]
fn recovers_from_interruption() {
    let (url, hits) = serve(|i, r| {
        if i == 0 {
            response("200 OK", "", 20, &BODY[..10])
        } else {
            normal(r)
        }
    });
    let d = dest("cut");
    get(&url, &d).unwrap();
    assert_complete(&d);
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}
#[test]
fn resumes_partial_file() {
    let (url, _) = serve(|_, r| {
        if r == Some(5) {
            normal(r)
        } else {
            status("404 Not Found")
        }
    });
    let d = dest("resume");
    fs::write(part(&d), &BODY[..5]).unwrap();
    get(&url, &d).unwrap();
    assert_complete(&d);
}
#[test]
fn restarts_without_range_support() {
    let (url, _) = serve(|_, _| normal(None));
    let d = dest("norange");
    fs::write(part(&d), b"junk").unwrap();
    get(&url, &d).unwrap();
    assert_complete(&d);
}
#[test]
fn restarts_after_416() {
    let (url, hits) = serve(|_, r| normal(r));
    let d = dest("416");
    fs::write(part(&d), [b'x'; 30]).unwrap();
    get(&url, &d).unwrap();
    assert_complete(&d);
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}
#[test]
fn retries_500() {
    let (url, _) = serve(|i, r| {
        if i == 0 {
            status("500 Internal Server Error")
        } else {
            normal(r)
        }
    });
    let d = dest("500");
    get(&url, &d).unwrap();
    assert_complete(&d);
}
#[test]
fn gives_up_on_503() {
    let (url, hits) = serve(|_, _| status("503 Service Unavailable"));
    let d = dest("503");
    assert!(matches!(get(&url, &d), Err(Error::Status(503))));
    assert_eq!(hits.load(Ordering::SeqCst), 5);
    assert!(!d.exists());
}
#[test]
fn bad_checksum_keeps_existing_file() {
    let (url, _) = serve(|_, _| response("200 OK", "", 3, b"bad"));
    let d = dest("sum");
    fs::write(&d, b"old").unwrap();
    assert!(matches!(get(&url, &d), Err(Error::Checksum)));
    assert_eq!(fs::read(&d).unwrap(), b"old");
    assert!(!part(&d).exists());
}
#[test]
fn cancels_mid_transfer() {
    let (url, _) = serve(|_, r| normal(r));
    let d = dest("cancel");
    let flag = AtomicBool::new(false);
    let result = downloader(|_| Ok(u64::MAX)).download(&url, &good(), &d, &flag, &mut |_| {
        flag.store(true, Ordering::Relaxed)
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(!d.exists() && part(&d).exists());
}
#[test]
fn refuses_when_storage_is_low() {
    let (url, _) = serve(|_, r| normal(r));
    let d = dest("space");
    let result =
        downloader(|_| Ok(0)).download(&url, &good(), &d, &AtomicBool::new(false), &mut |_| {});
    assert!(matches!(result, Err(Error::NoSpace(20))));
    assert!(!d.exists());
}
#[test]
fn refuses_foreign_redirect() {
    let (url, hits) =
        serve(|_, _| response("302 Found", "Location: https://evil.example/f\r\n", 0, b""));
    assert!(matches!(get(&url, &dest("redirect")), Err(Error::Network(e)) if e.is_redirect()));
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}
#[test]
fn rejects_invalid_urls_and_hashes() {
    for bad in [
        "http://updates.cdn-apple.com/a",
        "https://evil.example/a",
        "https://updates.cdn-apple.com.evil.example/a",
        "https://user@updates.cdn-apple.com/a",
        "https://updates.cdn-apple.com:8443/a",
        "https://www.apple.com/a",
    ] {
        assert!(
            !catalog::is_firmware_url(&Url::parse(bad).unwrap()),
            "{bad}"
        );
    }
    let (real, d, flag) = (
        Downloader::new().unwrap(),
        dest("url"),
        AtomicBool::new(false),
    );
    let foreign = real.download("https://evil.example/a", &good(), &d, &flag, &mut |_| {});
    assert!(matches!(foreign, Err(Error::ForbiddenUrl)));
    let short = real.download(
        "https://updates.cdn-apple.com/a",
        "00",
        &d,
        &flag,
        &mut |_| {},
    );
    assert!(matches!(short, Err(Error::BadMetadata)));
}
#[test]
fn validates_catalog() {
    let entry = |b: &str, url: &str| {
        format!("<key>{b}</key><dict><key>Restore</key><dict><key>ProductVersion</key><string>1.0</string><key>BuildVersion</key><string>{b}</string><key>FirmwareURL</key><string>{url}</string><key>FirmwareSHA1</key><string>{}</string></dict></dict>", good())
    };
    let wrap = |e: String| {
        format!("<plist version=\"1.0\"><dict><key>MobileDeviceSoftwareVersionsByVersion</key><dict><key>1</key><dict><key>MobileDeviceSoftwareVersions</key><dict><key>d</key><dict>{e}</dict></dict></dict></dict></dict></plist>")
    };
    let ok = entry("A1", "https://updates.cdn-apple.com/a.ipsw");
    let evil = entry("B2", "https://evil.example/b.ipsw");
    let found = catalog::parse(wrap(ok + &evil).as_bytes(), "d").unwrap();
    assert_eq!((found.len(), found[0].build.as_str()), (1, "A1"));
    assert!(matches!(
        catalog::parse(wrap(evil).as_bytes(), "d"),
        Err(Error::Rejected(1))
    ));
    assert!(catalog::parse(b"<plist><dict><key>", "d").is_err());
    assert!(matches!(
        catalog::parse(b"<plist version=\"1.0\"><dict/></plist>", "d"),
        Err(Error::Layout)
    ));
}
