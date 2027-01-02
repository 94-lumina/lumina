use std::{fs, io::Write, path::Path};

use zip::write::SimpleFileOptions;

use super::*;
use crate::tests::{folder, sum, Release as Server};

fn packed(files: &[(&str, &str)]) -> Vec<u8> {
    let mut made = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in files {
        made.start_file(*name, SimpleFileOptions::default())
            .unwrap();
        made.write_all(content.as_bytes()).unwrap();
    }
    made.finish().unwrap().into_inner()
}

/// An installed app, with what its user made in it.
fn installed(name: &str) -> std::path::PathBuf {
    let app = folder(name);
    for (path, content) in [
        ("lumina.exe", "old program"),
        ("browser-extension/manifest.json", "old extension"),
        ("data/profiles.json", "mine"),
        ("models/one.onnx", "fetched"),
        ("note.txt", "mine too"),
    ] {
        put(&app, path, content);
    }
    app
}

fn put(app: &Path, path: &str, content: &str) {
    let place = app.join(path);
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    fs::write(place, content).unwrap();
}

fn read(app: &Path, path: &str) -> String {
    fs::read_to_string(app.join(path)).unwrap_or_else(|_| "gone".into())
}

const NEW: [(&str, &str); 3] = [
    ("Lumina/browser-extension/manifest.json", "new extension"),
    ("Lumina/lumina.exe", "new program"),
    ("Lumina/added.dll", "added"),
];

fn released(server: &Server, zip: &[u8]) -> Release {
    server.holds("Lumina.zip", zip);
    Release {
        version: "0.2.0".into(),
        address: format!("{}/Lumina.zip", server.address),
        size: zip.len() as u64,
        sha256: sum(zip),
        page: "https://example.invalid/page".into(),
    }
}

fn untouched(app: &Path) {
    assert_eq!(read(app, "lumina.exe"), "old program");
    assert_eq!(
        read(app, "browser-extension/manifest.json"),
        "old extension"
    );
    assert_eq!(read(app, "added.dll"), "gone");
    assert!(!app.join("lumina.exe.old").exists());
}

fn listed(releases: &[(&str, bool, bool, Option<&str>)]) -> String {
    let releases: Vec<String> = releases
        .iter()
        .map(|(tag, draft, prerelease, digest)| {
            let digest = digest.map_or_else(|| "null".into(), |sum| format!(r#""sha256:{sum}""#));
            format!(
                r#"{{"tag_name":"{tag}","draft":{draft},"prerelease":{prerelease},
                "html_url":"https://example.invalid/{tag}","assets":[{{"name":"Lumina.zip",
                "size":7,"digest":{digest},
                "browser_download_url":"https://example.invalid/{tag}/Lumina.zip"}}]}}"#
            )
        })
        .collect();
    format!("[{}]", releases.join(","))
}

#[test]
fn the_highest_release_above_the_apps_own_is_taken() {
    let all = listed(&[
        ("v0.9.0", false, false, Some("aa")),
        ("v0.10.0", false, false, Some("bb")),
        ("v0.2.0", false, false, Some("cc")),
    ]);
    let found = newest(&all, "0.2.0", false).unwrap().unwrap();
    assert_eq!(
        (found.version.as_str(), found.sha256.as_str(), found.size),
        ("0.10.0", "bb", 7)
    );
    assert_eq!(found.address, "https://example.invalid/v0.10.0/Lumina.zip");
    assert_eq!(found.page, "https://example.invalid/v0.10.0");
    assert!(newest(&all, "0.10.0", false).unwrap().is_none());
    assert!(newest(&all, "1.0.0", false).unwrap().is_none());
}

#[test]
fn drafts_previews_other_tags_and_ones_without_a_sum_are_passed_over() {
    let all = listed(&[
        ("v0.5.0", true, false, Some("aa")),
        ("v0.6.0", false, true, Some("aa")),
        ("models-v9", false, false, Some("aa")),
        ("v0.7", false, false, Some("aa")),
        ("v0.8.0", false, false, None),
        ("v0.2.0", false, false, Some("bb")),
    ]);
    assert_eq!(
        newest(&all, "0.1.0", false).unwrap().unwrap().version,
        "0.2.0"
    );
    assert!(newest("not json", "0.1.0", false).is_err());
}

#[test]
fn pre_releases_are_offered_only_to_those_who_try_them() {
    let all = listed(&[
        ("v0.4.0", true, true, Some("aa")),
        ("v0.3.0", false, true, Some("cc")),
        ("v0.2.0", false, false, Some("bb")),
    ]);
    let offered = |own, previews| {
        let found = newest(&all, own, previews).unwrap();
        found.map(|release| release.version)
    };
    assert_eq!(offered("0.1.0", false).as_deref(), Some("0.2.0"));
    assert_eq!(offered("0.1.0", true).as_deref(), Some("0.3.0"));
    assert_eq!(offered("0.3.0", true), None, "a draft is nobody's");
}

#[test]
fn the_releases_are_asked_of_the_address_given() {
    let server = Server::new(&[]);
    server.holds(
        "releases",
        listed(&[("v0.2.0", false, false, Some("aa"))]).as_bytes(),
    );
    let found = check(&format!("{}/releases", server.address), "0.1.0", false).unwrap();
    assert_eq!(found.unwrap().version, "0.2.0");
}

#[test]
fn a_folder_that_cannot_be_written_is_known() {
    let app = installed("writable");
    assert!(writable(&app));
    assert!(!writable(&app.join("note.txt")));
}

#[test]
fn the_packages_files_take_their_places_and_the_users_stay() {
    let (server, app) = (Server::new(&[]), installed("update"));
    let mut told = 0;
    install(&released(&server, &packed(&NEW)), &app, |done, _| {
        told = done
    })
    .unwrap();
    assert!(told > 0);
    assert_eq!(read(&app, "lumina.exe"), "new program");
    assert_eq!(
        read(&app, "browser-extension/manifest.json"),
        "new extension"
    );
    assert_eq!(read(&app, "added.dll"), "added");
    assert_eq!(read(&app, "data/profiles.json"), "mine");
    assert_eq!(read(&app, "models/one.onnx"), "fetched");
    assert_eq!(read(&app, "note.txt"), "mine too");
    assert_eq!(read(&app, "lumina.exe.old"), "old program");
    // At the next start.
    assert!(finish(&app));
    assert!(!app.join("lumina.exe.old").exists() && !app.join("update").exists());
    assert!(!finish(&app), "told once");
}

#[test]
fn a_zip_that_is_not_the_released_one_changes_nothing() {
    let (server, app) = (Server::new(&[]), installed("wrong"));
    let mut release = released(&server, &packed(&NEW));
    release.sha256 = sum(b"another");
    assert!(install(&release, &app, |_, _| {}).is_err());
    untouched(&app);
}

#[test]
fn a_zip_that_reaches_outside_or_for_the_users_files_is_refused_whole() {
    for bad in [
        "Lumina/../outside.txt",
        "elsewhere.txt",
        "Lumina/data/profiles.json",
        "Lumina/models/one.onnx",
        "Lumina/C:/outside.txt",
    ] {
        let (server, app) = (Server::new(&[]), installed("outside"));
        let zip = packed(&[NEW[0], NEW[1], (bad, "bad")]);
        assert!(
            install(&released(&server, &zip), &app, |_, _| {}).is_err(),
            "{bad}"
        );
        untouched(&app);
        assert_eq!(read(&app, "data/profiles.json"), "mine");
    }
}

#[test]
fn the_program_is_the_last_to_be_replaced() {
    let files = ["lumina.exe", "openvino/openvino.dll", "zz.txt", "added.dll"];
    let ordered = in_order(files.map(String::from).to_vec());
    assert_eq!(ordered.last().unwrap(), "lumina.exe");
    assert_eq!(ordered[0], "added.dll");
}

#[test]
fn a_replacement_cut_short_is_undone_at_the_next_start() {
    let app = installed("cut");
    // As a power cut would leave it: one file replaced, one new, the program not reached.
    put(
        &app,
        "update/plan",
        "+added.dll\n~browser-extension/manifest.json\n~lumina.exe",
    );
    put(&app, "added.dll", "added");
    put(&app, "browser-extension/manifest.json.old", "old extension");
    put(&app, "browser-extension/manifest.json", "new extension");
    assert!(!finish(&app), "nothing was updated");
    untouched(&app);
    assert!(!app.join("browser-extension/manifest.json.old").exists());
    assert!(!app.join("update").exists());
}

#[test]
fn a_replacement_that_fails_halfway_leaves_the_old_app_whole() {
    let (server, app) = (Server::new(&[]), installed("halfway"));
    // A file where the package has a folder: it cannot be made.
    put(&app, "zz", "a file");
    let zip = packed(&[NEW[0], NEW[1], NEW[2], ("Lumina/zz/last.txt", "last")]);
    assert!(install(&released(&server, &zip), &app, |_, _| {}).is_err());
    untouched(&app);
    assert_eq!(read(&app, "zz"), "a file");
    assert!(!finish(&app), "nothing was updated");
}
