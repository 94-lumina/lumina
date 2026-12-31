Status: done 2027-01-01; both models in use by the app (release `models-v2`).

# Trained subtitle recognizer

`models/subtitle_rec_en.onnx` and `subtitle_rec_vi.onnx` are PP-OCRv5 mobile recognizers with
every weight trained further (their sources: [languages](languages.md)).
Inference runs on the CPU only. Training may use the graphics card (`--device cuda`).

## How it was made

The first training, of the English recognizer:

- 220,695 line images rendered by the generator, prepared exactly as at run time, single
  frames and averaged ones, plus scenery without text. 44,259 use the benchmark's look;
  the rest add about 40 open font families and training-only backgrounds (`--wide`), a
  quarter of them mostly two sentences on one line.
- PyTorch with the ONNX graph loaded through `onnx2torch` (PaddlePaddle on Windows CPU
  trained about 50 times slower). The weights are written back into the original graph.
- On a graphics card, batch 12: 2 epochs at Adam 1e-4 (161,385 lines), then 1
  epoch at 5e-5 from those weights with the two-sentence lines added; a few hours in all.
  Cosine decay, batch statistics frozen.

## Exact lines

| | shipped v5 en | previous trained | current |
|---|---|---|---|
| rendered, training fonts (2408) | 76.0% | 94.9% | 96.7% |
| rendered, 9 unseen fonts (1969) | 74.3% | 92.1% | 93.1% |
| two sentences, wrong mark between (864) | - | 189 | 18 |

Live reader, the same 600 fresh clips on 2 cores (seed 640118275):

| | previous trained | current |
|---|---|---|
| exact on screen / in record | 531 / 541 | 570 / 575 |
| texts never shown correctly (of 642) | 69 | 29 |
| delay median / max | about 1 / 3 s | about 1 / 3 s |

A first round without two-sentence lines read the mark between sentences worse than
before it (the generator had only commas inside a line) and was not used.

## Limits

- Rendered figures come from the generator it learned from; they overstate real footage.
  No accuracy on real game video has been measured.
- `training/data.py` can shrink a line to one pixel less than the reader does (2109 against
  2110 on one line), since the reader pads widths to multiples of 320. Seen 2026-12-29;
  the shipped model was trained so.

## Signs, dashes and Vietnamese

The first training had no `( )`, `$`, `&` and other signs, so the model unlearned them.
`--signs` puts them into the training sentences only (`training/signs.py`). Both dashes are
drawn and the label always has the short one, so the model writes only that. `--language vi`
writes Vietnamese with fonts that have every letter (`languages/vi.py`).

    python -m training.data train_env/signs_val 2410000000 600 --wide train_env/fonts --signs
    python -m training.data train_env/signs 2400000000 12000 --wide train_env/fonts --signs
    python -m training.data train_env/vi_val 2510000000 800 --wide train_env/fonts --language vi --signs
    python -m training.data train_env/vi 2500000000 30000 --wide train_env/fonts --language vi --signs
    python -m training.combine train_env/signs_all <earlier lines> train_env/signs
    python -m training.finetune train_env/signs_all train_env/full/val <out> --base train_env/base/en.onnx --rate 5e-5 --device cuda
    python -m training.finetune train_env/vi train_env/vi_val <out> --base train_env/base/vi.onnx --rate 5e-5 --epochs 2 --device cuda

`--base` names the ONNX model to train further. `train_env/base/` holds the two recognizers
of release `models-v1`, which the models of `models-v2` were trained from.
`python -m training.evaluate old.onnx new.onnx [--language vi]` counts exact lines on drawn
subtitles with brackets, signs and plain words. A validation set in fonts never trained on:
`python -m training.data train_env/unseen 3500000000 400 --unseen`.

Drawn lines read exactly (`training.evaluate`), before and after this training:

| | English | Vietnamese |
|---|---|---|
| with brackets (120) | 0 → 119 | 113 → 120 |
| with other signs (168) | 29 → 162 | 115 → 162 |
| plain words (500) | 493 → 493 | 443 → 475 |

Each language is measured on sentences of its own. The English "after" figures include the lone-`l` rule of [rust-ocr](rust-ocr.md).

## Fonts

The lines are drawn with Windows fonts (`FONT_FILES`, `BOLD_FILES`, `ITALIC_FILES` in
`bench/synth.py`) and, with `--wide`, with 88 files of open families from
[Google Fonts](https://github.com/google/fonts), kept in `train_env/fonts`. They are not in
the repository, as shipping them would mean shipping their licences; [fonts.sha256](../../training/fonts.sha256) names each file and its
checksum. To check a folder, from inside it: `sha256sum -c <path>/training/fonts.sha256`.

- Alegreya, Arimo, Barlow, Cardo, Cormorant Garamond, Crimson Text, DM Sans, EB Garamond,
  Exo 2, Fira Sans, Inter, Kanit, Lato, Libre Baskerville, Lora, Marcellus, Merriweather,
  Montserrat, Mulish, Noto Sans, Noto Serif, Nunito, Open Sans, Oswald, PT Sans, PT Serif,
  Playfair Display, Poppins, Quattrocento, Rajdhani, Raleway, Roboto, Source Sans 3,
  Source Serif 4, Spectral, Tinos, Ubuntu, Vollkorn, Work Sans.
- Kept for evaluation, never trained on: the Windows fonts Bahnschrift, Candara, Corbel,
  Consolas, Franklin Gothic, Lucida Console, Bookman Old Style, Century, Book Antiqua,
  Century Gothic, Perpetua, Comic Sans, Ebrima and Rockwell, as far as they are installed.

## Reproduce

Separate environment in `train_env/venv`: install `training/requirements.txt` (`paddle` is
not needed).

Lines are prepared and read by the Rust core (`bench/rust_core.py`, built by cargo), so
`.venv` must exist too: the OpenVINO libraries come from it. Without `--base`, training starts
from PaddleOCR's English recognizer in `rapidocr`'s models, which `rapidocr` fetches when first
asked for it (not tried in a new environment):

    python -c "from rapidocr import RapidOCR, LangRec, OCRVersion; RapidOCR(params={'Rec.lang_type': LangRec.EN, 'Rec.ocr_version': OCRVersion.PPOCRV5})"

    python -m training.data train_env/full/train 2000000000 9000
    python -m training.data train_env/full/val 3000000000 500
    python -m training.data train_env/wide 2200000000 24000 --wide train_env/fonts
    python -m training.data train_env/wide2 2300000000 12000 --wide train_env/fonts
    python -m training.finetune <train> train_env/full/val <out> --epochs 2 --device cuda

`<train>` is a folder whose `labels.tsv` lists lines of several folders by relative path.
To continue from earlier weights, start `<out>` with a `state.pt` holding them. Then:

    python -m training.evaluate <out>/recognizer.onnx --val train_env/full/val
    python -m pytest -q training

`finetune` saves as it goes and continues when run again. For the graphics card, install a CUDA
build of `torch` with `pip --target train_env/gpu_torch` (see `training/gpu.py`).
