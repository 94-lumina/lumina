//! Where the models, OpenVINO and the user's files are.

use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
};

use lumina_core::language::Language;
use lumina_core::ocr::engine::Models;

/// The OpenVINO files the reader loads.
pub const LIBRARIES: [&str; 5] = [
    "openvino.dll",
    "openvino_c.dll",
    "openvino_intel_cpu_plugin.dll",
    "openvino_onnx_frontend.dll",
    "tbb12.dll",
];

/// The folder the program lies in.
pub fn program_folder() -> PathBuf {
    let program = env::current_exe().unwrap_or_default();
    program.parent().unwrap_or(Path::new("")).to_path_buf()
}

/// The user's files travel with the program; a build of the package leaves them alone.
fn user_folder() -> PathBuf {
    program_folder().join("data")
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
    /// The folder of the detector and of each language's recognizer.
    models: PathBuf,
    pub libraries: PathBuf,
}

const DETECTOR: &str = "ch_PP-OCRv5_det_mobile.onnx";

impl Files {
    /// Where the models lie.
    pub fn folder(&self) -> &Path {
        &self.models
    }

    pub fn models(&self, language: Language) -> Models {
        Models {
            detector: self.models.join(DETECTOR),
            recognizer: self.models.join(language.recognizer_file()),
        }
    }

    /// The folder of the translation model, which is loaded only when a line is to be
    /// translated.
    pub fn translation(&self) -> PathBuf {
        self.models.join("translation")
    }

    /// The folder of the voice's files, which are loaded only when a line is to be read.
    pub fn voice(&self) -> PathBuf {
        self.models.join("speech")
    }

    pub fn missing(&self) -> Vec<PathBuf> {
        let recognizers = Language::ALL.map(Language::recognizer_file);
        std::iter::once(DETECTOR.to_string())
            .chain(recognizers)
            .map(|name| self.models.join(name))
            .chain(LIBRARIES.iter().map(|name| self.libraries.join(name)))
            .filter(|path| !path.is_file())
            .collect()
    }
}

/// The files of a package unzipped into `folder`.
#[cfg_attr(not(any(feature = "packaged", test)), allow(dead_code))]
fn beside(folder: &Path) -> Files {
    Files {
        models: folder.join("models"),
        libraries: folder.join("openvino"),
    }
}

/// A package looks beside itself only, so that a file left out of it is noticed.
#[cfg(feature = "packaged")]
pub fn files() -> Files {
    beside(&program_folder())
}

/// The repository this was built from.
#[cfg(not(feature = "packaged"))]
pub fn files() -> Files {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packages = root.join(".venv/Lib/site-packages");
    Files {
        models: root.join("models"),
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
    fn each_language_has_its_recognizer_and_all_are_wanted() {
        let files = beside(Path::new("C:/unzipped"));
        let detector = files.models(Language::English).detector;
        for language in Language::ALL {
            let models = files.models(language);
            assert_eq!(models.detector, detector);
            assert!(models.recognizer.ends_with(language.recognizer_file()));
            assert!(files.missing().contains(&models.recognizer));
        }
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
    fn the_users_files_are_kept_in_a_folder_beside_the_program() {
        let data = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data");
        for path in [profiles(), results(), log()] {
            assert_eq!(path.parent(), Some(data.as_path()));
        }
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
