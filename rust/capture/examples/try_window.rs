//! Tries the capture and the reader on a real window:
//!
//!     cargo run --release -p lumina-capture --example try_window            (lists windows)
//!     cargo run --release -p lumina-capture --example try_window -- NAME [SECONDS]
//!
//! NAME is part of a title or program name. It reads the default area (the bottom of the
//! window), prints each subtitle, saves what it saw last as try_window.png and reports the
//! processor time used.

use std::{error::Error, fs::File, io::BufWriter, path::PathBuf, time::Instant};

use lumina_capture::{list, Capture};
use lumina_core::{
    image::Bgr,
    ocr::{
        engine::{Models, OpenVino},
        reader::Reader,
    },
    reading::{
        runner::{run, Clock, Control, Event, FrameSource},
        tracker::Kind,
    },
};
use windows::Win32::{
    Foundation::FILETIME,
    System::Threading::{GetCurrentProcess, GetProcessTimes},
};

/// The default area.
const AREA: [f64; 4] = [0.10, 0.855, 0.80, 0.075];
const SECONDS: f64 = 60.0;

struct Real(Instant);

impl Clock for Real {
    fn now(&mut self) -> f64 {
        self.0.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
    }
}

/// Keeps the last picture, to be saved.
struct Keeping {
    capture: Capture,
    last: Option<Bgr>,
    seen: usize,
}

impl FrameSource for Keeping {
    fn frame(&mut self) -> Option<Bgr> {
        let frame = self.capture.frame();
        if let Some(frame) = &frame {
            self.seen += 1;
            self.last = Some(frame.clone());
        }
        frame
    }
}

/// Processor seconds this process has used.
fn processor_seconds() -> f64 {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the pseudo handle of this process is always valid and the four places live
    // through the call.
    let asked = unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) };
    if asked.is_err() {
        return 0.0;
    }
    // In units of 100 ns.
    let seconds =
        |t: FILETIME| ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64;
    (seconds(times[2]) + seconds(times[3])) / 1e7
}

fn save(picture: &Bgr, path: &str) -> Result<(), Box<dyn Error>> {
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(path)?),
        picture.width as u32,
        picture.height as u32,
    );
    encoder.set_color(png::ColorType::Rgb);
    let rgb: Vec<u8> = picture
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    encoder.write_header()?.write_image_data(&rgb)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let windows = list()?;
    let Some(name) = arguments.next() else {
        for window in &windows {
            println!("{:30} {}", window.program, window.title);
        }
        return Ok(());
    };
    let seconds = match arguments.next() {
        Some(text) => text.parse()?,
        None => SECONDS,
    };
    let name = name.to_lowercase();
    let window = windows
        .iter()
        .find(|w| {
            w.title.to_lowercase().contains(&name) || w.program.to_lowercase().contains(&name)
        })
        .ok_or("no window of that name; run without a name to list them")?;
    println!("reading \"{}\" ({})", window.title, window.program);

    // The reader needs OpenVINO's libraries and the models of the repository.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packages = root.join(".venv/Lib/site-packages");
    let mut search = vec![packages.join("openvino/libs")];
    search.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::set_var("PATH", std::env::join_paths(search)?);
    std::env::set_var("OPENVINO_TELEMETRY_OPTOUT", "1");
    let models = Models {
        detector: root.join("models/ch_PP-OCRv5_det_mobile.onnx"),
        recognizer: root.join("models/subtitle_rec_en.onnx"),
    };
    let mut reader = Reader::<OpenVino>::load(&models, 1)?;

    let capture = Capture::start(window.id)?;
    capture.viewer().set_wanted(Some(vec![Some(AREA)]));
    let mut source = Keeping {
        capture,
        last: None,
        seen: 0,
    };
    let (started, used) = (Instant::now(), processor_seconds());
    run(
        &mut source,
        &mut reader,
        &mut Real(started),
        8.0,
        &mut |since| Control {
            running: since < seconds,
            areas: vec![Some(AREA)],
            once: None,
        },
        &mut |event| {
            let Event::Subtitle { kind, record, .. } = event else {
                return;
            };
            if kind == Kind::New {
                println!(
                    "[{:6.1}s] {}  (settled in {:.2} s)",
                    record.position(),
                    record.shown_text,
                    record.first_read_seconds() + record.confirm_seconds()
                );
            }
        },
    )?;
    let busy = (processor_seconds() - used) / started.elapsed().as_secs_f64();
    println!(
        "{} pictures, {busy:.2} cores busy (capture included)",
        source.seen
    );
    if let Some(last) = &source.last {
        save(last, "try_window.png")?;
        println!(
            "last picture ({}x{}) saved as try_window.png; only the read area is filled",
            last.width, last.height
        );
    }
    Ok(())
}
