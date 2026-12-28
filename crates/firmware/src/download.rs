use crate::{catalog, Error};
use reqwest::{
    blocking::Client,
    header::{CONTENT_RANGE, RANGE},
    Url,
};
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const ATTEMPTS: u32 = 5;

pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub bytes_per_sec: f64,
}

pub struct Downloader {
    client: Client,
    allow: fn(&Url) -> bool,
    free_space: fn(&Path) -> io::Result<u64>,
    delay: Duration,
}

fn len(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

fn check(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

pub fn verify(path: &Path, sha1: &str, cancel: &AtomicBool) -> Result<bool, Error> {
    let mut file = fs::File::open(path)?;
    let (mut hash, mut buf) = (Sha1::new(), vec![0u8; 1 << 16]);
    loop {
        check(cancel)?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()).eq_ignore_ascii_case(sha1))
}

impl Downloader {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            client: catalog::client(catalog::is_firmware_url)?,
            allow: catalog::is_firmware_url,
            free_space: |p| fs4::available_space(p),
            delay: Duration::from_millis(500),
        })
    }

    /// Resumes from `<dest>.part`. `dest` is only replaced by a verified file.
    pub fn download(
        &self,
        url: &str,
        sha1: &str,
        dest: &Path,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<(), Error> {
        let url = Url::parse(url)
            .ok()
            .filter(|u| (self.allow)(u))
            .ok_or(Error::ForbiddenUrl)?;
        if sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::BadMetadata);
        }
        if dest.exists() && verify(dest, sha1, cancel)? {
            return Ok(());
        }
        let mut name = dest.as_os_str().to_owned();
        name.push(".part");
        let part = Path::new(&name);
        let mut stale = len(part) > 0;
        if !(stale && verify(part, sha1, cancel)?) {
            let (mut tries, mut best) = (0, len(part));
            loop {
                match self.transfer(&url, part, cancel, on_progress) {
                    Ok(()) => {
                        if verify(part, sha1, cancel)? {
                            break;
                        }
                        fs::remove_file(part)?;
                        // Old partial data may be at fault: restart once from zero.
                        if !stale {
                            return Err(Error::Checksum);
                        }
                        (stale, best) = (false, 0);
                    }
                    Err(e) => {
                        let retry = match &e {
                            Error::Network(n) => !n.is_redirect(),
                            Error::Interrupted | Error::Status(408 | 429 | 500..=599) => true,
                            _ => false,
                        };
                        if !retry {
                            return Err(e);
                        }
                        if len(part) > best {
                            (tries, best) = (0, len(part));
                        }
                        tries += 1;
                        if tries == ATTEMPTS {
                            return Err(e);
                        }
                        thread::sleep(self.delay * tries);
                    }
                }
            }
        }
        fs::rename(part, dest)?;
        Ok(())
    }

    fn transfer(
        &self,
        url: &Url,
        part: &Path,
        cancel: &AtomicBool,
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<(), Error> {
        check(cancel)?;
        let existing = len(part);
        let mut req = self.client.get(url.clone());
        if existing > 0 {
            req = req.header(RANGE, format!("bytes={existing}-"));
        }
        let mut res = req.send()?;
        let (mut have, total) = match res.status().as_u16() {
            200 => (0, res.content_length().ok_or(Error::NoLength)?),
            206 if existing > 0 => {
                let total = res
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| {
                        v.strip_prefix(&format!("bytes {existing}-"))?
                            .rsplit_once('/')?
                            .1
                            .parse::<u64>()
                            .ok()
                    })
                    .filter(|t| *t > existing);
                match total {
                    Some(t) => (existing, t),
                    None => {
                        fs::remove_file(part)?;
                        return Err(Error::Interrupted);
                    }
                }
            }
            416 if existing > 0 => {
                fs::remove_file(part)?;
                return Err(Error::Interrupted);
            }
            s => return Err(Error::Status(s)),
        };
        let dir = part
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let need = total.saturating_sub(existing);
        if (self.free_space)(dir)? < need {
            return Err(Error::NoSpace(need));
        }
        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(have > 0)
            .truncate(have == 0)
            .open(part)?;
        let (start, first, mut buf) = (Instant::now(), have, vec![0u8; 1 << 16]);
        loop {
            check(cancel)?;
            let n = res.read(&mut buf).map_err(|_| Error::Interrupted)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            have += n as u64;
            let secs = start.elapsed().as_secs_f64().max(0.001);
            on_progress(Progress {
                done: have,
                total,
                bytes_per_sec: (have - first) as f64 / secs,
            });
        }
        file.sync_all()?;
        if have != total {
            return Err(Error::Interrupted);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
