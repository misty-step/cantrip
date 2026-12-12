//! Finishing a Windows capture: the clip goes to the dictation worker as the
//! job its output stage reads.

use super::*;

/// What a finished capture became.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Submitted {
    /// The clip went to the dictation worker.
    pub job: bool,
    /// The clip was discarded and every sample was exactly zero: the stream
    /// runs but delivers digital silence (#3228).
    pub digital_silence: bool,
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
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    context: crate::windows::context::PendingContext,
    stop_phrase: Option<String>,
    return_to: Option<crate::windows::paste::CaptureWindow>,
    audio_target: Option<crate::paste::AudioTarget>,
) -> Result<Submitted> {
    let mut submitted = Submitted::default();
    let no_speech = |print: Option<PrintReply>| {
        if let Some(print) = print {
            print.send(PrintedTranscript::NoSpeech);
        }
    };
    match capture.finish_with_tail(ended_at, tail) {
        Finish::Discard => {
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(clip) if silent(&clip, flavour) => {
            submitted.digital_silence = clip.is_digital_silence();
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(clip) => {
            if flavour == DictationFlavour::Audio
                && let Some(reply) = print
            {
                reply.send(PrintedTranscript::Failed(
                    "Audio files cannot be printed as text".into(),
                ));
                fail(events, "Audio files cannot be printed as text")?;
                return Ok(submitted);
            }
            let job = ClipJob {
                audio_target,
                print,
                flavour,
                by_shortcut,
                context,
                stop_phrase,
                return_to,
                salvaged: false,
            };
            match queue_clip(clip, job, engine, jobs, pending)? {
                Queued::Job => {
                    submitted.job = true;
                    events.dictation(DictationPhase::Transcribing, "")?;
                }
                Queued::Full => fail(events, "dictation queue is full")?,
            }
        }
    }
    Ok(submitted)
}

// Preserve quiet non-speech in file mode. A dead input still needs recovery.
fn silent(clip: &crate::dictation::DictationClip, flavour: DictationFlavour) -> bool {
    if flavour == DictationFlavour::Audio {
        clip.is_digital_silence()
    } else {
        clip.is_near_silent()
    }
}

/// What a recording whose microphone stopped mid-dictation became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Salvaged {
    /// The audio before the loss went to the dictation worker.
    Job,
    /// Nothing worth transcribing: too short or near-silent.
    Nothing,
    /// The clip was worth keeping but the queue was full; already reported.
    Rejected,
}

/// A shortcut dictation whose microphone stopped delivering keeps the audio
/// it heard before the loss (#3629), as on macOS: it is transcribed like any
/// dictation, kept in History, and copied instead of pasted, because whatever
/// disrupted the microphone may have taken focus.
#[allow(clippy::too_many_arguments)]
pub(super) fn salvage_capture(
    capture: &mut DictationCapture,
    through: CaptureInstant,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    events: &mut EventLog,
    pending: &mut usize,
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    reads_page: bool,
    return_to: Option<crate::windows::paste::CaptureWindow>,
) -> Result<Salvaged> {
    let clip = match capture.finish_with_tail(through, Duration::ZERO) {
        Finish::Transcribe(clip) if !silent(&clip, flavour) => clip,
        _ => return Ok(Salvaged::Nothing),
    };
    let job = ClipJob {
        audio_target: None,
        print: None,
        flavour,
        by_shortcut,
        context: if flavour == DictationFlavour::Audio {
            Default::default()
        } else {
            crate::windows::context::begin_capture(!flavour.raw() && reads_page)
        },
        stop_phrase: None,
        return_to,
        salvaged: true,
    };
    match queue_clip(clip, job, engine, jobs, pending)? {
        Queued::Job => {
            events.salvaged_dictation()?;
            Ok(Salvaged::Job)
        }
        Queued::Full => {
            fail(events, "dictation queue is full")?;
            Ok(Salvaged::Rejected)
        }
    }
}

/// A finished clip's job fields besides its audio.
struct ClipJob {
    audio_target: Option<crate::paste::AudioTarget>,
    print: Option<PrintReply>,
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    context: crate::windows::context::PendingContext,
    stop_phrase: Option<String>,
    return_to: Option<crate::windows::paste::CaptureWindow>,
    salvaged: bool,
}

enum Queued {
    Job,
    Full,
}

fn queue_clip(
    clip: crate::dictation::DictationClip,
    job: ClipJob,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    pending: &mut usize,
) -> Result<Queued> {
    let job = if job.flavour == DictationFlavour::Audio {
        OutputJob::Audio(crate::cantrip::audio_file::AudioJob::from_clip(
            clip,
            job.audio_target,
        ))
    } else {
        text_job(clip, job, engine)?
    };
    match jobs.try_send(job) {
        Ok(()) => {
            *pending += 1;
            Ok(Queued::Job)
        }
        Err(TrySendError::Full(_)) => Ok(Queued::Full),
        Err(TrySendError::Disconnected(_)) => Err(eyre!("Windows dictation worker is unavailable")),
    }
}

fn text_job(
    mut clip: crate::dictation::DictationClip,
    job: ClipJob,
    engine: &TranscriptionEngine,
) -> Result<OutputJob> {
    let audio_ms = clip.duration_ms();
    let mut stream = clip.take_stream();
    let pause_chunks = clip.take_pause_chunks();
    let archived = clip.archive.take().map(crate::history::Recording::Archived);
    let samples = clip.into_transcription_samples();
    let language = engine
        .held_selection()
        .unwrap_or_else(|| crate::app_settings::transcription_selection().1)
        .language;
    if let Some(stream) = &mut stream {
        stream.set_punctuates_downstream(crate::dictation::cleanup::will_punctuate(
            !job.flavour.raw(),
            &language,
        ));
    }
    let recording = archived.or_else(|| crate::history::Recording::keep(&samples));
    Ok(OutputJob::Dictation(Box::new(Job {
        context: job.context,
        transcript: crate::cantrip::checkpoints::with_dir(
            crate::history::Recording::dir(&recording),
            || engine.finish(stream, pause_chunks, samples),
        )?,
        audio_ms,
        language,
        recording,
        print: job.print,
        flavour: job.flavour,
        by_shortcut: job.by_shortcut,
        stop_phrase: job.stop_phrase,
        return_to: job.return_to,
        salvaged: job.salvaged,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_delivery_queues_the_recording_without_starting_inference() {
        let (engine, commands) = TranscriptionEngine::for_test();
        let (jobs, queued) = mpsc::sync_channel(2);
        let clip = crate::dictation::DictationClip::for_test(vec![0.0005; 16_000]);
        assert!(!silent(&clip, DictationFlavour::Audio));
        let mut pending = 0;
        let job = ClipJob {
            audio_target: None,
            print: None,
            flavour: DictationFlavour::Audio,
            by_shortcut: true,
            context: Default::default(),
            stop_phrase: None,
            return_to: None,
            salvaged: true,
        };
        assert!(matches!(
            queue_clip(clip, job, &engine, &jobs, &mut pending).unwrap(),
            Queued::Job
        ));
        assert_eq!(pending, 1);
        assert!(matches!(queued.try_recv(), Ok(OutputJob::Audio(_))));
        assert!(commands.try_recv().is_err());
    }
}
