"""build_package.py: what goes into the folder the Rust app is given out as."""
import re
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

import build_package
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
    build_package.gather(folder, [(source, "models/model.onnx")])
    assert (folder / "models" / "model.onnx").read_bytes() == b"abc"
    assert not (folder / "old").exists()


def test_the_package_has_the_files_the_app_looks_for():
    paths = (ROOT / "rust" / "app" / "src" / "paths.rs").read_text(encoding="utf-8")
    listed = paths.split("pub const LIBRARIES")[1].split("];")[0]
    looked_for = {f"openvino/{name}" for name in re.findall(r'"([^"]+\.dll)"', listed)}
    detector = re.search(r'const DETECTOR: &str = "([^"]+)"', paths)[1]
    recognizers = [language.recognizer for language in LANGUAGES.values()]
    looked_for |= {f"models/{name}" for name in (detector, *recognizers)}
    placed = {destination for _, destination in build_package.package_files()}
    assert len(looked_for) == 8 and looked_for <= placed
    assert {"lumina.exe", "msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"} <= placed
    voice = {"model.onnx", "vocab.json", "sea_g2p.bin", "vm_adam.bin", "vf_mai_anh.bin",
             "vm_duc_tri.bin", "vf_kim_thanh.bin"}
    assert {f"models/speech/{name}" for name in voice} <= placed


def test_the_package_carries_the_whole_browser_extension_but_its_tests():
    extension = ROOT / "browser-extension"
    wanted = {f"browser-extension/{path.relative_to(extension).as_posix()}"
              for path in extension.rglob("*") if path.is_file() and "tests" not in path.parts}
    placed = {destination for _, destination in build_package.package_files()
              if destination.startswith("browser-extension/")}
    assert "browser-extension/manifest.json" in wanted and placed == wanted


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
