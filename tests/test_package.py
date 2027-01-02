"""build_package.py: what goes into the folder the Rust app is given out as."""
import json
import re
import sys
import zipfile
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

import build_package
import fetch_models
from languages import LANGUAGES  # noqa: E402


def test_a_missing_input_stops_the_build_and_is_named(tmp_path):
    present = tmp_path / "here.dll"
    present.write_bytes(b"x")
    files = [(present, "here.dll"), (tmp_path / "gone.onnx", "models/gone.onnx")]
    with pytest.raises(SystemExit, match="gone.onnx"):
        build_package.gather(tmp_path / "Lumina", files)
    assert not (tmp_path / "Lumina").exists()


def test_files_are_copied_to_their_places_and_old_ones_go(tmp_path):
    source = tmp_path / "model"
    source.write_bytes(b"abc")
    folder = tmp_path / "Lumina"
    (folder / "old").mkdir(parents=True)
    build_package.gather(folder, [(source, "openvino/model.dll")])
    assert (folder / "openvino" / "model.dll").read_bytes() == b"abc"
    assert not (folder / "old").exists()


def test_the_package_has_the_files_the_app_looks_for_and_the_list_names_its_models():
    paths = (ROOT / "rust" / "app" / "src" / "paths.rs").read_text(encoding="utf-8")
    listed = paths.split("pub const LIBRARIES")[1].split("];")[0]
    libraries = {f"openvino/{name}" for name in re.findall(r'"([^"]+\.dll)"', listed)}
    placed = {destination for _, destination in build_package.package_files()}
    assert len(libraries) == 5 and libraries <= placed
    assert {"lumina.exe", "msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"} <= placed
    detector = re.search(r'const DETECTOR: &str = "([^"]+)"', paths)[1]
    recognizers = [language.recognizer for language in LANGUAGES.values()]
    voice = ("model.onnx", "vocab.json", "sea_g2p.bin", "vm_adam.bin", "vf_mai_anh.bin",
             "vm_duc_tri.bin", "vf_kim_thanh.bin")
    translation = ("encoder_model.onnx", "decoder_model_merged.onnx", "spm.model")
    looked_for = {detector, *recognizers, *(f"speech/{name}" for name in voice),
                  *(f"translation/{name}" for name in translation)}
    assert {file["path"] for file in model_list()["files"]} == looked_for
    assert not [name for name in placed if name.startswith("models/")]


def model_list():
    return json.loads((ROOT / "models.json").read_text(encoding="utf-8"))


def test_the_list_has_the_sums_the_models_were_fetched_with():
    pinned = dict(fetch_models.SHA256)
    for folder, packages in (("speech", fetch_models.PACKAGES), ("translation", fetch_models.TRANSLATION)):
        for _, files in packages.values():
            pinned.update({f"{folder}/{name}": sha256 for name, sha256, _ in files.values()})
    listed = model_list()
    assert listed["release"].startswith("https://github.com/94-lumina/lumina/releases/download/models-v")
    for file in listed["files"]:
        assert file["sha256"] == pinned[file["path"]], file["path"]
        assert file["asset"] == file["path"].rsplit("/", 1)[-1] and file["size"] > 0
    assets = [file["asset"] for file in listed["files"]]
    assert len(set(assets)) == len(assets), "a release has no folders"


def test_the_release_of_the_models_is_gathered_only_from_the_listed_files(tmp_path):
    (tmp_path / "models" / "speech").mkdir(parents=True)
    (tmp_path / "models" / "speech" / "a.bin").write_bytes(b"abc")
    entry = {"asset": "a.bin", "path": "speech/a.bin", "size": 3,
             "sha256": fetch_models.checksum(b"abc")}
    fetch_models.stage(tmp_path / "out", [entry], tmp_path / "models")
    assert (tmp_path / "out" / "a.bin").read_bytes() == b"abc"
    (tmp_path / "models" / "speech" / "a.bin").write_bytes(b"abd")
    with pytest.raises(ValueError, match="a.bin"):
        fetch_models.stage(tmp_path / "again", [entry], tmp_path / "models")


def test_the_package_carries_the_whole_browser_extension_but_its_tests():
    extension = ROOT / "browser-extension"
    wanted = {f"browser-extension/{path.relative_to(extension).as_posix()}"
              for path in extension.rglob("*") if path.is_file() and "tests" not in path.parts}
    placed = {destination for _, destination in build_package.package_files()
              if destination.startswith("browser-extension/")}
    assert "browser-extension/manifest.json" in wanted and placed == wanted


def test_what_the_user_made_beside_the_program_outlives_a_build_and_stays_out_of_the_zip(tmp_path):
    source = tmp_path / "program"
    source.write_bytes(b"new")
    folder = tmp_path / "out" / "Lumina"
    (folder / "data").mkdir(parents=True)
    (folder / "data" / "profiles.json").write_text("mine")
    (folder / "models").mkdir()
    (folder / "models" / "fetched.onnx").write_bytes(b"m")
    (folder / "old.dll").write_bytes(b"x")
    build_package.gather(folder, [(source, "lumina.exe")])
    assert (folder / "data" / "profiles.json").read_text() == "mine"
    assert (folder / "models" / "fetched.onnx").read_bytes() == b"m"
    assert not (folder / "old.dll").exists()
    with zipfile.ZipFile(build_package.pack(folder)) as archive:
        assert archive.namelist() == ["Lumina/lumina.exe"]


def test_the_package_carries_its_licence_and_a_guide_for_its_user():
    placed = {destination for _, destination in build_package.package_files()}
    assert {"LICENSE", "HUONG-DAN.txt"} <= placed


def test_the_app_and_the_tools_know_the_same_languages():
    modules = (ROOT / "rust" / "core" / "src" / "language").rglob("*.rs")
    codes = [
        code
        for module in modules
        for code in re.findall(r'fn code\(&self\)[^{]*\{\s*"(\w+)"', module.read_text(encoding="utf-8"))
    ]
    assert sorted(codes) == sorted(LANGUAGES)


def test_the_notice_names_every_package_and_prints_a_shared_text_once():
    text = build_package.notice([("one 1.0 (MIT)", ["same words"]), ("two 2.0 (MIT)", ["same words", "its own"])])
    assert "one 1.0 (MIT)" in text and "two 2.0 (MIT)" in text
    assert text.count("same words") == 1 and text.count("its own") == 1


def test_nothing_the_engine_loads_can_reach_the_network():
    # OpenVINO's Python package reported to Google Analytics; the libraries must not.
    for source, destination in build_package.package_files():
        if destination.startswith("openvino/"):
            found = re.findall(rb"(?i)(ws2_32|wsock32|winhttp|wininet)\.dll", source.read_bytes())
            assert not found, (destination, found)


def test_the_exe_is_built_without_the_folders_of_this_machine():
    flags = build_package.rust_flags(Path("C:/Users/Some One"), Path("D:/work/repo")).split("\x1f")
    assert "--remap-path-prefix=C:\\Users\\Some One=~" in flags
    assert "--remap-path-prefix=D:\\work\\repo=." in flags
    assert "-Clink-arg=/PDBALTPATH:lumina.pdb" in flags


def test_the_exe_starts_without_directml():
    # The app reads on the processor: the library ONNX Runtime was built against is never used.
    flags = build_package.rust_flags(Path("C:/Users/Some One"), Path("D:/work/repo")).split("\x1f")
    assert "-Clink-arg=/DELAYLOAD:DirectML.dll" in flags and "-Clink-arg=delayimp.lib" in flags


def test_what_the_exe_imports_is_read():
    assert "kernel32.dll" in build_package.imports(Path(sys.executable))


def test_a_package_that_would_not_start_or_tells_of_its_maker_is_refused():
    home = Path("C:/Users/Some One")
    shipped = ["msvcp140.dll"]
    assert build_package.faults({"kernel32.dll", "msvcp140.dll"}, b"nothing", home, shipped) == []
    for imported, content, said in (
        ({"msvcp140_1.dll"}, b"", "msvcp140_1.dll"),
        ({"directml.dll"}, b"", "directml.dll"),
        (set(), b"x C:\\Users\\some one\\.cargo", "folder"),
        (set(), b"x c:/users/Some One/.cargo", "folder"),
    ):
        faults = build_package.faults(imported, content, home, shipped)
        assert len(faults) == 1 and said in faults[0], faults


def test_the_notice_covers_the_voice():
    titles = " | ".join(title for title, _ in build_package.parts())
    for name in ("ViVut", "sea-g2p", "espeak-ng", "ONNX Runtime", "QuickJS"):
        assert name in titles, name


def test_the_notice_covers_the_crate_we_patched():
    named = {crate["name"] for crate in build_package.crates()}
    assert {"iced", "iced_graphics", "iced_tiny_skia", "tray-icon"} <= named
    assert "lumina-core" not in named


def test_the_notice_leaves_out_what_only_the_tests_build():
    named = {crate["name"] for crate in build_package.crates()}
    # The tests' renderer can use the graphics card; the app's cannot.
    assert not named & {"iced_wgpu", "wgpu", "iced_test"}
    assert "iced_tiny_skia" in named


def test_every_crate_without_a_licence_file_has_a_text():
    for title, texts in build_package.parts():
        assert texts or title.startswith("Microsoft"), title


def test_a_release_tag_must_name_the_version_of_the_app_and_of_the_extension(tmp_path):
    (tmp_path / "rust").mkdir()
    (tmp_path / "browser-extension").mkdir()
    (tmp_path / "rust" / "Cargo.toml").write_text(
        '[workspace.dependencies]\npng = { version = "0.18" }\n[workspace.package]\nversion = "1.2.3"\n')
    manifest = tmp_path / "browser-extension" / "manifest.json"
    manifest.write_text('{"manifest_version": 3, "version": "1.2.3"}')
    assert build_package.tag_faults("v1.2.3", tmp_path) == []
    for tag in ("v1.2.4", "1.2.3", "v1.2.3-rc1"):
        assert len(build_package.tag_faults(tag, tmp_path)) == 2, tag
    manifest.write_text('{"manifest_version": 3, "version": "1.2.2"}')
    faults = build_package.tag_faults("v1.2.3", tmp_path)
    assert len(faults) == 1 and "manifest.json" in faults[0] and "1.2.2" in faults[0]


def test_the_store_gets_the_extension_without_the_key_it_refuses(tmp_path):
    archive = build_package.store_zip(tmp_path)
    extension = ROOT / "browser-extension"
    with zipfile.ZipFile(archive) as made:
        assert sorted(made.namelist()) == sorted(build_package.EXTENSION)
        sent = json.loads(made.read("manifest.json"))
        assert made.read("background.js") == (extension / "background.js").read_bytes()
    kept = json.loads((extension / "manifest.json").read_text(encoding="utf-8"))
    # The key stays in the repository: it fixes the ID of the extension loaded from a folder.
    assert "key" in kept and sent == {name: value for name, value in kept.items() if name != "key"}
