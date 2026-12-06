//! Offline inference using a locally installed Parakeet model and sherpa-onnx runtime.

use cantrip_core::ports::{LocalAvailability, LocalRecognizer};
use std::path::Path;

#[derive(Default)]
pub struct NoLocalRecognizer;

impl LocalRecognizer for NoLocalRecognizer {
    fn model_name(&self) -> &'static str {
        "parakeet-tdt-0.6b-v3-int8"
    }
    fn preflight(&self) -> bool {
        super::super::parakeet::preflight()
    }
    fn availability(&self) -> LocalAvailability {
        if super::super::parakeet::command().is_some() {
            LocalAvailability::Ready
        } else {
            LocalAvailability::NoOnDeviceEnglish
        }
    }

    fn recognize_on_device(&self, wav: &Path) -> Result<String, String> {
        super::super::parakeet::recognize(wav).ok_or_else(|| "On-device engine unavailable".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_local_recognition_fails_closed() {
        let r = NoLocalRecognizer;
        assert_eq!(r.availability(), LocalAvailability::NoOnDeviceEnglish);
        assert!(r
            .recognize_on_device(Path::new("/nonexistent.wav"))
            .is_err());
    }
}
