use std::{fs, path::Path, time::Instant};

use lol_auto_queue::vision::{
    DetectionMethod, Detector, Frame, PixelFormat, RgbImage, Template, calibration_bounds,
    calibration_crop,
};
use serde::Deserialize;

const FACTORY: &[u8] = include_bytes!("../../assets/templates/accept_btn.png");
const CORRUPT: &[u8] = include_bytes!("../fixtures/vision/corrupt.png");
const BLANK: &[u8] = include_bytes!("../fixtures/vision/blank.png");

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum TemplateKind {
    Factory,
    Missing,
    Corrupt,
}

#[derive(Deserialize)]
struct Fixture {
    name: String,
    frame: Option<String>,
    template: TemplateKind,
    center: Option<[u32; 2]>,
    tolerance: Option<u32>,
    crop: Option<[u32; 4]>,
    python_score: Option<f32>,
}

fn load_fixtures() -> Vec<Fixture> {
    serde_json::from_str(include_str!("../fixtures/vision/cases.json")).unwrap()
}

impl Fixture {
    fn image(&self) -> RgbImage {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/vision")
            .join(format!("{}.png", self.frame.as_ref().unwrap_or(&self.name)));
        RgbImage::from_png(&fs::read(&path).unwrap()).unwrap()
    }

    fn detector(&self) -> Detector {
        let template = match self.template {
            TemplateKind::Factory => Some(Template::from_png(FACTORY).unwrap().unwrap()),
            TemplateKind::Missing => None,
            TemplateKind::Corrupt => {
                assert!(Template::from_png(CORRUPT).is_err());
                None
            }
        };
        Detector::new(template)
    }
}

#[test]
fn matches_synthetic_corpus_and_python_scores() {
    for fixture in load_fixtures() {
        let image = fixture.image();
        let frame = image.frame();
        let mut detector = fixture.detector();
        let detection = detector.detect(frame, 0.80);
        assert_eq!(
            detection.is_some(),
            fixture.center.is_some(),
            "{}",
            fixture.name
        );
        if let (Some(detection), Some(center)) = (detection, fixture.center) {
            let tolerance = fixture.tolerance.unwrap();
            assert!(
                detection.center[0].abs_diff(center[0]) <= tolerance
                    && detection.center[1].abs_diff(center[1]) <= tolerance,
                "{}: {:?} != {:?}",
                fixture.name,
                detection.center,
                center
            );
            assert_eq!(
                detection.method,
                match fixture.template {
                    TemplateKind::Factory => DetectionMethod::Template,
                    _ => DetectionMethod::Cyan,
                }
            );
            if let Some(expected) = fixture.crop {
                let bounds = calibration_bounds(frame, detection.center).unwrap();
                assert_eq!(
                    [bounds.left, bounds.top, bounds.right, bounds.bottom],
                    expected
                );
                let crop = calibration_crop(frame, detection.center).unwrap();
                assert_eq!(
                    crop.frame().dimensions(),
                    (bounds.right - bounds.left, bounds.bottom - bounds.top)
                );
            }
        }
        if let Some(python_score) = fixture.python_score {
            let score = detection
                .or_else(|| detector.best_template_match(frame))
                .and_then(|found| found.score)
                .unwrap();
            assert!(
                (score - python_score).abs() < 0.01,
                "{}: Rust {score}, Python {python_score}",
                fixture.name
            );
        }
    }
}

#[test]
fn flat_template_falls_back_but_valid_template_misses_do_not() {
    let image = load_fixtures()
        .iter()
        .find(|fixture| fixture.name == "cyan_with_template")
        .unwrap()
        .image();
    let flat_template = Template::from_png(BLANK).unwrap();
    assert!(flat_template.is_none());
    let mut detector = Detector::new(flat_template);
    assert!(detector.detect(image.frame(), 0.80).is_some());
    detector.set_template(Template::from_png(FACTORY).unwrap());
    assert!(detector.detect(image.frame(), 0.80).is_none());
    detector.set_template(None);
    assert!(detector.detect(image.frame(), 0.80).is_some());
    assert!(detector.detect(image.frame(), f32::NAN).is_none());
}

#[test]
fn calibration_handles_native_bgrx_and_validates_dimensions_and_center() {
    let pixels = [3, 2, 1, 255, 7, 6, 5, 255, 11, 10, 9, 0, 15, 14, 13, 0];
    assert!(Frame::new(2, 0, PixelFormat::Bgrx8, &pixels).is_err());
    assert!(Frame::new(3, 2, PixelFormat::Bgrx8, &pixels).is_err());
    let frame = Frame::new(2, 2, PixelFormat::Bgrx8, &pixels).unwrap();
    assert!(calibration_crop(frame, [2, 1]).is_none());
    let crop = calibration_crop(frame, [1, 1]).unwrap();
    assert_eq!(
        crop.frame().pixels(),
        &[1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15]
    );
}

#[test]
#[ignore = "release-mode measurement, run explicitly"]
fn detector_baseline() {
    for fixture in load_fixtures() {
        let image = fixture.image();
        let frame = image.frame();
        let mut detector = fixture.detector();
        let cold_start = Instant::now();
        let result = detector.detect(frame, 0.80);
        let cold = cold_start.elapsed().as_secs_f64() * 1000.0;
        let mut samples: Vec<_> = (0..5)
            .map(|_| {
                let start = Instant::now();
                std::hint::black_box(detector.detect(frame, 0.80));
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        samples.sort_by(f64::total_cmp);
        let best = if matches!(fixture.template, TemplateKind::Factory) {
            detector
                .best_template_match(frame)
                .and_then(|found| found.score)
        } else {
            None
        };
        println!(
            "{}: {:?}; score={best:?}; cold={cold:.2} ms; median={:.2} ms",
            fixture.name,
            result.map(|found| found.center),
            samples[2]
        );
    }
}
