Status: done 2026-12-29; tried and accepted by the owner.

# Packaging the Rust app

## Intent

The app runs on a Windows computer that has no Python, Rust or Node: unzip, start
`lumina.exe`. Today it takes its models and OpenVINO from the repository.

**Not now:** an installer, code signing. Models leaving the zip and updates are designed in
[downloads.md](downloads.md).

## Approaches

| Way | For | Against |
|---|---|---|
| **A folder to unzip** (chosen) | like the Python build; an installer can be added later | no shortcut; the folder stays whole |
| Installer (NSIS) | Start menu, uninstall | another build tool; unsigned, so SmartScreen warns |
| One exe | nothing to keep together | unpacks models and DLLs at run time; antivirus may object |

The owner chose the first, and to remove the Python app only after using the package.

## The folder

    dist\Lumina\
      lumina.exe
      msvcp140.dll  msvcp140_1.dll  vcruntime140.dll  vcruntime140_1.dll
      openvino\  openvino.dll  openvino_c.dll  openvino_intel_cpu_plugin.dll
                 openvino_onnx_frontend.dll  tbb12.dll
      browser-extension\  loaded unpacked in the browser (see video-subtitles.md)
      LICENSE  NOTICE.txt
      HUONG-DAN.txt  the user's guide, in Vietnamese; kept in the repository's root

and `dist\Lumina.zip` of it: about 110 MB, 35 MB zipped. The models (`models\`, about 200 MB)
are fetched by the app at its first start ([downloads.md](downloads.md)).

## Parts

- **Build:** `.venv\Scripts\python.exe build_package.py [folder]` builds the exe,
  copies the files and zips, without the models. A missing input stops it, naming the file.
- **Paths** (`rust/app/src/paths.rs`): a cargo feature `packaged` takes models and OpenVINO
  from the folder of the exe and has no way back to the repository, so a file left out shows
  on the build machine too. Without it, as today.
- **No build-machine paths in the exe:** the package build remaps them; today the exe
  holds the user's folder name.
- **Failures are seen:** errors go to `data\app.log`. A start that
  fails (missing file, unreadable profiles) also shows a message box; the call
  lives in `capture`, the only crate with `unsafe`. A reader thread that panics is logged and
  shown in the window.
- **NOTICE.txt:** OpenVINO, oneTBB, PaddleOCR models and OpenCV (rectangle code) under
  Apache-2.0 with its text; ViVut, the sea-g2p dictionary, ONNX Runtime and QuickJS; the translation model; the Rust crates built in (the patched one too), with their licences; the
  Microsoft C++ runtime.
- `data\` beside the exe holds the user's files (settings, `result.txt`, log). A build leaves
  it and keeps it out of the zip. A folder that cannot be written, as under Program Files,
  will not do.

## Before it is zipped

The build stops if the exe needs a C++ runtime library that is not carried or cannot start
without `DirectML.dll`, or if it holds the folder of the user who built it.

## Required tests

- With `packaged`, the model and library paths are under the exe's folder.
- A missing model or DLL folder is reported by name.
- A panic of the reader thread reaches the window as an error and the log.
- The build stops when an input file is missing.
- The package: no file outside it is opened (checked by the loaded modules of the running
  exe), and no user folder name is found in `lumina.exe`.

## Accepted when

The owner unzips it, reads a game with it, and nothing is missing. A computer without
Python and Rust, if the owner has one, is the real test: the build machine has everything.
No web view is needed since the interface is in iced ([ui](ui.md)).

## Built (2026-12-29)

Unzipped under a folder with Vietnamese letters and spaces, with only Windows on `PATH`: the
package read a test window and wrote `result.txt`; every module it loaded came from the
folder or Windows (and an overlay that hooks every program); `lumina.exe` holds no folder
name of the build machine; with `tbb12.dll` taken away it showed a box and logged the file.

The owner then tried the package and found it fine. Not known to be tried: a computer
without Python and Rust.

Known limits:

- The exe is not signed: Windows may warn when a downloaded copy is first started.
- Building into a folder whose `lumina.exe` is running fails after removing part of it.
- After the reader thread dies, a subtitle that was on screen stays there.
