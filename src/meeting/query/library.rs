//! Library discovery and cache ownership; disk reads never hold the cache lock.
use super::*;

/// A read-only subscription to one recorder. Subsequent reads do not search
/// the library again, even if another recording starts before this one ends.
pub struct LiveRecording {
    directory: PathBuf,
    stamp: Fingerprint,
    pub meeting: Arc<Meeting>,
}

impl LiveRecording {
    pub fn path(&self) -> PathBuf {
        self.directory
            .join(crate::meeting::transcript::ROLLING_FILE)
    }

    /// Re-open on change. A speaker correction can replace the entire file.
    pub fn refresh(&mut self) -> Result<bool> {
        let stamp = fingerprint(&self.directory);
        if self.stamp == stamp {
            return Ok(false);
        }
        let meeting = load(&self.directory, &self.meeting.id, stamp.in_progress)?;
        if meeting.manifest.id != self.meeting.id
            || meeting.start_ms() != self.meeting.start_ms()
            || !crate::meeting::retention::readable(
                &meeting.manifest,
                meeting.status,
                self.directory
                    .join(crate::meeting::FINAL_PENDING_FILE)
                    .exists(),
                crate::app_settings::meeting_retention(),
                crate::desktop::events::now_ms(),
            )
        {
            return Err(eyre!("The recording is no longer available."));
        }
        self.stamp = stamp;
        self.meeting = Arc::new(meeting);
        Ok(true)
    }
}

impl Library {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            cache: Mutex::default(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// MCP cursors carry offsets, not a meeting id. A subsequent call must
    /// pin the id returned in the heading instead of jumping to another call.
    pub(super) fn transcript_subject(&self, query: &TranscriptQuery) -> Result<Arc<Meeting>> {
        if query.meeting_id.trim() != "live" {
            return self.meeting(&query.meeting_id);
        }
        if query.cursor.is_some() {
            return Err(eyre!(
                "Use the meeting id from the transcript heading to continue with a cursor."
            ));
        }
        Ok(self.recording()?.meeting)
    }

    /// Only attach to a held recording lock. A stale manifest, a newer
    /// import or a background final pass must never act as a live call.
    pub fn recording(&self) -> Result<LiveRecording> {
        let mut found = None;
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(eyre!("No meeting is recording."));
            }
            Err(error) => return Err(error.into()),
        };
        for entry in entries {
            let entry = entry?;
            let directory = entry.path();
            let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if id.starts_with('.')
                || !entry.file_type()?.is_dir()
                || !recorder_holds_lock(&directory)
            {
                continue;
            }
            let stamp = fingerprint(&directory);
            let meeting = load(&directory, &id, stamp.in_progress)?;
            if !meeting.in_progress
                || meeting.status != MeetingStatus::Recording
                || meeting.manifest.imported
                || meeting.manifest.id != id
            {
                continue;
            }
            if found.is_some() {
                return Err(eyre!(
                    "More than one meeting is recording. Use `cantrip meetings list` and `cantrip meetings show ID`."
                ));
            }
            found = Some(LiveRecording {
                directory,
                stamp,
                meeting: Arc::new(meeting),
            });
        }
        found.ok_or_else(|| eyre!("No meeting is recording."))
    }

    /// Every readable meeting, newest first.
    pub fn scan(&self) -> Result<Scan> {
        let mut meetings = Vec::new();
        let mut skipped = Vec::new();
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Scan { meetings, skipped });
            }
            Err(error) => {
                return Err(eyre!(
                    "could not read the meetings folder {}: {error}",
                    self.root.display()
                ));
            }
        };
        let mut seen = HashSet::new();
        for entry in entries.flatten() {
            let directory = entry.path();
            let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if id.starts_with('.') || !directory.is_dir() {
                continue;
            }
            seen.insert(id.clone());
            let fingerprint = fingerprint(&directory);
            let cached = self
                .cache
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&id)
                .cloned();
            if let Some((cached, meeting)) = cached
                && cached == fingerprint
            {
                meetings.push(meeting.clone());
                continue;
            }
            match load(&directory, &id, fingerprint.in_progress) {
                Ok(meeting) => {
                    let meeting = Arc::new(meeting);
                    self.cache
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .insert(id, (fingerprint, meeting.clone()));
                    meetings.push(meeting);
                }
                Err(error) => {
                    self.cache
                        .lock()
                        .unwrap_or_else(|error| error.into_inner())
                        .remove(&id);
                    skipped.push(Skipped {
                        id,
                        reason: error.to_string(),
                    });
                }
            }
        }
        self.cache
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .retain(|id, _| seen.contains(id));
        // A meeting past its retention is gone even before expiry moves it.
        let retention = crate::app_settings::meeting_retention();
        let now_ms = crate::desktop::events::now_ms();
        let can_recover = crate::meeting::recovery::can_recover();
        meetings.retain(|meeting| {
            let directory = self.root.join(&meeting.id);
            crate::meeting::retention::readable(
                &meeting.manifest,
                meeting.status,
                directory.join(crate::meeting::FINAL_PENDING_FILE).exists()
                    || (can_recover
                        && crate::meeting::recovery::wants_recovery(&directory, &meeting.manifest)),
                retention,
                now_ms,
            )
        });
        meetings.sort_by_key(|meeting| std::cmp::Reverse(meeting.start_ms()));
        skipped.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(Scan { meetings, skipped })
    }

    /// A meeting by exact id, or by a unique prefix of at least six characters.
    pub fn meeting(&self, id: &str) -> Result<Arc<Meeting>> {
        let id = id.trim();
        let meetings = self.scan()?.meetings;
        if let Some(meeting) = meetings.iter().find(|meeting| meeting.id == id) {
            return Ok(meeting.clone());
        }
        let matches = meetings
            .iter()
            .filter(|meeting| id.len() >= 6 && meeting.id.starts_with(id))
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [meeting] => Ok((*meeting).clone()),
            [] => Err(eyre!(
                "No meeting with id {id:?}. Use list_meetings to find meeting ids."
            )),
            _ => Err(eyre!(
                "The id prefix {id:?} matches {} meetings; use the full id.",
                matches.len()
            )),
        }
    }
}
