//! Fetches the files a list names and knows which are there already. No window code.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

#[cfg(test)]
mod tests;

/// Beside the files: the sum each one had when it was last checked, so that they are not read
/// through at every start.
const RECORD: &str = "installed.json";
// For one file; long enough for the largest on a slow line.
const WHOLE_FILE: Duration = Duration::from_secs(60 * 60);
const ANSWER: Duration = Duration::from_secs(30);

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

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Failed(String);

type Record = BTreeMap<String, String>;

impl List {
    pub fn parse(json: &str) -> Result<Self, Failed> {
        serde_json::from_str(json).map_err(|error| Failed(error.to_string()))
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
        let agent = self.agent();
        let mut done = 0;
        for file in missing {
            let address = format!("{}/{}", self.release, file.asset);
            fetch_one(&agent, &address, folder, file, &mut |bytes| {
                done += bytes;
                told(done, total);
            })
            .map_err(|error| Failed(format!("{}: {error}", file.asset)))?;
            let mut record = read_record(folder);
            record.insert(file.path.clone(), file.sha256.clone());
            write_record(folder, &record).map_err(|error| Failed(error.to_string()))?;
        }
        self.remove_unlisted(folder)
    }

    fn agent(&self) -> ureq::Agent {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            // A redirect may not leave HTTPS either.
            .https_only(self.release.starts_with("https:"))
            .user_agent("Lumina")
            .tls_config(tls)
            .timeout_connect(Some(ANSWER))
            .timeout_recv_response(Some(ANSWER))
            .timeout_recv_body(Some(WHOLE_FILE))
            .build()
            .into()
    }

    fn remove_unlisted(&self, folder: &Path) -> Result<(), Failed> {
        let mut record = read_record(folder);
        record.retain(|path, _| {
            let listed = self.files.iter().any(|file| file.path == *path);
            // One that cannot be removed is tried again another time.
            listed || fs::remove_file(folder.join(path)).is_err() && folder.join(path).exists()
        });
        write_record(folder, &record).map_err(|error| Failed(error.to_string()))
    }
}

/// Writes beside the file's place and takes the name only once the sum is right.
fn fetch_one(
    agent: &ureq::Agent,
    address: &str,
    folder: &Path,
    file: &Entry,
    read: &mut dyn FnMut(u64),
) -> io::Result<()> {
    let place = folder.join(&file.path);
    let part = beside(&place, ".part");
    if let Some(parent) = place.parent() {
        fs::create_dir_all(parent)?;
    }
    let kept = download(agent, address, &part, file, read).and_then(|()| fs::rename(&part, &place));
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
) -> io::Result<()> {
    let wrong = || io::Error::other("the file is not the listed one");
    let mut response = agent.get(address).call().map_err(io::Error::other)?;
    let mut body = response.body_mut().as_reader();
    let mut written = fs::File::create(part)?;
    let mut sum = Sha256::new();
    let mut size = 0;
    let mut buffer = vec![0; 1 << 16];
    loop {
        let count = body.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        size += count as u64;
        // No more is taken than was listed.
        if size > file.size {
            return Err(wrong());
        }
        sum.update(&buffer[..count]);
        written.write_all(&buffer[..count])?;
        read(count as u64);
    }
    written.sync_all()?;
    if size != file.size || hex(sum) != file.sha256 {
        return Err(wrong());
    }
    Ok(())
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
