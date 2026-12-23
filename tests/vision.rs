use std::{fs, path::Path, time::Instant};

use lol_auto_queue::vision::{
    DetectionMethod, Detector, Frame, PixelFormat, RgbImage, Template, calibration_bounds,
    calibration_crop, detect_cyan,
};
use serde::Deserialize;

const FACTORY: &[u8] = include_bytes!("../assets/templates/accept_btn.png");
const FACTORY_EN: &[u8] = include_bytes!("../assets/templates/accept_btn_en.png");
const CORRUPT: &[u8] = include_bytes!("../fixtures/vision/corrupt.png");
const BLANK: &[u8] = include_bytes!("../fixtures/vision/blank.png");

#[test]
fn detection_recovers_after_releasing_workspace() {
    let image =
        RgbImage::from_png(include_bytes!("../fixtures/vision/real_calibration_es.png")).unwrap();
    let template = Template::from_png(FACTORY).unwrap().unwrap();
    let mut detector = Detector::new(Some(template));
    let before = detector.detect(image.frame(), 0.80).unwrap();
    detector.release_workspace();
    let after = detector.detect(image.frame(), 0.80).unwrap();
    assert_eq!(before.center, after.center);
    assert_eq!(before.score, after.score);
}

#[test]
fn calibrates_spanish_and_synthetic_english_prompts() {
    for png in [
        include_bytes!("../fixtures/vision/real_calibration_es.png").as_slice(),
        include_bytes!("../fixtures/vision/synthetic_calibration_en.png").as_slice(),
    ] {
        let image = RgbImage::from_png(png).unwrap();
        let found = detect_cyan(image.frame()).expect("accept button should be detected");
        assert!(found.center[0].abs_diff(330) <= 20, "{found:?}");
        assert!(found.center[1].abs_diff(598) <= 20, "{found:?}");
        let crop = calibration_crop(image.frame(), found.center).unwrap();
        let (width, height) = crop.frame().dimensions();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_raw(width, height, crop.frame().pixels().to_vec())
            .unwrap()
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let template = Template::from_png(png.get_ref()).unwrap();
        let detection = Detector::new(template).detect(image.frame(), 0.80).unwrap();
        assert!(detection.center[0].abs_diff(330) <= 20, "{detection:?}");
        assert!(detection.center[1].abs_diff(598) <= 20, "{detection:?}");
        let mut factory = Template::from_png(FACTORY).unwrap().unwrap();
        factory.add_alternative(Template::from_png(FACTORY_EN).unwrap().unwrap());
        let found = Detector::new(Some(factory))
            .detect(image.frame(), 0.80)
            .unwrap();
        assert!(found.center[0].abs_diff(330) <= 20, "{found:?}");
        assert!(found.center[1].abs_diff(598) <= 20, "{found:?}");
    }
}

#[test]
fn bilingual_factory_templates_do_not_detect_negative_fixtures() {
    for fixture in load_fixtures().into_iter().filter(|fixture| {
        matches!(fixture.template, TemplateKind::Factory) && fixture.center.is_none()
    }) {
        let mut factory = Template::from_png(FACTORY).unwrap().unwrap();
        factory.add_alternative(Template::from_png(FACTORY_EN).unwrap().unwrap());
        assert!(
            Detector::new(Some(factory))
                .detect(fixture.image().frame(), 0.80)
                .is_none(),
            "{}",
            fixture.name
        );
    }
}

#[test]
fn english_template_matches_the_synthetic_english_prompt_by_itself() {
    let image = RgbImage::from_png(include_bytes!(
        "../fixtures/vision/synthetic_calibration_en.png"
    ))
    .unwrap();
    let template = Template::from_png(FACTORY_EN).unwrap().unwrap();
    let found = Detector::new(Some(template))
        .detect(image.frame(), 0.80)
        .unwrap();
    assert!(found.center[0].abs_diff(330) <= 20, "{found:?}");
    assert!(found.center[1].abs_diff(598) <= 20, "{found:?}");
}

#[test]
fn bilingual_templates_do_not_match_the_real_prompt_without_its_accept_button() {
    let image =
        RgbImage::from_png(include_bytes!("../fixtures/vision/real_calibration_es.png")).unwrap();
    let frame = image.frame();
    let (width, height) = frame.dimensions();
    let mut pixels = image::RgbImage::from_raw(width, height, frame.pixels().to_vec()).unwrap();
    for y in 550..650 {
        for x in 190..470 {
            pixels.put_pixel(x, y, image::Rgb([16, 20, 25]));
        }
    }
    let mut templates = Template::from_png(FACTORY).unwrap().unwrap();
    templates.add_alternative(Template::from_png(FACTORY_EN).unwrap().unwrap());
    let mut detector = Detector::new(Some(templates));
    let negative = Frame::new(width, height, PixelFormat::Rgb8, pixels.as_raw()).unwrap();
    let best = detector.best_template_match(negative);
    println!("best score without accept button: {best:?}");
    assert!(
        best.is_none_or(|found| found.score.unwrap() < 0.50),
        "{best:?}"
    );
    assert!(detector.detect(negative, 0.50).is_none());
    assert!(detector.detect(negative, 0.80).is_none());
}

#[test]
#[ignore = "release-mode bilingual detector measurement"]
fn bilingual_detector_baseline() {
    let image = load_fixtures()
        .into_iter()
        .find(|case| case.name == "scale_118_edge")
        .unwrap()
        .image();
    let mut template = Template::from_png(FACTORY).unwrap().unwrap();
    template.add_alternative(Template::from_png(FACTORY_EN).unwrap().unwrap());
    let mut detector = Detector::new(Some(template));
    let started = Instant::now();
    assert!(detector.detect(image.frame(), 0.80).is_some());
    println!("cold: {:.2} ms", started.elapsed().as_secs_f64() * 1000.0);
    let mut samples = Vec::new();
    for _ in 0..5 {
        let started = Instant::now();
        assert!(detector.detect(image.frame(), 0.80).is_some());
        samples.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    samples.sort_by(f64::total_cmp);
    println!("median: {:.2} ms", samples[2]);
}

#[cfg(windows)]
#[test]
#[ignore = "release-mode calibrated detector timing and memory"]
fn calibrated_detector_baseline() {
    use windows::Win32::System::Threading::GetCurrentProcess;

    #[repr(C)]
    struct MemoryCounters {
        size: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        peak_paged_pool: usize,
        paged_pool: usize,
        peak_nonpaged_pool: usize,
        nonpaged_pool: usize,
        pagefile: usize,
        peak_pagefile: usize,
        private_usage: usize,
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            handle: *mut std::ffi::c_void,
            counters: *mut MemoryCounters,
            size: u32,
        ) -> i32;
    }

    let image = load_fixtures()
        .into_iter()
        .find(|case| case.name == "scale_118_edge")
        .unwrap()
        .image();
    let source = image.frame();
    let (source_width, source_height) = source.dimensions();
    let source =
        image::RgbImage::from_raw(source_width, source_height, source.pixels().to_vec()).unwrap();
    let calibration =
        RgbImage::from_png(include_bytes!("../fixtures/vision/real_calibration_es.png")).unwrap();
    let found = detect_cyan(calibration.frame()).unwrap();
    let crop = calibration_crop(calibration.frame(), found.center).unwrap();
    let (width, height) = crop.frame().dimensions();
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_raw(width, height, crop.frame().pixels().to_vec())
        .unwrap()
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();

    for (width, height) in [(1920, 1080), (3840, 2160)] {
        let mut pixels = image::RgbImage::from_pixel(width, height, image::Rgb([20, 22, 25]));
        image::imageops::replace(&mut pixels, &source, 0, 0);
        let frame = Frame::new(width, height, PixelFormat::Rgb8, pixels.as_raw()).unwrap();
        let mut template = Template::from_png(encoded.get_ref()).unwrap().unwrap();
        template.add_alternative(Template::from_png(FACTORY).unwrap().unwrap());
        template.add_alternative(Template::from_png(FACTORY_EN).unwrap().unwrap());
        let mut detector = Detector::new(Some(template));
        let started = Instant::now();
        assert!(detector.detect(frame, 0.80).is_some());
        let cold = started.elapsed().as_secs_f64() * 1000.0;
        let mut samples = Vec::new();
        for _ in 0..5 {
            let started = Instant::now();
            assert!(detector.detect(frame, 0.80).is_some());
            samples.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        samples.sort_by(f64::total_cmp);
        let mut memory = MemoryCounters {
            size: size_of::<MemoryCounters>() as u32,
            page_faults: 0,
            peak_working_set: 0,
            working_set: 0,
            peak_paged_pool: 0,
            paged_pool: 0,
            peak_nonpaged_pool: 0,
            nonpaged_pool: 0,
            pagefile: 0,
            peak_pagefile: 0,
            private_usage: 0,
        };
        // SAFETY: The pseudo handle belongs to this process; memory points to
        // writable storage of exactly the size passed to the Windows API.
        let size = memory.size;
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess().0, &mut memory, size) };
        assert_ne!(ok, 0);
        println!(
            "{width}x{height}: cold={cold:.2} ms; median={:.2} ms; working={:.1} MiB; private={:.1} MiB",
            samples[2],
            memory.working_set as f64 / 1_048_576.0,
            memory.private_usage as f64 / 1_048_576.0
        );
    }
}

#[cfg(windows)]
#[test]
#[ignore = "controlled CPU measurement; no capture or input"]
fn synthetic_search_cpu() {
    use std::{thread, time::Duration};
    use windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };

    fn process_cpu() -> Duration {
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: The pseudo handle is this process; all four outputs are valid.
        unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        }
        .unwrap();
        let ticks =
            |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }

    let negative = RgbImage::from_png(include_bytes!("../fixtures/vision/negative.png")).unwrap();
    let source = negative.frame();
    let tiled = image::RgbImage::from_fn(1280, 720, |x, y| {
        let offset = ((y % 480) * 640 + x % 640) as usize * 3;
        image::Rgb(source.pixels()[offset..offset + 3].try_into().unwrap())
    });
    let frame = Frame::new(1280, 720, PixelFormat::Rgb8, tiled.as_raw()).unwrap();
    let calibration =
        RgbImage::from_png(include_bytes!("../fixtures/vision/real_calibration_es.png")).unwrap();
    let center = detect_cyan(calibration.frame()).unwrap().center;
    let crop = calibration_crop(calibration.frame(), center).unwrap();
    let (width, height) = crop.frame().dimensions();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_raw(width, height, crop.frame().pixels().to_vec())
        .unwrap()
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();

    for calibrated in [false, true] {
        let mut template = if calibrated {
            Template::from_png(png.get_ref()).unwrap().unwrap()
        } else {
            Template::from_png(FACTORY).unwrap().unwrap()
        };
        if calibrated {
            template.add_alternative(Template::from_png(FACTORY).unwrap().unwrap());
        }
        template.add_alternative(Template::from_png(FACTORY_EN).unwrap().unwrap());
        let mut detector = Detector::new(Some(template));
        assert!(detector.detect(frame, 0.80).is_none());
        let mut samples = Vec::new();
        for run in 1..=3 {
            let start = Instant::now();
            let cpu_start = process_cpu();
            let mut count = 0;
            while start.elapsed() < Duration::from_secs(10) {
                assert!(detector.detect(frame, 0.80).is_none());
                count += 1;
                thread::sleep(Duration::from_millis(500));
            }
            let elapsed = start.elapsed();
            let cpu = process_cpu().saturating_sub(cpu_start).as_secs_f64() * 100.0
                / elapsed.as_secs_f64();
            println!(
                "calibrated={calibrated} run={run}: scans={count}; elapsed={:.3}s; cpu={cpu:.3}%",
                elapsed.as_secs_f64()
            );
            samples.push(cpu);
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "calibrated={calibrated} median CPU: {:.3}% of one core",
            samples[1]
        );
    }
}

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
