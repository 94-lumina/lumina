use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

use sha2::{Digest, Sha256};

use super::*;

/// A release on this computer: what it holds can be changed, and what was asked is kept.
pub struct Release {
    pub address: String,
    assets: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    /// Assets that are cut off by silence halfway.
    silent: Arc<Mutex<Vec<String>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Release {
    pub fn new(assets: &[(&str, &str)]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let assets: HashMap<String, Vec<u8>> = assets
            .iter()
            .map(|(name, content)| (name.to_string(), content.as_bytes().to_vec()))
            .collect();
        let assets = Arc::new(Mutex::new(assets));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let silent = Arc::new(Mutex::new(Vec::<String>::new()));
        let (held, noted, quiet) = (assets.clone(), asked.clone(), silent.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().unwrap().unwrap() != "" {}
                let name = first.split(['/', ' ', '?']).nth(2).unwrap().to_string();
                noted.lock().unwrap().push(name.clone());
                let found = held.lock().unwrap().get(&name).cloned();
                let (status, body) = match found {
                    Some(body) => ("200 OK", body),
                    None => ("404 Not Found", Vec::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                if quiet.lock().unwrap().contains(&name) {
                    let _ = stream.write_all(&body[..body.len() / 2]);
                    thread::sleep(std::time::Duration::from_secs(2));
                    continue;
                }
                let _ = stream.write_all(&body);
            }
        });
        Self {
            address,
            assets,
            silent,
            asked,
        }
    }

    pub fn holds(&self, name: &str, content: impl AsRef<[u8]>) {
        let content = content.as_ref().to_vec();
        self.assets.lock().unwrap().insert(name.into(), content);
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }

    /// The list of these files, as `models.json` would name them.
    fn list(&self, files: &[(&str, &str, &str)]) -> List {
        let files: Vec<String> = files
            .iter()
            .map(|(asset, path, content)| {
                let sum = sum(content.as_bytes());
                format!(
                    r#"{{"asset":"{asset}","path":"{path}","size":{},"sha256":"{sum}"}}"#,
                    content.len()
                )
            })
            .collect();
        let json = format!(
            r#"{{"release":"{}","files":[{}]}}"#,
            self.address,
            files.join(",")
        );
        List::parse(&json).unwrap()
    }
}

const FILES: [(&str, &str, &str); 2] = [
    ("one.bin", "one.bin", "first"),
    ("two.bin", "speech/two.bin", "second"),
];

pub fn sum(content: &[u8]) -> String {
    Sha256::digest(content)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("lumina-fetch-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    folder
}

fn release() -> Release {
    Release::new(&[("one.bin", "first"), ("two.bin", "second")])
}

fn names(files: Vec<&Entry>) -> Vec<&str> {
    files.into_iter().map(|file| file.path.as_str()).collect()
}

#[test]
fn every_file_is_fetched_to_its_place_and_told_of() {
    let (release, folder) = (release(), folder("all"));
    let list = release.list(&FILES);
    assert_eq!(list.size(), 11);
    assert_eq!(names(list.missing(&folder)), ["one.bin", "speech/two.bin"]);
    let mut told = Vec::new();
    list.fetch(&folder, |done, total| told.push((done, total)))
        .unwrap();
    assert_eq!(fs::read(folder.join("one.bin")).unwrap(), b"first");
    assert_eq!(fs::read(folder.join("speech/two.bin")).unwrap(), b"second");
    assert_eq!(told.last(), Some(&(11, 11)));
    assert!(list.missing(&folder).is_empty());
}

#[test]
fn what_is_there_is_not_fetched_again_and_a_changed_file_alone_is() {
    let (release, folder) = (release(), folder("again"));
    release.list(&FILES).fetch(&folder, |_, _| {}).unwrap();
    release.asked();
    release.list(&FILES).fetch(&folder, |_, _| {}).unwrap();
    assert_eq!(release.asked(), Vec::<String>::new());
    // The same size, other content: only the record tells.
    release.holds("two.bin", "SECOND");
    let newer = release.list(&[FILES[0], ("two.bin", "speech/two.bin", "SECOND")]);
    assert_eq!(names(newer.missing(&folder)), ["speech/two.bin"]);
    newer.fetch(&folder, |_, _| {}).unwrap();
    assert_eq!(release.asked(), ["two.bin"]);
}

#[test]
fn a_right_file_put_there_by_hand_is_taken() {
    let (release, folder) = (release(), folder("hand"));
    fs::create_dir_all(folder.join("speech")).unwrap();
    fs::write(folder.join("one.bin"), "first").unwrap();
    fs::write(folder.join("speech/two.bin"), "wrong!").unwrap();
    assert_eq!(
        names(release.list(&FILES).missing(&folder)),
        ["speech/two.bin"]
    );
}

#[test]
fn a_wrong_or_cut_file_is_not_kept_and_the_next_try_fetches_it() {
    for bad in ["sXcond", "sec", "second and more"] {
        let (release, folder) = (release(), folder("bad"));
        let list = release.list(&FILES);
        release.holds("two.bin", bad);
        let failed = list.fetch(&folder, |_, _| {}).unwrap_err();
        assert!(failed.to_string().contains("two.bin"), "{failed}");
        assert!(!folder.join("speech/two.bin").exists(), "{bad}");
        assert!(!folder.join("speech/two.bin.part").exists(), "{bad}");
        release.holds("two.bin", "second");
        release.asked();
        list.fetch(&folder, |_, _| {}).unwrap();
        assert_eq!(release.asked(), ["two.bin"]);
    }
}

#[test]
fn a_file_the_release_does_not_have_is_named() {
    let (release, folder) = (release(), folder("absent"));
    let list = release.list(&[("three.bin", "three.bin", "third")]);
    let failed = list.fetch(&folder, |_, _| {}).unwrap_err();
    assert!(failed.to_string().contains("three.bin"), "{failed}");
}

#[test]
fn a_release_that_stops_answering_is_given_up_and_can_be_tried_again() {
    let (release, folder) = (release(), folder("silent"));
    let list = release.list(&FILES);
    release.silent.lock().unwrap().push("one.bin".into());
    let started = std::time::Instant::now();
    let failed = list.fetch(&folder, |_, _| {}).unwrap_err();
    assert_eq!(failed.reason, Reason::Network, "{failed}");
    assert!(started.elapsed() < std::time::Duration::from_millis(1500));
    assert!(!folder.join("one.bin").exists());
}

#[test]
fn what_went_wrong_is_of_a_kind() {
    let (release, folder) = (release(), folder("kind"));
    let absent = release.list(&[("none.bin", "none.bin", "x")]);
    let failed = absent.fetch(&folder, |_, _| {}).unwrap_err();
    assert_eq!(failed.reason, Reason::Network, "{failed}");
    release.holds("one.bin", "fIrst");
    let failed = release.list(&FILES).fetch(&folder, |_, _| {}).unwrap_err();
    assert_eq!(failed.reason, Reason::NotListed, "{failed}");
    release.holds("one.bin", "first");
    // A folder where the file is to be.
    fs::create_dir_all(folder.join("one.bin")).unwrap();
    let failed = release.list(&FILES).fetch(&folder, |_, _| {}).unwrap_err();
    assert_eq!(failed.reason, Reason::Disk, "{failed}");
}

#[test]
fn a_file_no_longer_listed_goes_and_one_the_app_did_not_fetch_stays() {
    let (release, folder) = (release(), folder("old"));
    release.list(&FILES).fetch(&folder, |_, _| {}).unwrap();
    fs::write(folder.join("mine.txt"), "kept").unwrap();
    release.list(&FILES[..1]).fetch(&folder, |_, _| {}).unwrap();
    assert!(!folder.join("speech/two.bin").exists());
    assert!(folder.join("one.bin").exists() && folder.join("mine.txt").exists());
}

/// The whole of `models.json` from its published release: HTTPS and the redirect to where GitHub
/// keeps the files, which the server on this computer cannot show.
#[test]
#[ignore = "needs the network; fetches all the models"]
fn the_published_models_are_the_listed_ones() {
    let folder = folder("published");
    let list = List::parse(include_str!("../../../models.json")).unwrap();
    list.fetch(&folder, |_, _| {}).unwrap();
    assert!(list.missing(&folder).is_empty());
    let _ = fs::remove_dir_all(&folder);
}
