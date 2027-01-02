# Third-party material

The code of this repository is under the MIT licence ([LICENSE](LICENSE)). The files below
come from others and keep their own terms.

## Models, Apache License 2.0

They are not in the repository but attached to its releases; `fetch_models.py` puts them
in `models/`. Licence text: [LICENSE-Apache-2.0.txt](LICENSE-Apache-2.0.txt).

| File | From | Changes made here |
|---|---|---|
| `ch_PP-OCRv5_det_mobile.onnx` | PP-OCRv5 mobile detector of [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR), ONNX file distributed by [RapidOCR](https://github.com/RapidAI/RapidOCR) | none |
| `subtitle_rec_en.onnx` | `en_PP-OCRv5_rec_mobile` of PaddleOCR, ONNX file distributed by RapidOCR | weights trained further on rendered game subtitles |
| `subtitle_rec_vi.onnx` | [dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588](https://huggingface.co/dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588), derived from PaddleOCR's `latin_PP-OCRv5_mobile_rec` | its character list written into the ONNX metadata; weights trained further on rendered subtitles |

## Voice

`rust/speech` holds a port of [ViVut](https://github.com/toantranct/vivut-tts) 1.0.1, Apache
License 2.0, with copies of its reading rules and, in `data/frontend.json`, tables exported from
it: see [its notice](rust/speech/NOTICE).

`fetch_models.py` puts these into `models/speech/`; the app fetches them at its first start.

| Files | From | Terms |
|---|---|---|
| `model.onnx`, `vocab.json`, four voices | the `vivut` 1.0.1 package on PyPI | Apache-2.0 |
| `sea_g2p.bin` | the [sea-g2p](https://github.com/pnnbao97/sea-g2p) 0.13.1 package, without its Thai and Indonesian tables | Apache-2.0; its English entries are the output of espeak-ng (GPL-3) |

The program also has [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.31.0 built in
(MIT, with the notices of what it is made of, which the package carries) and QuickJS-ng (MIT).

## Translation

`fetch_models.py` takes [lumina-en2vi](https://github.com/94-lumina/lumina-en2vi) 0.1.2, Apache
License 2.0, from its own releases into `models/translation/`; the app fetches it at its first
start, and the package carries its notice, which credits the training data. `rust/translate` is a port of the text handling of its
`standalone.py`.

## Word list

`rust/core/data/words.txt` is the ENABLE word list, in the public domain.

## Vendored code

`rust/vendor/iced_graphics` is part of [iced](https://github.com/iced-rs/iced), under the MIT
licence kept in that folder, with a fix of ours. Its `fonts/FiraSans-Regular.ttf` is under
the SIL Open Font License 1.1, see [OFL.txt](rust/vendor/iced_graphics/fonts/OFL.txt).
`rust/vendor/iced_tiny_skia` is the same project's renderer, under the same licence, changed to
paint only the repainted part of a picture and to fill shapes with sharp edges.
