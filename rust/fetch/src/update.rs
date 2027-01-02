//! Finds a newer release of the app and puts its files in the place of the old ones.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize;

use crate::{agent, beside, fetch_one, Entry, Failed, Reason};

#[cfg(test)]
mod tests;

/// The release's file, and the folder every file of it lies in.
const ZIP: &str = "Lumina.zip";
const TOP: &str = "Lumina/";
/// In the app's folder while it is updated.
const WORK: &str = "update";
/// What an update that took place leaves for the next start: the files whose old ones remain.
const DONE: &str = "done";
/// What is about to be replaced: without `done` beside it, the replacement was cut short.
const PLAN: &str = "plan";
const PROGRAM: &str = "lumina.exe";
const OLD: &str = ".old";
/// The user's and the fetched folders, which no update may touch.
const KEPT: [&str; 2] = ["data", "models"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Of its `Lumina.zip`.
    pub address: String,
    pub size: u64,
    pub sha256: String,
    /// For a person to read and download from.
    pub page: String,
}

#[derive(Deserialize)]
struct Published {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    html_url: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

/// `X.Y.Z` as numbers, which order as versions do.
fn version(text: &str) -> Option<[u64; 3]> {
    let parts: Vec<u64> = text
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// The highest release above `own` that can be checked, from GitHub's list of releases. Drafts
/// and releases of anything else than the app, as of models, are passed over; so are
/// pre-releases, unless `previews` are asked for.
pub fn newest(json: &str, own: &str, previews: bool) -> Result<Option<Release>, Failed> {
    let published: Vec<Published> =
        serde_json::from_str(json).map_err(|error| Failed::new(Reason::Disk, error))?;
    let own = version(own);
    Ok(published
        .into_iter()
        .filter(|release| !release.draft && (previews || !release.prerelease))
        .filter_map(|release| {
            let text = release.tag_name.strip_prefix('v')?.to_string();
            let number = version(&text).filter(|number| Some(*number) > own)?;
            let asset = release.assets.into_iter().find(|asset| asset.name == ZIP)?;
            let sha256 = asset.digest?.strip_prefix("sha256:")?.to_string();
            let release = Release {
                version: text,
                address: asset.browser_download_url,
                size: asset.size,
                sha256,
                page: release.html_url,
            };
            Some((number, release))
        })
        .max_by_key(|(number, _)| *number)
        .map(|(_, release)| release))
}

/// Asks `api` for the releases.
pub fn check(api: &str, own: &str, previews: bool) -> Result<Option<Release>, Failed> {
    let failed = |error: ureq::Error| Failed::new(Reason::Disk, error);
    let json = agent(api)
        .get(api)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(failed)?
        .body_mut()
        .read_to_string()
        .map_err(failed)?;
    newest(&json, own, previews)
}

/// Whether files can be made in the app's folder.
pub fn writable(app: &Path) -> bool {
    let probe = app.join(WORK).join("probe");
    let made = fs::create_dir_all(app.join(WORK)).and_then(|()| fs::write(&probe, ""));
    let _ = fs::remove_file(probe);
    made.is_ok()
}

/// Fetches the release's zip, unpacks it and puts its files into `app`. A failure leaves the app
/// as it was. The old files stay, renamed, until `finish`: the running program is one of them.
pub fn install(release: &Release, app: &Path, told: impl FnMut(u64, u64)) -> Result<(), Failed> {
    let work = app.join(WORK);
    let installed = install_in(&work, release, app, told);
    if installed.is_err() {
        let _ = fs::remove_dir_all(&work);
    }
    installed
}

fn install_in(
    work: &Path,
    release: &Release,
    app: &Path,
    mut told: impl FnMut(u64, u64),
) -> Result<(), Failed> {
    if work.exists() {
        fs::remove_dir_all(work)?;
    }
    let zip = Entry {
        asset: ZIP.into(),
        path: ZIP.into(),
        size: release.size,
        sha256: release.sha256.clone(),
    };
    let mut done = 0;
    let agent = agent(&release.address);
    fetch_one(&agent, &release.address, work, &zip, &mut |bytes| {
        done += bytes;
        told(done, release.size);
    })?;
    let unpacked = work.join("new");
    let files = unpack(&work.join(ZIP), &unpacked)?;
    let files = in_order(files);
    let plan: Vec<String> = files
        .iter()
        .map(|path| {
            let mark = if app.join(path).exists() { '~' } else { '+' };
            format!("{mark}{path}")
        })
        .collect();
    fs::write(work.join(PLAN), plan.join("\n"))?;
    let replaced = replace(&unpacked, app, &files)?;
    fs::write(work.join(DONE), replaced.join("\n"))?;
    let _ = fs::remove_dir_all(unpacked);
    let _ = fs::remove_file(work.join(ZIP));
    Ok(())
}

/// Where a file of the zip goes in the app's folder; None if it may not go anywhere.
fn place(name: &str) -> Option<&str> {
    let path = name.strip_prefix(TOP)?;
    let plain = !path.contains(['\\', ':'])
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    let first = path.split('/').next()?;
    let kept = KEPT.iter().any(|folder| first.eq_ignore_ascii_case(folder));
    (plain && !kept && !path.is_empty()).then_some(path)
}

/// Unpacks into `folder` and names the files, in order. Every name is looked at before a file is
/// written.
fn unpack(zip: &Path, folder: &Path) -> Result<Vec<String>, Failed> {
    let bad = |error: zip::result::ZipError| Failed::new(Reason::NotListed, error);
    let mut archive = zip::ZipArchive::new(fs::File::open(zip)?).map_err(bad)?;
    let mut files = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(bad)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(bad)?;
        let Some(path) = place(&name) else {
            let said = format!("the zip holds {name}");
            return Err(Failed::new(Reason::NotListed, said));
        };
        files.push((index, path.to_string()));
    }
    for (index, path) in &files {
        let target = folder.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut entry = archive.by_index(*index).map_err(bad)?;
        let mut made = fs::File::create(target)?;
        io::copy(&mut entry, &mut made)?;
        // On the disk before it takes an old file's place.
        made.sync_all()?;
    }
    let mut files: Vec<String> = files.into_iter().map(|(_, path)| path).collect();
    files.sort();
    Ok(files)
}

/// The order the files are replaced in: the program last, so that one cut short leaves the old
/// program to undo it.
fn in_order(mut files: Vec<String>) -> Vec<String> {
    files.sort_by_key(|path| (path == PROGRAM, path.clone()));
    files
}

/// Moves each file into its place and names those that had an old one; all or nothing.
fn replace(from: &Path, app: &Path, files: &[String]) -> io::Result<Vec<String>> {
    // Each place taken, and where what was there now lies.
    let mut taken: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut replaced = Vec::new();
    let moved = files.iter().try_for_each(|path| {
        let target = app.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let old = if target.exists() {
            let old = beside(&target, OLD);
            if old.exists() {
                fs::remove_file(&old)?;
            }
            fs::rename(&target, &old)?;
            replaced.push(path.clone());
            Some(old)
        } else {
            None
        };
        taken.push((target.clone(), old));
        fs::rename(from.join(path), target)
    });
    if moved.is_err() {
        for (target, old) in taken.into_iter().rev() {
            let _ = fs::remove_file(&target);
            if let Some(old) = old {
                let _ = fs::rename(old, target);
            }
        }
    }
    moved.map(|()| replaced)
}

/// At a start: removes what an update left, undoes one that was cut short, and says whether one
/// took place.
pub fn finish(app: &Path) -> bool {
    let work = app.join(WORK);
    let done = fs::read_to_string(work.join(DONE)).ok();
    for path in done.iter().flat_map(|paths| paths.lines()) {
        let _ = fs::remove_file(beside(&app.join(path), OLD));
    }
    if done.is_none() {
        let plan = fs::read_to_string(work.join(PLAN)).unwrap_or_default();
        for line in plan.lines() {
            if let Some(path) = line.strip_prefix('+') {
                let _ = fs::remove_file(app.join(path));
            } else if let Some(path) = line.strip_prefix('~') {
                let target = app.join(path);
                let old = beside(&target, OLD);
                if old.exists() {
                    let _ = fs::remove_file(&target);
                    let _ = fs::rename(old, target);
                }
            }
        }
    }
    let _ = fs::remove_dir_all(work);
    done.is_some()
}
