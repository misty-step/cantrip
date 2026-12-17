//! Read the recorder's existing private snapshot. No live text is copied to
//! another store, and a slow consumer cannot block the recorder.
use std::io::Write;
use std::time::Duration;

use clap::Args;
use color_eyre::eyre::Result;
use serde::Serialize;

use super::{Library, Meeting, MeetingRow, meeting_row};
use crate::meeting::{TranscriptEntry, transcript_markdown};

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;

#[derive(Args, Debug, Default)]
pub struct LiveArgs {
    /// Return a JSON snapshot, including relative millisecond offsets.
    #[arg(long)]
    json: bool,
    /// Stream JSON lines through finalization. Replace entries from replace_from onward.
    #[arg(long, short)]
    follow: bool,
    /// Print the private NDJSON file's path. It appears after the first chunk.
    #[arg(long, conflicts_with_all = ["json", "follow"])]
    path: bool,
}

pub(super) fn run(library: &Library, args: &LiveArgs, tags: bool, out: impl Write) -> Result<()> {
    read(library, args, tags, out, || {
        std::thread::sleep(Duration::from_millis(500))
    })
}

fn read(
    library: &Library,
    args: &LiveArgs,
    tags: bool,
    mut out: impl Write,
    mut wait: impl FnMut(),
) -> Result<()> {
    let mut recording = library.recording()?;
    if args.path {
        writeln!(out, "{}", recording.path().display())?;
        return Ok(());
    }
    let mut previous = recording.meeting.clone();
    if !args.follow && !args.json {
        writeln!(out, "# {} (recording, provisional)\n", previous.title())?;
        if previous.manifest.live_transcription_error.is_some() {
            writeln!(
                out,
                "Live transcription stopped. Check Meetings after recording ends.\n"
            )?;
        } else if previous.entries.is_empty() {
            writeln!(out, "Waiting for the first words.")?;
        }
        write!(
            out,
            "{}",
            transcript_markdown(&previous.manifest, &previous.entries)
        )?;
        return Ok(());
    }

    write_update(&mut out, &previous, 0, tags)?;
    while args.follow && previous.in_progress {
        wait();
        if !recording.refresh()? {
            continue;
        }
        let next = &recording.meeting;
        // Coverage-only writes carry no agent context. Renames, rewrites
        // and finalization must still arrive even if the word count is flat.
        let prefix = previous
            .entries
            .iter()
            .zip(&next.entries)
            .take_while(|(a, b)| a == b)
            .count();
        if prefix < previous.entries.len()
            || prefix < next.entries.len()
            || next.status != previous.status
            || next.in_progress != previous.in_progress
            || next.source != previous.source
            || next.manifest.live_transcription_error.is_some()
                != previous.manifest.live_transcription_error.is_some()
            || next.manifest.speakers != previous.manifest.speakers
            || next.title() != previous.title()
            || next.warnings != previous.warnings
        {
            write_update(&mut out, next, prefix, tags)?;
        }
        previous = next.clone();
    }
    Ok(())
}

#[derive(Serialize)]
struct Update<'a> {
    version: u32,
    meeting: MeetingRow<'a>,
    live_transcription_failed: bool,
    replace_from: usize,
    entries: &'a [TranscriptEntry],
}

fn write_update(out: &mut impl Write, meeting: &Meeting, prefix: usize, tags: bool) -> Result<()> {
    let update = Update {
        version: 1,
        meeting: meeting_row(meeting, crate::desktop::events::now_ms(), tags),
        live_transcription_failed: meeting.manifest.live_transcription_error.is_some(),
        replace_from: prefix,
        entries: &meeting.entries[prefix..],
    };
    serde_json::to_writer(&mut *out, &update)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}
