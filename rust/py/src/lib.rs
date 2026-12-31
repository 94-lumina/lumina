//! The Python module `lumina_py`: the core for bench/ and training/.
//!
//! The loop asks Python for pictures, the time and to sleep, so that clips, clock and
//! grading stay in bench/.

use std::{cell::RefCell, path::PathBuf};

use lumina_core::{
    image::Bgr,
    ocr::{
        engine::{Models, OpenVino},
        reader::{Reader, STRETCHES},
        recognize, Quad,
    },
    reading::{
        runner::{run, Clock, Control, Event, FrameSource},
        tracker::Kind,
    },
    regions::{view, Region},
};
use pyo3::{
    exceptions::{PyRuntimeError, PyValueError},
    prelude::*,
    types::PyBytes,
};

/// The first exception of a callback; the loop stops and it is raised again.
#[derive(Default)]
struct Failure(RefCell<Option<PyErr>>);

impl Failure {
    fn keep<T>(&self, outcome: PyResult<T>) -> Option<T> {
        outcome
            .map_err(|error| {
                self.0.borrow_mut().get_or_insert(error);
            })
            .ok()
    }

    fn happened(&self) -> bool {
        self.0.borrow().is_some()
    }
}

/// A picture from the bytes of its BGR rows.
fn bgr(data: &[u8], width: usize, height: usize) -> PyResult<Bgr> {
    let wanted = width.checked_mul(height).and_then(|n| n.checked_mul(3));
    if wanted != Some(data.len()) {
        return Err(PyValueError::new_err(format!(
            "a {width}x{height} picture cannot have {} bytes",
            data.len()
        )));
    }
    Ok(Bgr {
        width,
        height,
        data: data.to_vec(),
    })
}

/// None, or (bytes of BGR rows, width, height).
fn picture(answer: Bound<'_, PyAny>) -> PyResult<Option<Bgr>> {
    let Some((data, width, height)) =
        answer.extract::<Option<(Bound<'_, PyBytes>, usize, usize)>>()?
    else {
        return Ok(None);
    };
    bgr(data.as_bytes(), width, height).map(Some)
}

fn said(error: lumina_core::Error) -> PyErr {
    PyRuntimeError::new_err(error.to_string())
}

/// (bytes, width, height) of a picture, for Python.
fn parts(py: Python<'_>, picture: Bgr) -> (Bound<'_, PyBytes>, usize, usize) {
    (
        PyBytes::new(py, &picture.data),
        picture.width,
        picture.height,
    )
}

/// The line as every recognizer gets it, before it is stretched.
#[pyfunction]
fn prepare_line<'py>(
    py: Python<'py>,
    data: &[u8],
    width: usize,
    height: usize,
) -> PyResult<(Bound<'py, PyBytes>, usize, usize)> {
    if width == 0 || height == 0 {
        return Err(PyValueError::new_err("a line needs pixels"));
    }
    Ok(parts(
        py,
        recognize::prepare_line(&bgr(data, width, height)?),
    ))
}

#[pyfunction]
fn stretch_line<'py>(
    py: Python<'py>,
    data: &[u8],
    width: usize,
    height: usize,
    stretch: f64,
) -> PyResult<(Bound<'py, PyBytes>, usize, usize)> {
    if width == 0 || height == 0 || stretch.is_nan() || stretch <= 0.0 {
        return Err(PyValueError::new_err("a line needs pixels and a stretch"));
    }
    Ok(parts(
        py,
        recognize::stretch_line(&bgr(data, width, height)?, stretch),
    ))
}

struct Source<'a, 'py> {
    frame: &'a Bound<'py, PyAny>,
    failure: &'a Failure,
}

impl FrameSource for Source<'_, '_> {
    fn frame(&mut self) -> Option<Bgr> {
        self.failure
            .keep(self.frame.call0().and_then(picture))
            .flatten()
    }
}

struct Timer<'a, 'py> {
    clock: &'a Bound<'py, PyAny>,
    sleep: &'a Bound<'py, PyAny>,
    failure: &'a Failure,
    last: f64,
}

impl Clock for Timer<'_, '_> {
    fn now(&mut self) -> f64 {
        let asked = self.clock.call0().and_then(|answer| answer.extract());
        self.last = self.failure.keep(asked).unwrap_or(self.last);
        self.last
    }

    fn sleep(&mut self, seconds: f64) {
        self.failure.keep(self.sleep.call1((seconds,)));
    }
}

/// The models, loaded once.
#[pyclass(name = "Reader", unsendable)]
struct PyReader(Reader<OpenVino>);

#[pymethods]
impl PyReader {
    /// Needs the OpenVINO libraries on PATH.
    #[new]
    fn new(detector: PathBuf, recognizer: PathBuf, threads: usize) -> PyResult<Self> {
        let models = Models {
            detector,
            recognizer,
        };
        Reader::load(&models, threads).map(Self).map_err(said)
    }

    /// The lines of a picture as (text, score). With `areas`, those of area `index`, as
    /// the reading loop cuts them.
    #[pyo3(signature = (data, width, height, areas=None, index=0))]
    fn read(
        &mut self,
        data: &[u8],
        width: usize,
        height: usize,
        areas: Option<Vec<Option<Region>>>,
        index: usize,
    ) -> PyResult<Vec<(String, f32)>> {
        let mut picture = bgr(data, width, height)?;
        let mut shared = None;
        if let Some(areas) = areas {
            let Some(view) = view(index, &areas, (width, height)) else {
                return Ok(Vec::new());
            };
            let [left, top, width, height] = view.rect;
            picture = picture.crop(left, top, width, height);
            shared = Some(view).filter(|view| view.shares());
        }
        let keeps = |quad: &Quad| shared.as_ref().is_some_and(|view| view.keeps(quad));
        let keep: Option<&dyn Fn(&Quad) -> bool> = match shared {
            Some(_) => Some(&keeps),
            None => None,
        };
        let lines = self.0.read(&picture, keep).map_err(said)?;
        Ok(lines
            .into_iter()
            .map(|line| (line.text, line.score))
            .collect())
    }

    /// (text, score) of a line as it is: neither prepared nor stretched.
    fn recognize(&mut self, data: &[u8], width: usize, height: usize) -> PyResult<(String, f32)> {
        if width == 0 || height == 0 {
            return Err(PyValueError::new_err("a line needs pixels"));
        }
        self.0.recognize(&bgr(data, width, height)?).map_err(said)
    }

    /// (text, score) of one cropped line.
    fn read_line(&mut self, data: &[u8], width: usize, height: usize) -> PyResult<(String, f32)> {
        let line = bgr(data, width, height)?;
        let (text, score, _) = self.0.read_line(&line, &STRETCHES).map_err(said)?;
        Ok((text, score))
    }

    /// Reads the whole picture until `duration` seconds have passed and
    /// calls report("new" or "done", text) about every subtitle.
    fn run(
        &mut self,
        frame: &Bound<'_, PyAny>,
        clock: &Bound<'_, PyAny>,
        sleep: &Bound<'_, PyAny>,
        fps: f64,
        duration: f64,
        report: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        if fps.is_nan() || fps <= 0.0 {
            return Err(PyValueError::new_err("fps must be above zero"));
        }
        let failure = Failure::default();
        let mut source = Source {
            frame,
            failure: &failure,
        };
        let mut timer = Timer {
            clock,
            sleep,
            failure: &failure,
            last: 0.0,
        };
        let outcome = run(
            &mut source,
            &mut self.0,
            &mut timer,
            fps,
            &mut |since| Control {
                running: !failure.happened() && since < duration,
                areas: vec![Some([0.0, 0.0, 1.0, 1.0])],
                once: None,
            },
            &mut |event| {
                if failure.happened() {
                    return;
                }
                let Event::Subtitle { kind, record, .. } = event else {
                    return;
                };
                let (kind, text) = match kind {
                    Kind::New => ("new", record.shown_text),
                    Kind::Done => ("done", record.final_text.unwrap_or_default()),
                };
                failure.keep(report.call1((kind, text)));
            },
        );
        if let Some(error) = failure.0.into_inner() {
            return Err(error);
        }
        outcome.map_err(|error| PyRuntimeError::new_err(error.to_string()))
    }
}

#[pymodule]
fn lumina_py(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("STRETCHES", (STRETCHES[0], STRETCHES[1]))?;
    module.add_function(wrap_pyfunction!(prepare_line, module)?)?;
    module.add_function(wrap_pyfunction!(stretch_line, module)?)?;
    module.add_class::<PyReader>()
}
