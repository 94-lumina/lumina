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

## Word list

`rust/core/data/words.txt` is the ENABLE word list, in the public domain.

## Vendored code

`rust/vendor/iced_graphics` is part of [iced](https://github.com/iced-rs/iced), under the MIT
licence kept in that folder, with a fix of ours. Its `fonts/FiraSans-Regular.ttf` is under
the SIL Open Font License 1.1, see [OFL.txt](rust/vendor/iced_graphics/fonts/OFL.txt).
