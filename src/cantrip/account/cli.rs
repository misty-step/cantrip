use super::{execute, run};
use color_eyre::eyre::{Result, eyre};
use serde_json::Value;
use std::io::Read;

const HELP: &str = "cantrip account
  create [--stdin]             Create using a private invitation
  pair [--join | --qr]         Invite a device, or read its code from stdin
  key                          Create a sign-in key to keep in a password manager
  sign-in                      Join with that key, read from stdin
  approve FINGERPRINT          Only after comparing both screens
  status | devices | cancel    Check access or cancel pairing
  keys                         List shared providers, never their values
  keys share PROVIDER [--stdin]  Share a saved or piped key
  keys revoke PROVIDER         Stop sharing; rotate exposed keys at the provider
  send new|all|off             Choose which completed recordings to upload
  sync                         Share vocabulary, provider choices and notes now
  library [QUERY]              Search read-only shared notes
  audio NOTE_ID                Download an original WAV
  revoke DEVICE_ID             Remove a device and rotate account keys
  leave                        Forget access here, even offline
  destroy --confirm            Delete account data for every device

Providers: Gemini, OpenRouter. Add --json for structured output.";

fn input() -> Result<zeroize::Zeroizing<String>> {
    let mut value = zeroize::Zeroizing::new(String::new());
    std::io::stdin().take(8192).read_to_string(&mut value)?;
    Ok(value)
}
pub(crate) fn cli(args: &[String]) -> Result<()> {
    let json = args.iter().any(|a| a == "--json");
    let args = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect::<Vec<_>>();
    let mut out = match args.as_slice() {
        [] | ["help" | "--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        ["create", "--stdin"] => run("create", &input()?),
        ["pair", "--join"] | ["sign-in"] => run("pair", &input()?),
        ["pair", "--qr"] => run("pair", ""),
        ["devices" | "keys"] => run("status", ""),
        ["create" | "pair" | "key" | "status" | "sync" | "cancel" | "leave"] => run(args[0], ""),
        ["approve" | "send" | "revoke" | "audio", arg] => run(args[0], arg),
        ["destroy", "--confirm"] => run("destroy", ""),
        ["keys", "share", name, "--stdin"] => execute("share", name, Some(input()?.trim())),
        ["keys", "share", name] => run("share", name),
        ["keys", "revoke", name] => run("unshare", name),
        ["library"] | ["library", _] => {
            let query = args.get(1).copied().unwrap_or("").to_lowercase();
            let mut view = run("local", "").map_err(|e| eyre!(e))?;
            if let Some(notes) = view["library"].as_array_mut() {
                notes.retain(|n| n.to_string().to_lowercase().contains(&query));
            }
            Ok(view)
        }
        _ => return Err(eyre!("{HELP}")),
    }
    .map_err(|e| eyre!(e))?;
    if args[0] != "pair" {
        out.as_object_mut().unwrap().remove("code");
    }
    if args == ["pair", "--qr"]
        && !json
        && let Some(code) = out["code"].as_str()
    {
        let qr = qrcode::QrCode::new(code).map_err(|_| eyre!("Could not render code."))?;
        println!(
            "{}",
            qr.render::<qrcode::render::unicode::Dense1x2>()
                .dark_color(qrcode::render::unicode::Dense1x2::Light)
                .light_color(qrcode::render::unicode::Dense1x2::Dark)
                .build()
        );
    }
    if json {
        println!("{out}")
    } else {
        display(&out)
    }
    Ok(())
}
fn display(v: &Value) {
    if v["joining"] == true {
        println!("Waiting for approval.")
    } else if v["enrolled"] == true {
        for device in v["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let name = if device == v["signin"] {
                "Sign-in key".to_owned()
            } else {
                cantrip_account::device_label(device)
            };
            let here = if device == v["device"] {
                " (this device)"
            } else {
                ""
            };
            println!("{name}{here}  {device}");
        }
        let keys = v["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        println!(
            "Shared keys: {}\nShared words: {}\nSending: {} · Received: {}",
            if keys.is_empty() { "none" } else { &keys },
            v["words"],
            v["send"].as_str().unwrap_or("off"),
            v["received"]
        );
    } else {
        println!("Not connected.")
    }
    if let Some(code) = v["code"].as_str() {
        println!("Pairing code (5 minutes): {code}")
    }
    if let Some(key) = v["key"].as_str() {
        println!("Sign-in key, shown once. Anyone who has it can join: {key}")
    }
    if let Some(fp) = v["fingerprint"].as_str() {
        println!("Check both screens: {fp}")
    }
    if let Some(path) = v["path"].as_str() {
        println!("Saved: {path}")
    }
    if let Some(notes) = v["library"].as_array() {
        for note in notes {
            println!("{note}")
        }
    }
}
