//! Queue a finished take for ordered delivery. A file never enters a recognizer.
use super::*;

// A quiet non-speech sound is still part of a file. Only a dead input
// should cause the listener to discard and try to reopen the device.
fn silent(clip: &crate::dictation::DictationClip, flavour: DictationFlavour) -> bool {
    if flavour == DictationFlavour::Audio {
        clip.is_digital_silence()
    } else {
        clip.is_near_silent()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn submit_capture(
    capture: &mut DictationCapture,
    ended_at: CaptureInstant,
    tail: Duration,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    events: &mut EventLog,
    pending: &mut usize,
    print: Option<PrintReply>,
    flavour: DictationFlavour,
    audio_target: Option<crate::paste::AudioTarget>,
    by_shortcut: bool,
    typing: &mut Option<CaptureTyping>,
    context: crate::linux::context::PendingContext,
    stop_phrase: Option<String>,
) -> Result<bool> {
    // A discarded capture drops this guard without starting or ending a
    // session; a transcribed one moves it into the job.
    let typing = typing.take();
    let no_speech = |print: Option<PrintReply>| {
        if let Some(print) = print {
            print.send(PrintedTranscript::NoSpeech);
        }
    };
    match capture.finish_with_tail(ended_at, tail) {
        Finish::Discard => {
            // A short tap or chord withdraws the start tone of its press.
            feedback::retract_start();
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(clip) if silent(&clip, flavour) => {
            let silent = clip.is_digital_silence();
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?;
            return Ok(silent);
        }
        Finish::Transcribe(mut clip) => {
            let job = if flavour == DictationFlavour::Audio {
                if let Some(reply) = print {
                    reply.send(PrintedTranscript::Failed(
                        "Audio files cannot be printed as text".into(),
                    ));
                    fail(events, "Audio files cannot be printed as text")?;
                    return Ok(false);
                }
                OutputJob::Audio(crate::cantrip::audio_file::AudioJob::from_clip(
                    clip,
                    audio_target,
                ))
            } else {
                let audio_ms = clip.duration_ms();
                let mut stream = clip.take_stream();
                let pause_chunks = clip.take_pause_chunks();
                let archived = clip.archive.take().map(crate::history::Recording::Archived);
                // Saved audio stays as captured; recognition hears it lifted.
                let recording =
                    archived.or_else(|| crate::history::Recording::keep(clip.captured()));
                let samples = clip.into_transcription_samples();
                let language = engine
                    .held_selection()
                    .unwrap_or_else(|| crate::app_settings::transcription_selection().1)
                    .language;
                if let Some(stream) = &mut stream {
                    stream.set_punctuates_downstream(crate::dictation::cleanup::will_punctuate(
                        !flavour.raw(),
                        &language,
                    ));
                }
                OutputJob::Dictation(Box::new(Job {
                    transcript: crate::cantrip::checkpoints::with_dir(
                        crate::history::Recording::dir(&recording),
                        || engine.finish(stream, pause_chunks, samples),
                    )?,
                    context,
                    audio_ms,
                    language,
                    recording,
                    print,
                    flavour,
                    typing: typing.map(|CaptureTyping { session, .. }| session),
                    by_shortcut,
                    stop_phrase,
                }))
            };
            match jobs.try_send(job) {
                Ok(()) => {
                    *pending += 1;
                    events.dictation(DictationPhase::Transcribing, "")?;
                }
                Err(TrySendError::Full(_)) => {
                    // The dropped job's session guard cancels its preedit.
                    fail(events, "dictation queue is full")?;
                }
                Err(TrySendError::Disconnected(_)) => {
                    return Err(eyre!("dictation worker is unavailable"));
                }
            }
        }
    }
    Ok(false)
}
