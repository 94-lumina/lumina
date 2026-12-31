//! Loading pictures, shared by the tests that need the models.

// Each test program uses only some of these.
#![allow(dead_code)]

use std::{fs, path::PathBuf};

use lumina_core::image::Bgr;

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn picture(path: PathBuf) -> Bgr {
    let mut decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(path).unwrap()));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut source = decoder.read_info().unwrap();
    let mut buffer = vec![0; source.output_buffer_size().unwrap()];
    let info = source.next_frame(&mut buffer).unwrap();
    let channels = info.color_type.samples();
    let data = buffer[..info.buffer_size()]
        .chunks_exact(channels)
        .flat_map(|p| {
            if channels < 3 {
                [p[0]; 3]
            } else {
                [p[2], p[1], p[0]]
            }
        })
        .collect();
    Bgr {
        width: info.width as usize,
        height: info.height as usize,
        data,
    }
}
