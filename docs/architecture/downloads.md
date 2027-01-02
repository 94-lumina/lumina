Status: design agreed 2027-01-02. Fetching the models is built and its release, `models-v3`, published;
updating the app is built and was tried against a server on the build computer. The app's
`v0.1.0` is a pre-release for the owner's trial; no update from a GitHub release has been tried.

# Fetching the models, updating the app

## Intent

The zip is small; the app fetches its models on first start and later brings itself up to date.
Both must be in the first release: a version without them cannot reach the next by itself.

**Not now:** a zip with the models for computers without a network, signing, an installer,
updates installed without being asked.

## Approaches

| Way | For | Against |
|---|---|---|
| Everything in one zip | works offline | about 175 MB for every update |
| Update that fetches changed files only | works offline at first | two kinds of update, more to go wrong |
| **Models outside the zip** (chosen) | one kind of update, small | first start needs a network |

## What is where

| Where | What |
|---|---|
| `Lumina.zip` | the exe, OpenVINO, the C++ runtime, the extension, licences, the guide |
| `models\` beside the exe | reading, voice and translation models, about 200 MB |
| release `models-v<n>` of this repository | every file of those models, as it is used |
| `models.json` (repository's root) | for each file: asset, place, size, SHA-256; and the release |

- `data\` (the user's files) and `models\` are never in the zip. A build and an update leave
  them alone; a zip unzipped to another place starts without them.
- `models.json` is built into the exe: a version of the app takes exactly these files. Other
  models come with a new version of the app; they have no version of their own.
- `fetch_models.py` still takes each file from where it is made; a test holds its sums equal to
  the list's. `fetch_models.py --stage <folder>` gathers the release's files. A developer's
  build reads `models/` as before.
- The release holds the voice (dictionary already trimmed) and the translation model too, so
  that a user depends on this repository only. The licences stay in `NOTICE.txt`.

## First start

- The app checks each listed file: present, of the size, and recorded in
  `models\installed.json` with the listed sum. Files are not hashed at every start; a right
  one that is not recorded, as one copied by hand, is hashed once and recorded.
- Anything wrong: a screen with the size, a button "Tải", progress and "Thử lại". Nothing else
  runs; the extension reports that Lumina is not open.
- A file is written as `.part`, takes its name once the sum is right, and is then recorded.
  After a failure only the missing files are fetched again.
- When all are there, files fetched for an earlier list and no longer named are removed,
  others are left, and the app restarts. A failure is also written to `app.log`.

## Updating

- On start, once, in the background: ask GitHub for this repository's releases. Take the
  highest `vX.Y.Z` above the app's own, not a draft or pre-release. `models-v*` are passed
  over. A failure says nothing.
- A trial channel: with "Nhận cả bản thử nghiệm" on (off by default; `beta_updates` in
  `data\profiles.json`), pre-releases are offered too, so that a release and the update to it
  are tried before everyone gets them. Turning it on or off looks again at once. Off does not
  go back to an older version: only a higher one is ever offered.
- The main screen then shows "Có bản X.Y.Z" and "Cập nhật". Nothing is fetched until pressed.
- Settings: the version, "Kiểm tra cập nhật", and a switch for the check on start (on).
- `Lumina.zip` is fetched and checked against the SHA-256 GitHub gives for the asset; without
  one, or with another, it is refused. It is unpacked into `update\` in the app's folder.
- Each file of the package takes the place of the old one, which is renamed `.old` (Windows
  lets a running program be renamed). A failure puts every old one back.
- The app restarts, removes the `.old` files and says to press "Reload" on the extension.
- Only files the package ships are touched: whatever else is in the folder stays.
- A folder that cannot be written: open the release's page instead.
- A look the user did not ask for says something only when there is a newer version.
- What is to be replaced is written down first and the exe goes last: a replacement cut short is
  undone at the next start.
- A download is given up after a minute of silence; Windows' proxy is used. The user is told the
  kind of failure in Vietnamese, the log has the details.
- The reminder to press "Reload" stays beside an offer of a still newer version.
- Only a packaged build checks.

## Safety

- HTTPS only; the request names the app and nothing about the computer or its user.
- A path in the zip that leads outside the folder refuses the whole zip.
- The sum catches a broken download, not a release put there by someone who took the GitHub
  account. Signing with a key of the owner's would; left for later.

## Parts

    rust/fetch        new crate: the list, download and check, unpack, replace; no window code
    rust/app          fetching.rs (first start), updates.rs, the notice and the settings
    models.json       the pinned files
    build_package.py  leaves the models out, keeps `models\` like `data\`

## Required tests

Against a server on this computer:

- A file of a wrong sum or cut short is not kept; the next try fetches it.
- Present files are not fetched again; a changed sum fetches that file only.
- The version chosen: higher ones only; drafts, `models-v*`, and pre-releases unless asked for, passed over.
- A zip of a wrong sum, without a sum, or with a path outside is refused, nothing changed.
- A replacement that fails halfway leaves the old app whole.
- `models.json` names every file the app looks for.
- The package holds no model.

## Order

1. The list, the release `models-v3`, the first-start screen, the package without models.
2. Updating.
3. `v0.1.0` as a pre-release, which the owner tries and then marks as the latest
   ([release steps](../ops/setup.md)). Publishing a release is the owner's to order.
4. Updating is tried for real with the release after it.
