"""A PP-OCR recognizer (by default the shipped English one) as a PyTorch module: load, read, export."""
from pathlib import Path

import numpy as np
import onnx
import rapidocr
import torch
from onnx import numpy_helper
from onnx2torch import convert

SHIPPED = Path(rapidocr.__file__).parent / "models" / "en_PP-OCRv5_rec_mobile.onnx"
# Width the recognizer pads shorter lines to (rapidocr's rec_image_shape).
MIN_WIDTH = 320


def characters(base=SHIPPED):
    """Output classes in order: the CTC blank, the dictionary, then the space."""
    properties = {p.key: p.value for p in onnx.load(base).metadata_props}
    return ["", *properties["character"].splitlines(), " "]


def open_base(base):
    """The ONNX model with its weights as initializers.

    Some exporters store them as Constant nodes, which the converter cannot use.
    """
    opened = onnx.load(base)
    constants = [node for node in opened.graph.node if node.op_type == "Constant"]
    for node in constants:
        value = onnx.TensorProto()
        value.CopyFrom(node.attribute[0].t)
        value.name = node.output[0]
        opened.graph.initializer.append(value)
        opened.graph.node.remove(node)
    return opened


def load(checkpoint=None, base=SHIPPED):
    """The base recognizer (the shipped English one unless told otherwise) with every weight trainable.

    The converter keeps most weights as constant buffers; they are turned into parameters,
    and remembered by the name they have in the ONNX file.
    """
    shipped = open_base(base)
    recognizer = convert(shipped)
    names = {}
    for initializer in shipped.graph.initializer:
        value = numpy_helper.to_array(initializer)
        names[value.shape, value.tobytes()] = initializer.name
    weights = [*recognizer.named_parameters(), *recognizer.named_buffers()]
    recognizer.onnx_names = {}
    for name, value in weights:
        statistics = name.endswith(("running_mean", "running_var", "num_batches_tracked"))
        if statistics or not value.is_floating_point() or value.numel() < 16:
            continue
        key = tuple(value.shape), value.detach().numpy().tobytes()
        recognizer.onnx_names[name] = names[key]
        owner, _, attribute = name.rpartition(".")
        module = recognizer.get_submodule(owner)
        if attribute in module._buffers:
            del module._buffers[attribute]
            module.register_parameter(attribute, torch.nn.Parameter(value.clone()))
    if checkpoint:
        recognizer.load_state_dict(torch.load(checkpoint, weights_only=True))
    return recognizer


def to_batch(images):
    """48 px high BGR lines to one normalised tensor, padded with zeros on the right."""
    width = max(MIN_WIDTH, max(image.shape[1] for image in images))
    batch = np.zeros((len(images), 3, 48, width), np.float32)
    for index, image in enumerate(images):
        batch[index, :, :, : image.shape[1]] = image.transpose(2, 0, 1) / 127.5 - 1
    return torch.from_numpy(batch)


def decode(probabilities, table):
    """Greedy CTC decoding of one (steps, classes) output."""
    best = probabilities.argmax(-1).tolist()
    return "".join(
        table[index] for position, index in enumerate(best)
        if index and (position == 0 or index != best[position - 1])
    )


def read(recognizer, image, table=None):
    batch = to_batch([image])
    # The app pads a line to a multiple of 320, and the padding can change what is read.
    short = -batch.shape[3] % MIN_WIDTH
    with torch.no_grad():
        return decode(recognizer(torch.nn.functional.pad(batch, (0, short)))[0], table or characters())


def export(recognizer, path, base=SHIPPED):
    """Write the base ONNX file with the trained weights in place of its own.

    The graph stays as it was, so it accepts any line width, like the shipped model.
    """
    written = open_base(base)
    weights = recognizer.state_dict()
    trained = {onnx_name: weights[name] for name, onnx_name in recognizer.onnx_names.items()}
    for initializer in written.graph.initializer:
        if initializer.name in trained:
            value = trained[initializer.name].detach().cpu().numpy()
            initializer.CopyFrom(numpy_helper.from_array(value, initializer.name))
    onnx.save(written, path)
