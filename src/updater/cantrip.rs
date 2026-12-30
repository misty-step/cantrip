//! Cantrip uses the desktop updater's wake, status and shutdown mechanism,
//! never the Hex channel protocol. Only verified master builds are eligible.
mod feed;
mod install;

use super::{Phase, Shared, lock, wait};
use crate::control::{ControlCommand, ControlReply, ControlRequest};
use color_eyre::eyre::{Result, bail, ensure};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub(super) fn enabled() -> bool {
    !cfg!(any(test, debug_assertions, hex_x86_ivybridge))
        && cfg!(any(
            all(target_os = "linux", target_arch = "x86_64"),
            all(target_os = "macos", target_arch = "aarch64")
        ))
        && !crate::app_paths::is_local_build()
        && option_env!("HEX_TEST_BUILD") != Some("1")
        && !super::updates_off_by_env()
        && !super::managed_by_policy()
        && std::env::var("CANTRIP_DISABLE_UPDATES").as_deref() != Ok("1")
}

pub(crate) fn cli() -> Result<()> {
    if let crate::local_api::Discovered::Live(_) = crate::local_api::discover()? {
        let response =
            crate::local_api::call_control(&ControlRequest::new(ControlCommand::CheckForUpdates))?;
        match response.reply {
            ControlReply::Done { .. } => println!(
                "Checking for Cantrip updates; any verified update will restart when idle."
            ),
            ControlReply::Error { message, .. } => bail!("{message}"),
            _ => bail!("Unexpected response to update request"),
        }
        return Ok(());
    }
    ensure!(
        enabled(),
        "Updates require a supported release installation with updates enabled"
    );
    let Some(package) = feed::latest()? else {
        println!("Cantrip {} is current", crate::VERSION);
        return Ok(());
    };
    let staged = install::stage(&package, &AtomicBool::new(false))?;
    // A desktop may have launched while we downloaded. Never swap under it.
    #[cfg(target_os = "linux")]
    let _service = crate::desktop::instance::acquire("service")?;
    let _listener = crate::desktop::instance::acquire("listener")?;
    staged.activate(false)?;
    println!("Installed Cantrip {}", package.version);
    Ok(())
}

pub(super) fn run(shared: &Shared) {
    let mut delay = super::STARTUP_DELAY;
    while !wait(shared, delay) {
        {
            let mut core = lock(&shared.core);
            core.begin_check();
            core.last_check = Some(("stable".into(), std::time::Instant::now()));
        }
        match check(shared) {
            Ok(true) => {
                lock(&shared.core).phase = Phase::Applied;
                crate::SHUTDOWN.store(true, Ordering::Release);
                return;
            }
            Ok(false) => {
                lock(&shared.core).phase = Phase::Idle;
                delay = Duration::from_secs(4 * 3600);
            }
            Err(error) => {
                tracing::error!(error=%format!("{error:#}"),"Cantrip update failed; retrying in 15 minutes");
                lock(&shared.core).phase = Phase::Error;
                delay = Duration::from_secs(900);
            }
        }
    }
}

fn check(shared: &Shared) -> Result<bool> {
    let Some(package) = feed::latest()? else {
        return Ok(false);
    };
    lock(&shared.core).phase = Phase::Downloading;
    let staged = install::stage(&package, &shared.canceled)?;
    tracing::info!(version=%package.version,"Verified Cantrip update; waiting for idle");
    super::idle::install(&shared.canceled, || staged.activate(true))?;
    Ok(true)
}
