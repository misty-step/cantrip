//! On-device schema-3 cleanup, with schema-2 retained for explicit evaluation.
mod archive;
mod guard;
mod model;
mod stage;
mod tagger;
mod v2;
pub(crate) use v2::eval as cleanup_eval;

#[cfg(test)]
pub(crate) use stage::Skip;
#[cfg(any(target_os = "macos", test))]
pub(crate) use stage::skipped_on_detect_language;
pub(crate) use stage::{Dictation, applies_to, prepare, reconcile, stage, will_punctuate};
#[cfg(test)]
pub(crate) use v2::stand_in as stand_in_v2;

/// Prepare the same pinned on-device editor used by the dictation worker.
/// No second model owner, and a forced-offline launch only checks local files.
pub(crate) fn prepare_backup() -> bool {
    #[cfg(test)]
    {
        false
    }
    #[cfg(not(test))]
    {
        #[cfg(target_os = "macos")]
        let artifact = &model::TAGGER_V3_MACOS;
        #[cfg(not(target_os = "macos"))]
        let artifact = &model::TAGGER_V3_ONNX;
        let Ok(root) = crate::transcription::models::models_dir() else {
            return false;
        };
        if !v2::is_installed(&root.join(artifact.root))
            && (crate::cantrip::offline::forced()
                || model::install_folder(artifact, &root, v2::is_installed, |partial| {
                    model::fetch(artifact, partial)
                })
                .is_err())
        {
            return false;
        }
        v2::warm();
        true
    }
}

pub(crate) fn backup(text: &str) -> Option<String> {
    let (cleaned, observation) = v2::clean(text, None, None, &[], &[]);
    observation
        .filter(|o| o.fallback.is_none())
        .map(|_| cleaned)
}
