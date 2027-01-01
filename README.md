# Lumina

Live reader for the English or Vietnamese subtitles of a game: it watches areas of the game's
window and shows each subtitle once. PP-OCR models on OpenVINO, CPU only, Windows. Written in Rust with
an iced interface. English subtitles can be translated into Vietnamese
([lumina-en2vi](https://github.com/94-lumina/lumina-en2vi)), and Vietnamese lines read aloud (ViVut).

- Use: unzip the package and start `lumina.exe`. Choose the game's window, then press
  "Hiện trong game": the app becomes a small button over the game.
  It needs the game in borderless or windowed mode.
- From a clone, first get the models: `python fetch_models.py`.
- Develop, test, package: [docs/ops/setup.md](docs/ops/setup.md).
- How it works: [docs/README.md](docs/README.md).

Licence: MIT ([LICENSE](LICENSE)); the models and other third-party files keep their own,
see [NOTICE.md](NOTICE.md).
