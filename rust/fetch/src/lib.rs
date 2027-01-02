//! Fetches the files a list names and knows which are there already, and brings the app up to
//! date. No window code.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{sync_channel, Receiver},
    thread,
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub mod update;

#[cfg(test)]
mod tests;

/// Beside the files: the sum each one had when it was last checked, so that they are not read
/// through at every start.
const RECORD: &str = "installed.json";
// For one file; long enough for the largest on a slow line.
const WHOLE_FILE: Duration = Duration::from_secs(60 * 60);
const ANSWER: Duration = Duration::from_secs(30);
// Nothing at all for so long, and the download is given up.
const STALL: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 60_000 });

#[derive(Debug, Deserialize)]
pub struct Entry {
    /// Its name in the release.
    pub asset: String,
    /// Where it goes, under the folder.
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
pub struct List {
    /// The address the assets lie under.
    pub release: String,
    pub files: Vec<Entry>,
}

/// What kind of thing went wrong, for the words the user is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Not reached, or it stopped answering.
    Network,
    /// What came is not what was listed or published.
    NotListed,
    /// A file could not be made or moved.
    Disk,
}

#[derive(Debug, thiserror::Error)]
#[error("{detail}")]
pub struct Failed {
    pub reason: Reason,
    detail: String,
}

impl Failed {
    pub fn new(reason: Reason, detail: impl ToString) -> Self {
        Self {
            reason,
            detail: detail.to_string(),
        }
    }
}

impl From<io::Error> for Failed {
    /// What fails without a word of its own is the disk.
    fn from(error: io::Error) -> Self {
        Self::new(Reason::Disk, error)
    }
}

type Record = BTreeMap<String, String>;

impl List {
    pub fn parse(json: &str) -> Result<Self, Failed> {
        serde_json::from_str(json).map_err(|error| Failed::new(Reason::NotListed, error))
    }

    /// Of all the files, in bytes.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    /// The files that are not in `folder` as listed. A right one that was not recorded, as one
    /// copied there by hand, is recorded.
    pub fn missing(&self, folder: &Path) -> Vec<&Entry> {
        let mut record = read_record(folder);
        let mut added = false;
        let missing = self
            .files
            .iter()
            .filter(|file| {
                let path = folder.join(&file.path);
                if fs::metadata(&path).map_or(true, |found| found.len() != file.size) {
                    return true;
                }
                if record.get(&file.path) == Some(&file.sha256) {
                    return false;
                }
                let right = sum_of(&path).is_ok_and(|sum| sum == file.sha256);
                if right {
                    record.insert(file.path.clone(), file.sha256.clone());
                    added = true;
                }
                !right
            })
            .collect();
        if added {
            // Not written, the files are only read through again at the next start.
            let _ = write_record(folder, &record);
        }
        missing
    }

    /// Fetches what is missing, telling the bytes done and to be done, then removes what was
    /// fetched for an earlier list and is no longer named.
    pub fn fetch(&self, folder: &Path, mut told: impl FnMut(u64, u64)) -> Result<(), Failed> {
        let missing = self.missing(folder);
        let total = missing.iter().map(|file| file.size).sum();
        let agent = agent(&self.release);
        let mut done = 0;
        for file in missing {
            let address = format!("{}/{}", self.release, file.asset);
            fetch_one(&agent, &address, folder, file, &mut |bytes| {
                done += bytes;
                told(done, total);
            })
            .map_err(|error| Failed::new(error.reason, format!("{}: {error}", file.asset)))?;
            let mut record = read_record(folder);
            record.insert(file.path.clone(), file.sha256.clone());
            write_record(folder, &record).map_err(|error| Failed::new(Reason::Disk, error))?;
        }
        self.remove_unlisted(folder)
    }

    fn remove_unlisted(&self, folder: &Path) -> Result<(), Failed> {
        let mut record = read_record(folder);
        record.retain(|path, _| {
            let listed = self.files.iter().any(|file| file.path == *path);
            // One that cannot be removed is tried again another time.
            listed || fs::remove_file(folder.join(path)).is_err() && folder.join(path).exists()
        });
        write_record(folder, &record).map_err(|error| Failed::new(Reason::Disk, error))
    }
}

/// For requests to `address`.
fn agent(address: &str) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        // A redirect may not leave HTTPS either.
        .https_only(address.starts_with("https:"))
        .user_agent("Lumina")
        .tls_config(tls)
        .timeout_connect(Some(ANSWER))
        .timeout_recv_response(Some(ANSWER))
        .timeout_recv_body(Some(WHOLE_FILE))
        .build()
        .into()
}

/// Writes beside the file's place and takes the name only once the sum is right.
fn fetch_one(
    agent: &ureq::Agent,
    address: &str,
    folder: &Path,
    file: &Entry,
    read: &mut dyn FnMut(u64),
) -> Result<(), Failed> {
    let place = folder.join(&file.path);
    let part = beside(&place, ".part");
    if let Some(parent) = place.parent() {
        fs::create_dir_all(parent)?;
    }
    let kept =
        download(agent, address, &part, file, read).and_then(|()| Ok(fs::rename(&part, &place)?));
    if kept.is_err() {
        let _ = fs::remove_file(&part);
    }
    kept
}

fn download(
    agent: &ureq::Agent,
    address: &str,
    part: &Path,
    file: &Entry,
    read: &mut dyn FnMut(u64),
) -> Result<(), Failed> {
    let wrong = || Failed::new(Reason::NotListed, "the file is not the listed one");
    let lost = |error: &dyn std::fmt::Display| Failed::new(Reason::Network, error);
    let response = agent.get(address).call().map_err(|error| lost(&error))?;
    let chunks = chunks(response.into_body());
    let mut written = fs::File::create(part)?;
    let mut sum = Sha256::new();
    let mut size = 0;
    loop {
        let chunk = chunks
            .recv_timeout(STALL)
            .map_err(|_| lost(&"no more came"))?
            .map_err(|error| lost(&error))?;
        if chunk.is_empty() {
            break;
        }
        size += chunk.len() as u64;
        // No more is taken than was listed.
        if size > file.size {
            return Err(wrong());
        }
        sum.update(&chunk);
        written.write_all(&chunk)?;
        read(chunk.len() as u64);
    }
    written.sync_all()?;
    if size != file.size || hex(sum) != file.sha256 {
        return Err(wrong());
    }
    Ok(())
}

/// The body in pieces, an empty one at its end, read on a thread of its own so that silence can
/// be given up on. One left waiting ends with its request.
fn chunks(body: ureq::Body) -> Receiver<io::Result<Vec<u8>>> {
    let (sent, got) = sync_channel(4);
    thread::spawn(move || {
        let mut body = body.into_reader();
        loop {
            let mut buffer = vec![0; 1 << 16];
            let chunk = body.read(&mut buffer).map(|count| {
                buffer.truncate(count);
                buffer
            });
            let last = !matches!(&chunk, Ok(chunk) if !chunk.is_empty());
            if sent.send(chunk).is_err() || last {
                break;
            }
        }
    });
    got
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

fn hex(sum: Sha256) -> String {
    sum.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn sum_of(path: &Path) -> io::Result<String> {
    let mut sum = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut sum)?;
    Ok(hex(sum))
}

fn read_record(folder: &Path) -> Record {
    fs::read_to_string(folder.join(RECORD))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_record(folder: &Path, record: &Record) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    fs::write(folder.join(RECORD), serde_json::to_string_pretty(record)?)
}
