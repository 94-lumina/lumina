# Lumina

Live reader for the English or Vietnamese subtitles of a game: it watches areas of the game's
window and shows each subtitle once. PP-OCR models on OpenVINO, CPU only, Windows. Written in Rust with
an iced interface. English subtitles can be translated into Vietnamese
([lumina-en2vi](https://github.com/94-lumina/lumina-en2vi)), and Vietnamese lines read aloud (ViVut).

- Use: download `Lumina.zip` from [Releases](https://github.com/94-lumina/lumina/releases),
  unzip it and start `lumina.exe`. Choose the game's window, then press
  "Hiện trong game": the app becomes a small button over the game.
  It needs the game in borderless or windowed mode.
- The first start fetches the models, about 200 MB, into `models\` beside the program.
- At each start the app asks GitHub for a newer version and offers it; nothing is fetched
  unasked, and the look can be switched off in the settings.
- From a clone, first get the models: `python fetch_models.py`. Then `scripts\run-dev.bat` runs
  the app (R in its terminal rebuilds and restarts it), `scripts\build-dist.bat` builds the
  package into `dist\`, and `scripts\clean-target.bat` removes the build output.
- Develop, test, package: [docs/ops/setup.md](docs/ops/setup.md).
- How it works: [docs/README.md](docs/README.md).

## YouTube videos

A browser extension reads a YouTube video aloud in Vietnamese and draws Vietnamese subtitles on
it, while Lumina runs. The video needs a Vietnamese or English subtitle track; an automatic one
will do. It is made for Edge. Chrome and other Chromium browsers should load it the same way
(`chrome://extensions`), but only Edge has been tried.

1. Unzip the package into a folder that stays: the browser loads the extension from there.
2. In Edge, open `edge://extensions` and turn on "Developer mode".
3. Press "Load unpacked" and choose the `browser-extension` folder inside Lumina's folder.
4. Start `lumina.exe`, then open (or reload) a YouTube video.
5. Press the "Lu" button on the video. Switch on "Đọc tiếng Việt" to hear it, and choose
   "Phụ đề" to see it: at the bottom, or flying across.

After updating Lumina, press "Reload" for the extension on `edge://extensions` and reload the
video's page. The two need not be of one version; the panel says when Lumina has to be updated.
If the package now lies in another folder, remove the extension and load it from there.

Licence: MIT ([LICENSE](LICENSE)); the models and other third-party files keep their own,
see [NOTICE.md](NOTICE.md).
