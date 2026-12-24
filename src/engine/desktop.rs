use crate::{
    data::{StagedTemplate, Store},
    platform::windows::{ClickOutcome, Desktop, WindowSnapshot, emergency_stop_requested},
    vision::{Detector, RgbImage, Template, calibration_crop, detect_cyan},
};

use super::{Backend, CalibrationFailure, Click, Observation};

const FACTORY_SPANISH: &[u8] = include_bytes!("../../assets/templates/accept_btn.png");
const FACTORY_ENGLISH: &[u8] = include_bytes!("../../assets/templates/accept_btn_en.png");

fn add_factory_appearances(
    mut template: Template,
    include_spanish: bool,
) -> Result<Template, String> {
    for png in [
        include_spanish.then_some(FACTORY_SPANISH),
        Some(FACTORY_ENGLISH),
    ]
    .into_iter()
    .flatten()
    {
        let alternative = Template::from_png(png)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "A bundled match template is unusable.".to_owned())?;
        template.add_alternative(alternative);
    }
    Ok(template)
}

pub(super) struct WindowsBackend {
    desktop: Desktop,
    store: Store,
    detector: Detector,
}

pub(super) struct PreparedCalibration {
    file: StagedTemplate,
    template: Template,
}

impl WindowsBackend {
    pub(super) fn new(store: Store) -> (Self, Option<String>) {
        let template = store
            .template_png()
            .map_err(|error| error.to_string())
            .and_then(|png| {
                let is_override = matches!(png, std::borrow::Cow::Owned(_));
                Template::from_png(&png)
                    .map_err(|error| error.to_string())?
                    .map(|template| add_factory_appearances(template, is_override))
                    .transpose()
            });
        let (template, diagnostic) = match template {
            Ok(Some(template)) => (Some(template), None),
            Ok(None) => (None, Some("The match template is unusable.".into())),
            Err(error) => (
                None,
                Some(format!("Cannot load the match template: {error}")),
            ),
        };
        (
            Self {
                desktop: Desktop::default(),
                store,
                detector: Detector::new(template),
            },
            diagnostic,
        )
    }

    fn prepare_crop(&self, image: RgbImage) -> Result<PreparedCalibration, String> {
        let png = image.to_png().map_err(|error| error.to_string())?;
        let template = Template::from_png(&png)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "The calibration crop is not a usable template.".to_owned())?;
        let template = add_factory_appearances(template, true)?;
        let file = self
            .store
            .stage_template_png(&png)
            .map_err(|error| error.to_string())?;
        Ok(PreparedCalibration { file, template })
    }
}

impl Backend for WindowsBackend {
    type Target = WindowSnapshot;
    type Calibration = PreparedCalibration;

    fn emergency_stop(&self) -> Result<bool, String> {
        emergency_stop_requested().map_err(|error| error.to_string())
    }

    fn client_present(&self) -> Result<bool, String> {
        self.desktop
            .client_present()
            .map_err(|error| error.to_string())
    }

    fn observe(&mut self, threshold: f32) -> Result<Observation<Self::Target>, String> {
        let capture = self
            .desktop
            .capture_client()
            .map_err(|error| error.to_string())?;
        let Some(capture) = capture else {
            return Ok(Observation::Unavailable);
        };
        let Some(detection) = self.detector.detect(capture.frame, threshold) else {
            return Ok(Observation::Clear);
        };
        Ok(Observation::Prompt {
            target: capture.window,
            center: detection.center,
        })
    }

    fn same_target(&self, old: Self::Target, new: Self::Target) -> bool {
        old.same_target(new)
    }

    fn click(&mut self, target: Self::Target, center: [u32; 2]) -> Result<Click, String> {
        match self.desktop.click(target, center) {
            Ok(ClickOutcome::Sent) => Ok(Click::Sent),
            Ok(ClickOutcome::Unavailable) => Ok(Click::Skipped),
            Ok(ClickOutcome::EmergencyStop) => Ok(Click::EmergencyStop),
            Err(error) => Err(error.to_string()),
        }
    }

    fn prepare_calibration(&mut self) -> Result<Self::Calibration, CalibrationFailure> {
        let capture = self
            .desktop
            .capture_client()
            .map_err(|error| CalibrationFailure::Capture(error.to_string()))?
            .ok_or(CalibrationFailure::ClientUnavailable)?;
        let detection = detect_cyan(capture.frame).ok_or(CalibrationFailure::ButtonNotFound)?;
        let crop = calibration_crop(capture.frame, detection.center)
            .ok_or(CalibrationFailure::ButtonNotFound)?;
        self.prepare_crop(crop)
            .map_err(CalibrationFailure::Template)
    }

    fn publish_calibration(
        &mut self,
        PreparedCalibration { file, template }: Self::Calibration,
    ) -> Result<(), String> {
        file.publish().map_err(|error| error.to_string())?;
        self.detector.set_template(Some(template));
        Ok(())
    }

    fn release_resources(&mut self) {
        self.detector.release_workspace();
        self.desktop = Desktop::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_valid_calibration_and_preserves_it_on_invalid_replacement() {
        let profile = tempfile::tempdir().unwrap();
        let store = Store::new(profile.path().to_path_buf(), Vec::new()).unwrap();
        let (mut backend, diagnostic) = WindowsBackend::new(store);
        assert!(diagnostic.is_none());

        let fixture = include_bytes!("../../fixtures/vision/calibration_edge.png");
        let frame = RgbImage::from_png(fixture).unwrap();
        let detection = detect_cyan(frame.frame()).unwrap();
        let crop = calibration_crop(frame.frame(), detection.center).unwrap();
        let expected = crop.to_png().unwrap();
        let original = backend.store.template_png().unwrap().into_owned();
        let abandoned = backend.prepare_crop(crop.clone()).unwrap();
        drop(abandoned);
        assert_eq!(backend.store.template_png().unwrap().as_ref(), original);
        let prepared = backend.prepare_crop(crop.clone()).unwrap();
        backend.publish_calibration(prepared).unwrap();
        assert_eq!(backend.store.template_png().unwrap().as_ref(), expected);
        assert!(backend.detector.best_template_match(crop.frame()).is_some());

        let blank = RgbImage::from_png(include_bytes!("../../fixtures/vision/blank.png")).unwrap();
        assert!(backend.prepare_crop(blank).is_err());
        assert_eq!(backend.store.template_png().unwrap().as_ref(), expected);
        assert!(backend.detector.best_template_match(crop.frame()).is_some());
    }
}
