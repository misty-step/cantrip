// Cantrip zero-loss contract: the four owner-mandated invariants in one model.
//
//   1. ZeroAudioLoss              every received millisecond is on the durable
//                                 tape; no duration ceiling, no pending drop.
//   2. ZeroByteTruncation         raw, cleaned, history and clipboard carry the
//                                 exact byte count of what was recognized; no
//                                 16,384-byte (or any) cap, multi-chunk > 120 KB.
//   3. AtomicDeliveryAndRecovery  text is persisted before any handoff; a crash or
//                                 failed delivery always leaves the take
//                                 re-pasteable (text) or re-transcribable (audio).
//   4. ZeroStaleHotkeyDrift       hold/toggle tracker never outlives a lost
//                                 physical release by more than two heartbeat
//                                 polls (first "up" poll + one-period grace), and
//                                 a recording take is always stoppable by one press;
//                                 a hold begun over IPC is never ended by the
//                                 physical heartbeat (not even via a stale latch)
//                                 or a delayed physical key-up, and a physical
//                                 hold never by a delayed IPC key-up.
//
// Mirrors crates/core: wav::TapeWriter (append + fsync per callback),
// chunker (180 s windows), staging::DictationItem.{raw_text,text},
// Dictation::recopy, shortcut::PressTracker + KeyEvent::Heartbeat + HoldOwner,
// platform/heartbeat.rs Reconciler::poll (owner gate, latch, sampled-down
// trust, two-poll grace).
// Byte counts abstract text; milliseconds abstract PCM (32 bytes per ms).
module cantrip_zero_loss {
  type KeyPhase = KIdle | KDown | KToggled | KStoppingDown
  type Owner = OwnerNone | OwnerPhysical | OwnerIpc
  type Take = TNone | TRecording | TProcessing | TDelivered | TNotDelivered
            | TInterrupted | TCancelled

  pure val HOLD_MS = 300
  pure val HEARTBEAT_MS = 50
  pure val CHUNK_MS = 180000
  pure val HEX_AUDIO_CEILING_MS = 1800000   // what Hex 3.7.0 dropped past
  pure val HEX_OUTPUT_CAP = 16384           // what Hex 3.7.0 truncated to

  // hotkey
  var key: KeyPhase
  var physicalDown: bool
  var downSince: int
  var now: int
  var staleMs: int      // ms a lost physical release has been pending, since the sampler last reset
  // heartbeat (platform/heartbeat.rs Reconciler + the backend's KeyProbe)
  var firstUpAt: int    // up_since: time of the first trusted "up" poll; -1 when none
  var latched: bool     // the backend saw the chord's physical press and not its release
  var sawDown: bool     // trusted: the probe sampled the key held during this hold generation
  var ipcDown: bool     // ipc::KeyRelay: `hotkey-down` delivered, `hotkey-up` not yet
  var holdOwner: Owner  // shortcut::HoldOwner: who began the current hold
  // audio
  var take: Take
  var receivedMs: int
  var durableMs: int
  var droppedMs: int
  // text
  var chunkBytes: List[int]
  var stitched: bool
  var rawBytes: int
  var cleanedBytes: int
  var historyTextBytes: int
  var clipboardBytes: int
  var deliveryAttempted: bool

  pure def sum(l: List[int]): int = l.foldl(0, (acc, x) => acc + x)
  val finished = take == TDelivered or take == TNotDelivered or take == TInterrupted
                 or take == TCancelled or take == TNone
  val chunksNeeded = (durableMs + CHUNK_MS - 1) / CHUNK_MS

  action init = all {
    key' = KIdle, physicalDown' = false, downSince' = 0, now' = 0, staleMs' = 0,
    firstUpAt' = -1, latched' = false, sawDown' = false, ipcDown' = false,
    holdOwner' = OwnerNone, take' = TNone, receivedMs' = 0, durableMs' = 0, droppedMs' = 0,
    chunkBytes' = List(), stitched' = false, rawBytes' = 0, cleanedBytes' = 0,
    historyTextBytes' = 0, clipboardBytes' = 0, deliveryAttempted' = false,
  }

  action unchangedText = all {
    chunkBytes' = chunkBytes, stitched' = stitched, rawBytes' = rawBytes,
    cleanedBytes' = cleanedBytes, historyTextBytes' = historyTextBytes,
    clipboardBytes' = clipboardBytes, deliveryAttempted' = deliveryAttempted,
  }
  action unchangedAudio = all {
    receivedMs' = receivedMs, durableMs' = durableMs, droppedMs' = droppedMs,
  }
  action unchangedKey = all {
    key' = key, physicalDown' = physicalDown, downSince' = downSince,
    now' = now, staleMs' = staleMs, firstUpAt' = firstUpAt, latched' = latched,
    sawDown' = sawDown, ipcDown' = ipcDown, holdOwner' = holdOwner,
  }

  // A new take: create the durable tape (header fsync'd) before any audio.
  action startTake = all {
    take' = TRecording, receivedMs' = 0, durableMs' = 0, droppedMs' = 0,
    chunkBytes' = List(), stitched' = false, rawBytes' = 0, cleanedBytes' = 0,
    historyTextBytes' = 0, clipboardBytes' = 0, deliveryAttempted' = false,
  }

  // ───────────── hotkey (PressTracker) ─────────────
  pure def held(k: KeyPhase): bool = k == KDown or k == KStoppingDown
  // A hold boundary: the tracker's hold generation moves (PressTracker::hold).
  def boundary(k2: KeyPhase): bool = held(k2) != held(key)

  // The tracker's answer to a press (KeyEvent::Pressed or ::IpcPressed).
  val pressedKey: KeyPhase =
    if (key == KIdle and finished) KDown
    else if (key == KToggled and take == TRecording) KStoppingDown
    else if (key == KToggled) KIdle
    else key
  // An accepted press that begins a hold takes ownership of it; a repeat
  // while held leaves the owner alone.
  def ownerAfterPress(o: Owner): Owner =
    if (held(pressedKey) and not(held(key))) o else holdOwner
  action pressEvent = all {
    if (key == KIdle and finished) all {
      key' = KDown, downSince' = now, startTake,
    } else if (key == KToggled and take == TRecording) all {
      key' = KStoppingDown, downSince' = downSince, take' = TProcessing,
      unchangedAudio, unchangedText,
    } else all {
      // KDown (lost release, then pressed again): continue the hold; the
      // release that follows stops it. Busy (processing): start refused.
      key' = pressedKey, downSince' = downSince,
      take' = take, unchangedAudio, unchangedText,
    },
  }

  // Released (or a heartbeat release dated at its first "up" poll) at time t.
  def releasedKey(t: int): KeyPhase =
    if (key == KDown) (if (t - downSince >= HOLD_MS) KIdle else KToggled)
    else if (key == KStoppingDown) KIdle
    else key
  def releasedTake(t: int): Take =
    if (key == KDown and t - downSince >= HOLD_MS and take == TRecording) TProcessing
    else take

  // Reconciler::sample resets itself on a new hold generation (never
  // inheriting trust or grace), and drops its grace when the key reads held.
  action sampler(gen: bool, keyHeld: bool): bool = all {
    firstUpAt' = if (gen or keyHeld) -1 else firstUpAt,
    staleMs' = if (gen or keyHeld) 0 else staleMs,
    sawDown' = if (gen) false else sawDown,
  }

  // One Pressed per physical press (backends filter autorepeat); the backend
  // latches it.
  action press = all {
    not(physicalDown), physicalDown' = true, latched' = true, now' = now,
    ipcDown' = ipcDown, holdOwner' = ownerAfterPress(OwnerPhysical),
    pressEvent, sampler(boundary(pressedKey), true),
  }

  // The OS may lose the key-up (secure input, sleep, Carbon focus quirks):
  // then the tracker and the backend latch both still believe it down.
  // KeyEvent::Released ends only a hold a physical press began: a delayed
  // physical key-up during an IPC-owned hold is a stray (the backend latch
  // still clears, since the key really came up).
  action release(lost: bool): bool = {
    val ours = not(lost) and holdOwner == OwnerPhysical
    val k2 = if (ours) releasedKey(now) else key
    all {
      physicalDown, physicalDown' = false, latched' = (lost and latched),
      now' = now, downSince' = downSince, ipcDown' = ipcDown, holdOwner' = holdOwner,
      key' = k2, take' = if (ours) releasedTake(now) else take,
      unchangedAudio, unchangedText, sampler(boundary(k2), true),
    }
  }

  // `cantrip ipc hotkey-down` / `hotkey-up` (a compositor binding or another
  // key): the chord's physical state and the backend latch are untouched.
  action ipcPress = all {
    not(ipcDown), ipcDown' = true, physicalDown' = physicalDown,
    latched' = latched, now' = now, holdOwner' = ownerAfterPress(OwnerIpc),
    pressEvent, sampler(boundary(pressedKey), false),
  }
  // KeyEvent::IpcReleased ends only a hold an IPC press began: a delayed IPC
  // key-up during a physically owned hold is a stray.
  action ipcRelease = {
    val ours = holdOwner == OwnerIpc
    val k2 = if (ours) releasedKey(now) else key
    all {
      ipcDown, ipcDown' = false, physicalDown' = physicalDown, latched' = latched,
      now' = now, downSince' = downSince, holdOwner' = holdOwner,
      key' = k2, take' = if (ours) releasedTake(now) else take,
      unchangedAudio, unchangedText, sampler(boundary(k2), false),
    }
  }

  action escape = all {
    take == TRecording or take == TProcessing,
    key' = KIdle, take' = TCancelled, physicalDown' = physicalDown,
    downSince' = downSince, now' = now, latched' = latched, ipcDown' = ipcDown,
    holdOwner' = holdOwner, unchangedAudio, unchangedText, sampler(boundary(KIdle), false),
  }

  // ───────────── heartbeat (platform/heartbeat.rs) ─────────────
  // Sampled while the tracker or the backend believes the chord down. "Up" is
  // trusted once this hold was sampled held or the backend latched the press.
  // Never while an IPC-owned hold is held: a latch left set by a cancelled
  // physical hold whose key-up was lost does not speak for it.
  val ipcHeld = held(key) and holdOwner == OwnerIpc
  val believedDown = not(ipcHeld) and (held(key) or latched)
  val pending = believedDown and (sawDown or latched) and not(physicalDown)

  // One 50 ms poll. Held: trust is earned and any grace dropped. First
  // trusted "up": the grace opens at firstUpAt. Second, one period later: the
  // release is applied dated at firstUpAt and the backend latch is cleared.
  val pollDue: bool = believedDown and (
    if (physicalDown) not(sawDown)
    else if (firstUpAt < 0) pending
    else pending and now >= firstUpAt + HEARTBEAT_MS)
  action heartbeatPoll = all {
    pollDue,
    if (physicalDown) all {
      sawDown' = true, firstUpAt' = -1, staleMs' = 0,
      key' = key, take' = take, latched' = latched,
    } else if (firstUpAt < 0) all {
      firstUpAt' = now, staleMs' = staleMs, sawDown' = sawDown,
      key' = key, take' = take, latched' = latched,
    } else all {
      key' = releasedKey(firstUpAt), take' = releasedTake(firstUpAt),
      latched' = false, firstUpAt' = -1, staleMs' = 0,
      sawDown' = if (boundary(releasedKey(firstUpAt))) false else sawDown,
    },
    now' = now, physicalDown' = physicalDown, downSince' = downSince,
    ipcDown' = ipcDown, holdOwner' = holdOwner, unchangedAudio, unchangedText,
  }

  // ───────────── time: capture + heartbeat ─────────────
  // Each capture callback is appended and fsync'd on the capture queue before
  // the next one is accepted (TapeWriter::append), so there is no RAM-only
  // pending audio and no length guard: the WAV size field saturates at
  // 0xFFFFFFFF and readers trust the file length.
  // Time never passes a due heartbeat poll while a lost release is pending:
  // the first "up" poll comes within one period of the release (polls run
  // every HEARTBEAT_MS), the second exactly one period after the first.
  def tickAllowed(dt: int): bool =
    dt > 0 and (not(pending) or (if (firstUpAt < 0) staleMs + dt <= HEARTBEAT_MS
                                 else now + dt <= firstUpAt + HEARTBEAT_MS))
  action tick(dt: int): bool = {
    val t = now + dt
    all {
      tickAllowed(dt),
      now' = t, physicalDown' = physicalDown, downSince' = downSince,
      staleMs' = if (pending) staleMs + dt else 0,
      key' = key, take' = take, firstUpAt' = firstUpAt, latched' = latched,
      sawDown' = sawDown, ipcDown' = ipcDown, holdOwner' = holdOwner,
      receivedMs' = if (take == TRecording) receivedMs + dt else receivedMs,
      durableMs' = if (take == TRecording) durableMs + dt else durableMs,
      droppedMs' = droppedMs,
      unchangedText,
    }
  }

  // ───────────── recognition, history, delivery ─────────────
  action transcribeChunk(bytes: int): bool = all {
    take == TProcessing, not(stitched), chunkBytes.length() < chunksNeeded, bytes > 0,
    chunkBytes' = chunkBytes.append(bytes),   // persisted per chunk (item.chunks)
    stitched' = false, rawBytes' = rawBytes, cleanedBytes' = cleanedBytes,
    historyTextBytes' = historyTextBytes, clipboardBytes' = clipboardBytes,
    deliveryAttempted' = deliveryAttempted, take' = take, unchangedAudio, unchangedKey,
  }

  // Stitch, optionally clean (cleanup is all-or-nothing: Raw on any skip), and
  // persist raw + final text to history BEFORE any delivery attempt.
  action stitchAndPersist(cleanOk: bool, cleanBytes: int): bool = {
    val raw = sum(chunkBytes)
    val final = if (cleanOk) cleanBytes else raw
    all {
      take == TProcessing, not(stitched), chunkBytes.length() == chunksNeeded,
      durableMs > 0, cleanBytes > 0,
      stitched' = true, chunkBytes' = chunkBytes, rawBytes' = raw,
      cleanedBytes' = if (cleanOk) cleanBytes else 0, historyTextBytes' = final,
      // A new text version: Cantrip has not yet written THIS version anywhere.
      clipboardBytes' = 0, deliveryAttempted' = deliveryAttempted,
      take' = take, unchangedAudio, unchangedKey,
    }
  }

  action deliver(ok: bool): bool = all {
    take == TProcessing, stitched,
    deliveryAttempted' = true, clipboardBytes' = historyTextBytes,
    take' = if (ok) TDelivered else TNotDelivered,
    chunkBytes' = chunkBytes, stitched' = stitched, rawBytes' = rawBytes,
    cleanedBytes' = cleanedBytes, historyTextBytes' = historyTextBytes,
    unchangedAudio, unchangedKey,
  }

  // One click: copy the persisted text, no network.
  action repaste = all {
    historyTextBytes > 0, take != TRecording, take != TProcessing,
    clipboardBytes' = historyTextBytes, deliveryAttempted' = true,
    chunkBytes' = chunkBytes, stitched' = stitched, rawBytes' = rawBytes,
    cleanedBytes' = cleanedBytes, historyTextBytes' = historyTextBytes,
    take' = take, unchangedAudio, unchangedKey,
  }

  // Re-transcribe from the durable tape (history text kept until replaced).
  action retranscribe = all {
    take == TInterrupted or take == TNotDelivered or take == TCancelled, durableMs > 0,
    take' = TProcessing, chunkBytes' = List(), stitched' = false,
    rawBytes' = rawBytes, cleanedBytes' = cleanedBytes,
    historyTextBytes' = historyTextBytes, clipboardBytes' = clipboardBytes,
    deliveryAttempted' = false, unchangedAudio, unchangedKey,
  }

  // Process death at any point: RAM is gone, the tape and item.json survive.
  // Relaunch marks Recording/Processing takes Interrupted (Staging::open).
  action crash = all {
    take' = if (take == TRecording or take == TProcessing) TInterrupted else take,
    key' = KIdle, physicalDown' = physicalDown, downSince' = downSince, now' = now,
    staleMs' = 0, firstUpAt' = -1, sawDown' = false, latched' = false, ipcDown' = false,
    holdOwner' = OwnerNone, unchangedAudio, unchangedText,
  }

  action step = {
    nondet dt = Set(5, 20, 45, 50, 300, 60000, 900000).oneOf()
    nondet lost = Bool.oneOf()
    nondet bytes = Set(1, 16383, 16384, 16385, 40000, 130000).oneOf()
    nondet cleanOk = Bool.oneOf()
    nondet cleanBytes = Set(16384, 125000).oneOf()
    nondet ok = Bool.oneOf()
    any {
      press, release(lost), ipcPress, ipcRelease, escape, heartbeatPoll, tick(dt),
      transcribeChunk(bytes),
      stitchAndPersist(cleanOk, cleanBytes), deliver(ok), repaste, retranscribe, crash,
    }
  }

  // ───────────── the four invariants ─────────────
  val ZeroAudioLoss = durableMs == receivedMs and droppedMs == 0

  val ZeroByteTruncation = all {
    stitched implies rawBytes == sum(chunkBytes),
    historyTextBytes == 0 or historyTextBytes == (if (cleanedBytes > 0) cleanedBytes else rawBytes),
    clipboardBytes == 0 or clipboardBytes == historyTextBytes,
  }

  val AtomicDeliveryAndRecovery = all {
    deliveryAttempted implies historyTextBytes > 0,
    take == TNotDelivered implies historyTextBytes > 0,
    take == TInterrupted implies durableMs == receivedMs,
  }

  val ZeroStaleHotkeyDrift = all {
    staleMs <= 2 * HEARTBEAT_MS,
    firstUpAt >= 0 implies (pending and firstUpAt <= now and now <= firstUpAt + HEARTBEAT_MS),
    take == TRecording implies (key == KDown or key == KToggled or key == KIdle),
    key == KDown implies take == TRecording,
    key == KStoppingDown implies take != TRecording,
    ipcHeld implies (not(pending) and firstUpAt < 0),
  }

  val AllZeroLoss = ZeroAudioLoss and ZeroByteTruncation
                    and AtomicDeliveryAndRecovery and ZeroStaleHotkeyDrift

  // Reachability witnesses: quint run --invariant=<witness> must FIND a
  // violation, proving the model really reaches Hex's failure regions.
  val NoTakeBeyondHexCeiling = receivedMs <= HEX_AUDIO_CEILING_MS
  val NoTakeBeyond45Min = durableMs <= 2700000
  val NoClipboardBeyond120KB = clipboardBytes <= 120000

  // ───────────── heartbeat traces (quint test) ─────────────
  // A 20 ms tap whose key-up is lost: time cannot skip the polls; the first
  // "up" poll at 50 ms opens the grace, the second at 100 ms releases dated
  // 50 ms (< HOLD_MS), so the take toggles on and keeps recording.
  run lostFastTapTogglesTest =
    init
      .then(press)
      .then(tick(20))
      .then(release(true))
      .expect(now == 20 and pending and not(tickAllowed(300)) and tickAllowed(30))
      .then(tick(30))
      .then(heartbeatPoll)
      .expect(now == 50 and firstUpAt == 50 and key == KDown)
      .expect(not(pollDue) and not(tickAllowed(51)) and tickAllowed(50))
      .then(tick(50))
      .then(heartbeatPoll)
      .expect(key == KToggled and take == TRecording and firstUpAt == -1
              and staleMs == 0 and not(latched))

  // The verifier's trace: hold #1 sampled down at 50 ms, cancelled and
  // released; an IPC hold begins at 65 ms with the chord up and unlatched.
  // The 100 and 150 ms polls inherit nothing; the IPC key-up at 700 ms stops.
  run physicalToIpcBoundaryTest =
    init
      .then(press)
      .then(tick(50))
      .then(heartbeatPoll)
      .expect(sawDown)
      .then(escape)
      .then(release(false))
      .then(tick(15))
      .then(ipcPress)
      .expect(key == KDown and take == TRecording and not(sawDown)
              and not(latched) and firstUpAt == -1)
      .then(tick(35))
      .expect(now == 100 and not(pending) and not(pollDue))
      .then(tick(50))
      .expect(now == 150 and not(pending) and not(pollDue))
      .then(tick(550))
      .expect(key == KDown and firstUpAt == -1 and staleMs == 0)
      .then(ipcRelease)
      .expect(key == KIdle and take == TProcessing and firstUpAt == -1)

  // The cold verifier's trace: physical hold #1 is sampled down and cancelled
  // by Escape; its key-up is lost, so the backend latch stays set. An IPC
  // hold begins at 65 ms with the chord up. The stale latch is not trusted
  // while the IPC hold is held: no poll is due at 100 or 150 ms, the hold is
  // never toggled, and the IPC key-up at 700 ms stops the take. The latch is
  // reconciled only afterwards, without touching the take.
  run cancelledPhysicalLostReleaseThenIpcTest =
    init
      .then(press)
      .then(tick(50))
      .then(heartbeatPoll)
      .expect(sawDown and latched and holdOwner == OwnerPhysical)
      .then(escape)
      .then(release(true))
      .expect(latched and not(physicalDown) and key == KIdle)
      .then(tick(15))
      .then(ipcPress)
      .expect(key == KDown and take == TRecording and holdOwner == OwnerIpc
              and latched and not(physicalDown) and firstUpAt == -1)
      .then(tick(35))
      .expect(now == 100 and latched and not(pending) and not(pollDue))
      .then(tick(50))
      .expect(now == 150 and latched and not(pending) and not(pollDue))
      .then(tick(550))
      .expect(now == 700 and key == KDown and firstUpAt == -1 and staleMs == 0)
      .then(ipcRelease)
      .expect(key == KIdle and take == TProcessing and firstUpAt == -1)
      .then(heartbeatPoll)
      .then(tick(50))
      .then(heartbeatPoll)
      .expect(not(latched) and key == KIdle and take == TProcessing)

  // The cold verifier's release-ownership trace: a physical hold is cancelled
  // by Escape with the chord still down; an IPC hold begins at 65 ms. The
  // delayed physical key-up at 500 ms is a stray (it only clears the backend
  // latch); the IPC key-up at 700 ms stops the take.
  run cancelledPhysicalDelayedReleaseThenIpcTest =
    init
      .then(tick(10))
      .then(press)
      .expect(now == 10 and key == KDown and holdOwner == OwnerPhysical and latched)
      .then(escape)
      .then(tick(55))
      .then(ipcPress)
      .expect(now == 65 and key == KDown and take == TRecording
              and holdOwner == OwnerIpc and physicalDown)
      .then(tick(435))
      .then(release(false))
      .expect(now == 500 and key == KDown and take == TRecording
              and not(latched) and not(physicalDown) and holdOwner == OwnerIpc
              and not(pending) and firstUpAt == -1 and staleMs == 0)
      .then(tick(200))
      .then(ipcRelease)
      .expect(now == 700 and key == KIdle and take == TProcessing)

  // The mirror: an IPC hold is cancelled; a physical hold begins at 65 ms.
  // The delayed IPC key-up at 500 ms is a stray; the physical key-up at
  // 700 ms stops the take.
  run cancelledIpcDelayedReleaseThenPhysicalTest =
    init
      .then(tick(10))
      .then(ipcPress)
      .expect(now == 10 and key == KDown and holdOwner == OwnerIpc)
      .then(escape)
      .then(tick(55))
      .then(press)
      .expect(now == 65 and key == KDown and take == TRecording
              and holdOwner == OwnerPhysical and latched and ipcDown)
      .then(tick(435))
      .then(ipcRelease)
      .expect(now == 500 and key == KDown and take == TRecording
              and holdOwner == OwnerPhysical and not(ipcDown) and latched)
      .then(tick(200))
      .then(release(false))
      .expect(now == 700 and key == KIdle and take == TProcessing and not(latched))
}
