//! Offline, script-free snapshot. Inline the same mark, fonts and colors as
//! the website so an exported report never contacts a server.
use std::fmt::Write;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use super::{Groups, Report, Totals, utc_day};

const HEAD: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; font-src data:; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Cloud costs · Cantrip</title><style>
*{box-sizing:border-box}
body{max-width:74rem;margin:auto;padding:0 clamp(18px,5vw,72px) 3rem;background:var(--canvas);color:var(--ink);font:16px/1.45 "IBM Plex Sans",system-ui,sans-serif}
header,header span,.hero,footer{display:flex;align-items:center;justify-content:space-between;gap:.6rem}
header,footer,section,.hero{border-top:1px solid var(--line);padding-block:1.35rem}
header{border:0}header svg{width:34px;height:34px}
header span,h1,h2,.amount{font:400 2rem/1.05 "Instrument Serif",Georgia,serif;margin:0}
h1{font-size:clamp(2rem,4vw,3.25rem)}h2{margin-bottom:1rem}
.amount{font-size:clamp(3rem,8vw,6.4rem);letter-spacing:-.025em;overflow-wrap:anywhere;margin:.25rem 0;color:var(--accent-text)}
.hero{padding-block:clamp(1.5rem,4vw,3.5rem)}
.hero>div{min-width:0}
.hero svg{flex:0 1 42%;min-width:0;max-width:42%;color:var(--accent)}
.stats,.groups{display:grid;gap:0 clamp(2rem,4vw,4rem);grid-template-columns:repeat(2,minmax(0,1fr))}
.stats{grid-template-columns:repeat(4,1fr);gap:1rem;margin:0 0 1.6rem}
dt,small,p,footer,summary{color:var(--muted);font-size:.92rem}
dd,td,header small{font:400 .875rem/1.4 "IBM Plex Mono",monospace;font-variant-numeric:tabular-nums}
dd{margin:.25rem 0 0;font-size:1.15rem}
p{max-width:64ch;margin:.45rem 0}
.note{border-left:3px solid var(--accent);padding-left:1rem;margin:0 0 1.7rem}
table{width:100%;border-collapse:collapse}
th,td{text-align:right;padding:.65rem 0 .65rem .8rem;white-space:nowrap}
thead th{font-weight:400;color:var(--muted);font-size:.81rem}
th:first-child{text-align:left;min-width:6rem;padding-left:0;white-space:normal;overflow-wrap:anywhere;font-weight:400}
tbody tr{border-top:1px solid var(--line)}
tbody tr:hover{background:var(--surface)}
.track{display:block;margin-top:.35rem;height:5px;background:var(--line)}
.track i{display:block;height:100%;background:radial-gradient(circle,var(--accent) 1px,transparent 1.2px) 0 0/3px 3px}
.unknown{color:var(--muted);font:400 .9rem/1.4 "IBM Plex Sans",system-ui,sans-serif}
.scroll{overflow:auto}section{min-width:0}
.takes{min-width:42rem}.takes th:first-child{white-space:nowrap}
details{margin:1rem 0}summary{cursor:pointer;width:fit-content}summary:hover{color:var(--accent-text)}
pre{white-space:pre-wrap;overflow-wrap:anywhere;font-size:.78rem}
@media(max-width:960px){.groups{display:block}}
@media(max-width:640px){.hero svg{display:none}.stats{grid-template-columns:1fr 1fr}header small{font-size:.75rem}th,td{padding-left:.5rem}td{font-size:.8rem}}
@media print{section{break-inside:avoid}details:not([open]){display:none}.groups{display:block}}
"#;

fn assets(out: &mut String) {
    let roles: Value =
        serde_json::from_str(include_str!("../../../site/cantrip/manaburn/roles.json")).unwrap();
    for mode in ["light", "dark"] {
        if mode == "dark" {
            out.push_str("@media(prefers-color-scheme:dark){");
        }
        out.push_str(":root{");
        for name in [
            "canvas",
            "surface",
            "ink",
            "muted",
            "accent",
            "accent-text",
            "line",
        ] {
            let value = roles["palette"][mode][name].as_str().unwrap();
            write!(out, "--{name}:{value};").unwrap();
        }
        out.push_str(if mode == "dark" { "}}" } else { "}" });
    }
    for (family, data) in [
        (
            "Instrument Serif",
            include_bytes!(
                "../../../site/cantrip/manaburn/fonts/instrument-serif-latin-400-normal.woff2"
            )
            .as_slice(),
        ),
        (
            "IBM Plex Sans",
            include_bytes!(
                "../../../site/cantrip/manaburn/fonts/ibm-plex-sans-latin-400-normal.woff2"
            )
            .as_slice(),
        ),
        (
            "IBM Plex Mono",
            include_bytes!(
                "../../../site/cantrip/manaburn/fonts/ibm-plex-mono-latin-400-normal.woff2"
            )
            .as_slice(),
        ),
    ] {
        write!(out, "@font-face{{font-family:'{family}';src:url(data:font/woff2;base64,{}) format('woff2')}}", STANDARD.encode(data)).unwrap();
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn amount(cost: Option<f64>) -> String {
    let Some(usd) = cost else {
        return "<span class=unknown>Unknown</span>".into();
    };
    if usd > 0.0 && usd < 1e-8 {
        return "&lt;$0.00000001".into();
    }
    let mut value = format!("${usd:.8}");
    while value.ends_with('0')
        && !value.ends_with(".00")
        && value.split('.').next_back().unwrap().len() > 2
    {
        value.pop();
    }
    value
}

fn mean(t: &Totals) -> String {
    let priced = t.attempts - t.unpriced;
    amount(t.usage.reported_usd.map(|cost| cost / priced as f64))
}

fn rows(out: &mut String, title: &str, key: &str, group: &Groups, total: &Totals) {
    if group.is_empty() {
        return;
    }
    write!(out, "<section><h2>{title}</h2><div class=scroll><table><thead><tr><th>{key}</th><th>USD</th><th>Per priced call</th><th>Priced / all</th></tr></thead><tbody>").unwrap();
    for (label, t) in group.iter().rev() {
        let label = match label.as_str() {
            "cli" => "CLI",
            "desktop" => "Desktop",
            "eval" => "Evals",
            "clean" => "Clean",
            "elevate" => "Elevate",
            "editing" => "Editing",
            "speech" => "Speech",
            "gemini" => "Gemini",
            "openrouter" => "OpenRouter",
            other => other,
        };
        write!(out, "<tr><th scope=row>{}", escape(label)).unwrap();
        if let (Some(cost), Some(sum)) = (t.usage.reported_usd, total.usage.reported_usd)
            && sum > 0.0
        {
            write!(
                out,
                "<span class=track aria-hidden=true><i style=\"width:{:.3}%\"></i></span>",
                100.0 * (cost / sum)
            )
            .unwrap();
        }
        write!(
            out,
            "</th><td>{}</td><td>{}</td><td>{} / {}</td></tr>",
            amount(t.usage.reported_usd),
            mean(t),
            t.attempts - t.unpriced,
            t.attempts
        )
        .unwrap();
    }
    out.push_str("</tbody></table></div></section>");
}

fn recent(out: &mut String, report: &Report) {
    if report.by_take.is_empty() {
        return;
    }
    out.push_str("<section><h2>Recent takes</h2><div class=scroll><table class=takes><thead><tr><th>Started (UTC)</th><th>Speech</th><th>Clean</th><th>Elevate</th><th>USD</th><th>Priced / all</th><th>Failed</th></tr></thead><tbody>");
    for (id, take) in report.by_take.iter().rev().take(10) {
        let Some(ms) = id.split('-').next().and_then(|t| t.parse::<u64>().ok()) else {
            continue;
        };
        write!(
            out,
            "<tr><th scope=row>{} {:02}:{:02}:{:02}</th>",
            utc_day(ms),
            ms / 3_600_000 % 24,
            ms / 60_000 % 60,
            ms / 1000 % 60
        )
        .unwrap();
        for stage in ["speech", "clean", "elevate"] {
            let cost = take
                .by_stage
                .get(stage)
                .map_or_else(|| "—".into(), |s| amount(s.usage.reported_usd));
            write!(out, "<td>{cost}</td>").unwrap();
        }
        let t = &take.total;
        write!(
            out,
            "<td>{}</td><td>{} / {}</td><td>{}</td></tr>",
            amount(t.usage.reported_usd),
            t.attempts - t.unpriced,
            t.attempts,
            t.failed
        )
        .unwrap();
    }
    out.push_str("</tbody></table></div><p>A dash means there was no recorded cloud call for that stage. Retries count toward the same take.</p></section>");
}

pub(super) fn render(report: &Report) -> String {
    let mut out = String::from(HEAD);
    assets(&mut out);
    out.push_str("</style></head><body><header><span>");
    out.push_str(include_str!("../../../site/cantrip/mark.svg"));
    out.push_str("Cantrip</span><small>");
    if let Some(last) = report.by_day_utc.keys().next_back() {
        write!(out, "Through {last} UTC").unwrap();
    }
    out.push_str("</small></header><main><div class=hero><div><h1>Cloud costs</h1>");
    let t = &report.total;
    if t.attempts == 0 {
        out.push_str("<p>No cloud calls recorded yet. New speech and editing requests appear here when archive saving is on.</p>");
    } else {
        let headline = t
            .usage
            .reported_usd
            .map_or_else(|| "Unknown".into(), |v| amount(Some(v)));
        write!(
            out,
            "<div class=amount>{headline}</div><p>USD reported by providers on this device</p>"
        )
        .unwrap();
    }
    out.push_str("</div><svg aria-hidden=true viewBox=\"0 0 384 128\" fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\">");
    for i in 0..24 {
        write!(out,"<path d=\"M4 64 C108 {} 122 {} 194 64 S286 {} 380 64\" stroke-dasharray=\".4 {}\" stroke-width=\"1.5\"/>",112-i*6,16+i*6,110-i*5,2+i%5).unwrap();
    }
    out.push_str("</svg></div>");
    if t.attempts > 0 {
        write!(out,"<dl class=stats><div><dt>Calls with prices</dt><dd>{} / {}</dd></div><div><dt>Per priced call</dt><dd>{}</dd></div><div><dt>Unpriced</dt><dd>{}</dd></div><div><dt>Failed</dt><dd>{}</dd></div></dl>",t.attempts-t.unpriced,t.attempts,mean(t),t.unpriced,t.failed).unwrap();
        if t.unpriced > 0 {
            out.push_str("<p class=note>Some calls have no price. The total and averages include only reported charges. Direct Gemini calls can report tokens without a price.</p>");
        }
        out.push_str("<div class=groups>");
        rows(&mut out, "Edit modes", "Mode", &report.by_mode, t);
        rows(&mut out, "Sources", "Source", &report.by_source, t);
        rows(&mut out, "Providers", "Service", &report.by_provider, t);
        rows(&mut out, "Processing", "Stage", &report.by_module, t);
        out.push_str("</div>");
        rows(&mut out, "Models", "Requested model", &report.by_model, t);
        recent(&mut out, report);
        rows(&mut out, "Daily costs", "Day (UTC)", &report.by_day_utc, t);
    }
    if report.skipped_lines > 0 {
        write!(
            out,
            "<p class=note>Skipped {} unreadable receipts.</p>",
            report.skipped_lines
        )
        .unwrap();
    }
    out.push_str("</main><footer>Cantrip · Misty Step</footer><details><summary>Font licenses</summary><pre>");
    out.push_str(&escape(include_str!(
        "../../../site/cantrip/manaburn/fonts/OFL-InstrumentSerif.txt"
    )));
    out.push_str(&escape(include_str!(
        "../../../site/cantrip/manaburn/fonts/OFL-IBMPlex.txt"
    )));
    out.push_str("</pre></details></body></html>");
    out
}

#[cfg(test)]
mod tests {
    use super::super::{PostProcMode, Provider, Request, Source};
    use super::*;

    #[test]
    fn html_is_offline_and_distinguishes_unknown_from_free() {
        let mut report = Report::default();
        assert!(render(&report).contains("No cloud calls recorded"));
        let scope = Some((Source::Eval, [12, 3, 0]));
        let speech = Request::for_scope(None, scope);
        report.add(&speech.receipt(
            Provider::Gemini,
            "example",
            200,
            r#"{"text":"hidden-reply"}"#,
            true,
        ));
        let unknown = render(&report);
        assert!(unknown.contains("Unknown"));
        assert!(!unknown.contains("$0.00"));
        let edit = Request {
            mode: Some(PostProcMode::Clean),
            ..speech
        };
        for cost in ["0.125", "0.25", "0"] {
            let body = format!(r#"{{"usage":{{"cost":{cost}}}}}"#);
            report.add(&edit.receipt(Provider::OpenRouter, "example/model", 200, &body, true));
        }
        let page = render(&report);
        for term in [
            "$0.375",
            "$0.125",
            "3 / 4",
            "Evals",
            "Clean",
            "Recent takes",
            "data:font/woff2",
            "default-src 'none'",
        ] {
            assert!(page.contains(term), "{term}");
        }
        for term in [
            "hidden-reply",
            "<script",
            "src=\"http",
            "href=\"http",
            "12-3-0",
        ] {
            assert!(!page.contains(term), "{term}");
        }
        assert_eq!(amount(Some(0.0)), "$0.00");
        assert_eq!(escape("<x>&"), "&lt;x&gt;&amp;");
    }
}
