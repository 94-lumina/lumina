//! Where the models, OpenVINO and the user's files are.

use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
};

use lumina_core::ocr::engine::Models;
use lumina_core::ocr::Language;

/// The OpenVINO files the reader loads.
pub const LIBRARIES: [&str; 5] = [
    "openvino.dll",
    "openvino_c.dll",
    "openvino_intel_cpu_plugin.dll",
    "openvino_onnx_frontend.dll",
    "tbb12.dll",
];

/// The user's folder; the name is that of the earlier app, so that profiles stay.
fn user_folder() -> PathBuf {
    let home = env::var_os("USERPROFILE").unwrap_or_default();
    PathBuf::from(home).join("SubtitleReader")
}

pub fn profiles() -> PathBuf {
    user_folder().join("profiles.json")
}

pub fn results() -> PathBuf {
    user_folder().join("result.txt")
}

pub fn log() -> PathBuf {
    user_folder().join("app.log")
}

/// What the program reads besides the user's own files.
pub struct Files {
    detector: PathBuf,
    recognizer: PathBuf,
    vietnamese: PathBuf,
    pub libraries: PathBuf,
}

impl Files {
    pub fn models(&self, language: Language) -> Models {
        Models {
            detector: self.detector.clone(),
            recognizer: match language {
                Language::English => self.recognizer.clone(),
                Language::Vietnamese => self.vietnamese.clone(),
            },
        }
    }

    pub fn missing(&self) -> Vec<PathBuf> {
        [&self.detector, &self.recognizer, &self.vietnamese]
            .into_iter()
            .cloned()
            .chain(LIBRARIES.iter().map(|name| self.libraries.join(name)))
            .filter(|path| !path.is_file())
            .collect()
    }
}

/// The files of a package unzipped into `folder`.
#[cfg_attr(not(any(feature = "packaged", test)), allow(dead_code))]
fn beside(folder: &Path) -> Files {
    Files {
        detector: folder.join("models/ch_PP-OCRv5_det_mobile.onnx"),
        recognizer: folder.join("models/subtitle_rec_en.onnx"),
        vietnamese: folder.join("models/subtitle_rec_vi.onnx"),
        libraries: folder.join("openvino"),
    }
}

/// A package looks beside itself only, so that a file left out of it is noticed.
#[cfg(feature = "packaged")]
pub fn files() -> Files {
    let program = env::current_exe().unwrap_or_default();
    beside(program.parent().unwrap_or(Path::new("")))
}

/// The repository this was built from.
#[cfg(not(feature = "packaged"))]
pub fn files() -> Files {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packages = root.join(".venv/Lib/site-packages");
    Files {
        detector: root.join("models/ch_PP-OCRv5_det_mobile.onnx"),
        recognizer: root.join("models/subtitle_rec_en.onnx"),
        vietnamese: root.join("models/subtitle_rec_vi.onnx"),
        libraries: packages.join("openvino/libs"),
    }
}

/// Makes OpenVINO's libraries findable. Call before any other thread starts.
pub fn prepare_engine(libraries: &Path) {
    let path = env::var_os("PATH").unwrap_or_default();
    let search = std::iter::once(libraries.to_path_buf()).chain(env::split_paths(&path));
    // A folder with the separator in its name cannot be listed; PATH stays as it is.
    if let Ok(joined) = env::join_paths(search) {
        env::set_var::<_, &OsStr>("PATH", &joined);
    }
    // These name an installed OpenVINO, which would be taken instead of ours.
    for name in [
        "OPENVINO_BUILD_DIR",
        "OPENVINO_INSTALL_DIR",
        "INTEL_OPENVINO_DIR",
    ] {
        env::remove_var(name);
    }
    env::set_var("OPENVINO_TELEMETRY_OPTOUT", "1");
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn each_language_has_its_recognizer_and_both_are_wanted() {
        let files = beside(Path::new("C:/unzipped"));
        let english = files.models(Language::English);
        let vietnamese = files.models(Language::Vietnamese);
        assert_eq!(english.detector, vietnamese.detector);
        assert!(vietnamese.recognizer.ends_with("subtitle_rec_vi.onnx"));
        assert!(files.missing().contains(&vietnamese.recognizer));
    }

    #[test]
    fn a_package_keeps_its_files_beside_the_program() {
        let files = beside(Path::new("C:/unzipped"));
        let models = files.models(Language::English);
        for path in [&models.detector, &models.recognizer] {
            assert!(path.starts_with("C:/unzipped/models"), "{path:?}");
        }
        assert_eq!(files.libraries, Path::new("C:/unzipped/openvino"));
    }

    #[test]
    fn what_is_missing_is_named() {
        let folder = std::env::temp_dir().join(format!("lumina-app-{}-paths", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let files = beside(&folder);
        assert_eq!(files.missing().len(), 3 + LIBRARIES.len());
        fs::create_dir_all(folder.join("models")).unwrap();
        fs::create_dir_all(folder.join("openvino")).unwrap();
        let models = files.models(Language::English);
        fs::write(&models.detector, "").unwrap();
        fs::write(&models.recognizer, "").unwrap();
        fs::write(files.models(Language::Vietnamese).recognizer, "").unwrap();
        for name in &LIBRARIES[1..] {
            fs::write(files.libraries.join(name), "").unwrap();
        }
        assert_eq!(files.missing(), [files.libraries.join(LIBRARIES[0])]);
    }
}
