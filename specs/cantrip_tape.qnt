// One arbitrary take ID for its entire lifetime. Other IDs cannot address its WAV.
// Milliseconds stand for prefixes of immutable PCM. The environment counts received
// audio separately from the durable prefix. A write-ahead append commits atomically.
// A persisted cursor stands for accepted text plus its unique source interval.
// Recognition, the audio driver, physical storage faults and text alignment are abstract.
module cantrip_tape {
  type Phase = Idle | NeedsSetup | Recording | DeadMicAlarm | Transcribing | Delivered
             | LoudError | Interrupted | Cancelled
  type Provider = DeepgramNova3 | OpenRouter | ElevenLabsSTT | Parakeet
  type Reply = NoReply | Accepted | Rejected

  var armed_engines: int
  var local_ready: bool
  var local_downloading: bool
  action keepReadiness = all { local_ready' = local_ready, armed_engines' = armed_engines, local_downloading' = local_downloading }
  var receivedMs: int           // committed microphone samples
  var tape: { exists: bool, ms: int, speechMs: int, stitchedMs: int, chunks: int, validPrefix: bool }
  var ui: { phase: Phase, loud: bool, flatMs: int, provider: Provider, reply: Reply }
  var retention: { days: int, incident: bool, delivered: bool }

  pure val windowMs = 300000
  pure val overlapMs = 5000
  pure val alarmMs = 1500

  action init = all {
    local_ready' = false, armed_engines' = 3, local_downloading' = false, receivedMs' = 0,
    tape' = { exists: false, ms: 0, speechMs: 0, stitchedMs: 0, chunks: 0, validPrefix: true },
    ui' = { phase: Idle, loud: false, flatMs: 0, provider: DeepgramNova3, reply: NoReply },
    retention' = { days: 0, incident: false, delivered: false },
  }

  val capturing = ui.phase == Recording or ui.phase == DeadMicAlarm
  val processing = ui.phase == Transcribing
  val incident = retention.with("incident", true)
  val startingSTT = ui.with("phase", Transcribing).with("provider", if (local_ready and armed_engines == 1) Parakeet else DeepgramNova3)
                      .with("reply", NoReply).with("loud", false)
  action readiness(count: int, downloading: bool, local: bool): bool = all {
    Set(Idle, NeedsSetup).contains(ui.phase), count >= 0,
    local implies (count > 0 and not(downloading)),
    local_ready' = local, armed_engines' = count, local_downloading' = downloading,
    ui' = ui, tape' = tape, receivedMs' = receivedMs, retention' = retention,
  }
  action needsSetup = all {
    Set(Idle, NeedsSetup).contains(ui.phase), armed_engines == 0,
    ui' = ui.with("phase", NeedsSetup), keepReadiness, tape' = tape,
    receivedMs' = receivedMs, retention' = retention,
  }
  action startRecording = all {
    Set(Idle, NeedsSetup).contains(ui.phase), armed_engines > 0,
    tape' = tape.with("exists", true), // durable, owner-only WAV header
    ui' = ui.with("phase", Recording),
    keepReadiness, receivedMs' = receivedMs, retention' = retention,
  }

  // The watchdog also advances on a missing callback, with zero PCM bytes.
  // Alarm and threshold crossing are one transition; there is no scheduling gap.
  action triggerDeadMicAlarm(flat: int): bool = all {
    capturing, flat >= alarmMs,
    ui' = ui.with("phase", DeadMicAlarm).with("loud", true).with("flatMs", flat),
    retention' = incident,
  }

  action observeInput(elapsed: int, samples: int, speech: bool): bool = {
    val flat = if (speech) 0 else ui.flatMs + elapsed
    all {
      capturing, elapsed > 0,
      samples == elapsed or (samples == 0 and not(speech)),
      keepReadiness, receivedMs' = receivedMs + samples,
      tape' = tape.with("ms", tape.ms + samples)
                  .with("speechMs", tape.speechMs + (if (speech) samples else 0)),
      if (flat >= alarmMs) triggerDeadMicAlarm(flat) else all {
        ui' = ui.with("phase", Recording).with("flatMs", flat).with("loud", false),
        retention' = retention,
      },
    }
  }
  action appendAudioChunk(ms: int, speech: bool): bool = observeInput(ms, ms, speech)
  action missingInput(ms: int): bool = observeInput(ms, 0, false)

  action stopAndChunk = all {
    capturing,
    ui' = if (tape.ms > 0) startingSTT else ui.with("phase", LoudError).with("loud", true),
    retention' = if (tape.ms > 0) retention else incident,
    tape' = tape, keepReadiness, receivedMs' = receivedMs,
  }

  // First request starts at zero. Later requests include the trailing overlap.
  // The durable stitch advances only over new audio. A request never exceeds 5 min.
  val chunkStart = if (tape.chunks == 0) 0 else tape.stitchedMs - overlapMs
  val chunkEnd = if (chunkStart + windowMs < tape.ms) chunkStart + windowMs else tape.ms
  val chunkLength = chunkEnd - chunkStart

  // Active speech in this window is observed by the detector. Constrain that
  // observation by total voiced/silent PCM, without modeling individual samples.
  def possibleSpeech(ms: int): bool = all {
    ms >= 0, ms <= chunkLength, ms <= tape.speechMs,
    chunkLength - ms <= tape.ms - tape.speechMs,
  }
  pure def mangled(activeMs: int, words: int, repeated: bool): bool =
    words <= 0 or repeated or (activeMs > 30000 and words < 5)

  action transcribeSuccess(activeMs: int, words: int, repeated: bool): bool = {
    val done = chunkEnd == tape.ms
    all {
      processing, tape.exists, tape.stitchedMs < tape.ms, possibleSpeech(activeMs),
      not(mangled(activeMs, words, repeated)),
      tape' = tape.with("stitchedMs", chunkEnd).with("chunks", tape.chunks + 1)
                  .with("validPrefix", tape.validPrefix and not(mangled(activeMs, words, repeated))),
      ui' = startingSTT.with("phase", if (done) Delivered else Transcribing).with("reply", Accepted),
      retention' = retention.with("delivered", done), keepReadiness, receivedMs' = receivedMs,
    }
  }

  action transcribeMangledOrFailed(activeMs: int, words: int, repeated: bool, failed: bool): bool = {
    val exhausted = ui.provider == Parakeet or (ui.provider == ElevenLabsSTT and not(local_ready))
    val nextProvider = if (local_ready) Parakeet else if (ui.provider == DeepgramNova3) OpenRouter else ElevenLabsSTT
    all {
      processing, possibleSpeech(activeMs), failed or mangled(activeMs, words, repeated),
      ui' = ui.with("reply", Rejected).with("loud", true).with("provider", nextProvider)
              .with("phase", if (exhausted) LoudError else Transcribing),
      retention' = incident, keepReadiness, receivedMs' = receivedMs, tape' = tape,
    }
  }

  action crashMidTake = all {
    capturing or processing,
    ui' = ui.with("phase", Interrupted).with("loud", true).with("reply", NoReply),
    retention' = incident, tape' = tape, keepReadiness, receivedMs' = receivedMs,
  }
  action cancelTake = all {
    capturing or processing,
    ui' = ui.with("phase", Cancelled).with("loud", false).with("reply", NoReply),
    retention' = incident, tape' = tape, keepReadiness, receivedMs' = receivedMs,
  }
  action recoverFromDisk = all {
    ui.phase == Interrupted, tape.exists,
    ui' = if (tape.ms > 0) startingSTT else ui.with("phase", LoudError),
    tape' = tape, keepReadiness, receivedMs' = receivedMs, retention' = retention,
  }
  action retranscribeTake = all {
    Set(Delivered, LoudError, Interrupted, Cancelled, DeadMicAlarm).contains(ui.phase),
    tape.exists, tape.ms > 0,
    // A delivered take starts a new transcript. An unfinished one resumes.
    tape' = if (ui.phase == Delivered) tape.with("stitchedMs", 0).with("chunks", 0) else tape,
    ui' = startingSTT, keepReadiness, receivedMs' = receivedMs, retention' = retention.with("delivered", false),
  }

  action age(days: int): bool = all {
    tape.exists, not(capturing), days > 0,
    retention' = retention.with("days", retention.days + days),
    tape' = tape, keepReadiness, receivedMs' = receivedMs, ui' = ui,
  }
  action step = any {
    startRecording, needsSetup, readiness(2, false, true), readiness(0, true, false), readiness(1, false, true),
    { nondet ms = Set(1, 1499, 1500, 30000, 30001, 300000).oneOf()
      nondet speech = Bool.oneOf()
      appendAudioChunk(ms, speech) },
    { nondet ms = Set(1, 1499, 1500).oneOf()
      missingInput(ms) },
    stopAndChunk,
    { nondet activeMs = Set(0, 30000, 30001, chunkLength, tape.speechMs).oneOf()
      nondet words = Set(0, 4, 5, 120).oneOf()
      nondet repeated = Bool.oneOf()
      nondet failed = Bool.oneOf()
      any {
        all { not(failed), transcribeSuccess(activeMs, words, repeated) },
        transcribeMangledOrFailed(activeMs, words, repeated, failed),
      } },
    crashMidTake, cancelTake, recoverFromDisk, retranscribeTake,
    { nondet days = Set(1, 29, 30).oneOf()
      age(days) },
    // Quiescence after disposal and waiting for input/provider response.
    all { ui' = ui, tape' = tape, keepReadiness, receivedMs' = receivedMs, retention' = retention },
  }

  val inv_no_audio_loss = receivedMs > 0 implies
    (tape.exists and tape.ms == receivedMs)
  val inv_loud_failure_preserves_tape = Set(LoudError, DeadMicAlarm, Interrupted).contains(ui.phase)
    implies (ui.loud and tape.exists and tape.ms == receivedMs)
  val inv_dead_mic_fires_at_1500ms = (capturing and ui.flatMs >= 1500) implies ui.phase == DeadMicAlarm
  val inv_mangle_never_silently_delivered = all {
    tape.validPrefix,
    ui.reply == Rejected implies
      (ui.loud and (ui.phase == LoudError or
        (processing and ui.provider != DeepgramNova3))),
    ui.phase == Delivered implies
      (ui.reply == Accepted and tape.ms > 0 and tape.stitchedMs == receivedMs and tape.chunks > 0),
  }
  val inv_no_unarmed_record = capturing implies armed_engines > 0
  val inv_safety = inv_no_unarmed_record and inv_no_audio_loss and inv_loud_failure_preserves_tape and
                   inv_dead_mic_fires_at_1500ms and inv_mangle_never_silently_delivered

  run crashRecoveryTest = init.then(startRecording).then(appendAudioChunk(2000, true))
    .then(crashMidTake).expect(ui.phase == Interrupted and inv_safety)
    .then(recoverFromDisk).then(transcribeSuccess(2000, 4, false))
    .expect(ui.phase == Delivered and tape.ms == 2000)

  run deadMicTest = init.then(startRecording).then(appendAudioChunk(1499, false))
    .expect(ui.phase == Recording and not(ui.loud)).then(missingInput(1))
    .expect(ui.phase == DeadMicAlarm and ui.loud and tape.ms == 1499)
    .then(appendAudioChunk(1, true)).expect(ui.phase == Recording and retention.incident)

  run longTakeTest = init.then(startRecording).then(7.reps(_ => appendAudioChunk(300000, true)))
    .then(stopAndChunk).then(transcribeSuccess(300000, 600, false))
    .expect(chunkStart == 295000 and tape.stitchedMs == 300000)
    .then(crashMidTake).then(recoverFromDisk).expect(tape.chunks == 1 and chunkStart == 295000)
    .then(6.reps(_ => transcribeSuccess(300000, 600, false)))
    .expect(processing and chunkLength == 35000)
    .then(transcribeSuccess(35000, 70, false))
    .expect(ui.phase == Delivered and tape.chunks == 8 and tape.stitchedMs == 35 * 60000)

  run mangleFallbackTest = init.then(startRecording).then(appendAudioChunk(30001, true))
    .then(stopAndChunk).then(transcribeMangledOrFailed(30001, 4, false, false))
    .expect(ui.provider == OpenRouter and processing and ui.loud and tape.chunks == 0)
    .then(transcribeMangledOrFailed(30001, 35, true, false))
    .expect(ui.provider == ElevenLabsSTT and tape.stitchedMs == 0)
    .then(transcribeSuccess(30001, 12, false)).expect(ui.phase == Delivered and inv_safety)

  run exhaustedProvidersTest = init.then(startRecording).then(appendAudioChunk(2000, true))
    .then(stopAndChunk).then(3.reps(_ => transcribeMangledOrFailed(2000, 0, false, true)))
    .expect(ui.phase == LoudError and ui.loud and tape.ms == 2000)
    .then(retranscribeTake).expect(processing and ui.provider == DeepgramNova3)

  run cancelPreservesTapeTest = init.then(startRecording).then(appendAudioChunk(2000, true))
    .then(stopAndChunk).then(cancelTake).then(age(31))
    .expect(ui.phase == Cancelled and tape.ms == 2000)
    .then(retranscribeTake).then(transcribeSuccess(2000, 4, false)).expect(tape.exists)
    .then(age(3650)).expect(tape.exists and inv_safety)

  run unarmedDownloadTest = init.then(readiness(0, true, false)).then(needsSetup)
    .expect(ui.phase == NeedsSetup and local_downloading and not(tape.exists) and inv_no_unarmed_record)
    .then(readiness(1, false, true)).then(startRecording).expect(capturing and inv_no_unarmed_record)


  run cloudToLocalTest = init.then(readiness(2, false, true)).then(startRecording)
    .then(appendAudioChunk(2000, true)).then(stopAndChunk)
    .then(transcribeMangledOrFailed(2000, 0, false, true))
    .expect(processing and ui.provider == Parakeet and tape.exists)
    .then(transcribeSuccess(2000, 4, false)).expect(ui.phase == Delivered and inv_safety)
}
