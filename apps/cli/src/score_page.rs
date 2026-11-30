//! `piano score SEGMENT`: a page that engraves the score with Verovio, with
//! every bar numbered and the segment's bars highlighted.
//!
//! The page is one HTML file with the MusicXML inside. It loads the Verovio
//! toolkit (a pinned version) from a CDN, so it needs a connection the first
//! time it is opened.

use crate::pipeline::{self, Loaded};
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use store::Store;

pub const VEROVIO_URL: &str =
    "https://cdn.jsdelivr.net/npm/verovio@6.4.1/dist/verovio-toolkit-wasm.js";

pub struct Page {
    pub title: String,
    pub segment: String,
    pub details: String,
    pub xml: String,
    /// Written bar numbers to highlight.
    pub bars: Vec<String>,
    pub pdf_url: Option<String>,
    pub credit: Option<String>,
}

fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn html(p: &Page) -> String {
    let bars = serde_json::to_string(&p.bars).unwrap();
    let pdf = match &p.pdf_url {
        Some(u) => format!(r#" · <a href="{}">full edition (PDF)</a>"#, esc(u)),
        None => String::new(),
    };
    let credit = p
        .credit
        .as_ref()
        .map(|c| format!("<footer>{}</footer>", esc(c)))
        .unwrap_or_default();
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
  :root {{ --bg: #f4f1ea; --ink: #1f1d1a; --muted: #6b665d; --paper: #ffffff; --band: rgba(255, 196, 0, 0.30); --accent: #8a5a00; }}
  @media (prefers-color-scheme: dark) {{
    :root {{ --bg: #1c1b19; --ink: #ece8df; --muted: #a39d92; --accent: #f0b840; }}
  }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; background: var(--bg); color: var(--ink); font: 16px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }}
  header {{ max-width: 1100px; margin: 0 auto; padding: 24px 16px 8px; }}
  h1 {{ font-size: 1.35rem; margin: 0 0 4px; }}
  .segment {{ font-weight: 600; color: var(--accent); }}
  .details {{ color: var(--muted); font-size: 0.95rem; }}
  .details a {{ color: inherit; }}
  .key {{ display: inline-block; width: 0.9em; height: 0.9em; background: var(--band); border: 1px solid rgba(0,0,0,.15); vertical-align: -0.1em; margin-right: 4px; }}
  main {{ max-width: 1100px; margin: 8px auto 24px; padding: 0 16px; }}
  #score {{ background: var(--paper); border-radius: 6px; padding: 8px 0; min-height: 200px; overflow: hidden; color: #000; }}
  #score svg {{ display: block; max-width: 100%; height: auto; }}
  #score .band {{ fill: var(--band); }}
  #status {{ padding: 24px; color: #6b665d; }}
  footer {{ max-width: 1100px; margin: 0 auto 32px; padding: 0 16px; color: var(--muted); font-size: 0.8rem; }}
</style>
</head>
<body>
<header>
  <h1>{title}</h1>
  <div class="segment">{segment}</div>
  <div class="details"><span class="key"></span>highlighted bars are this segment · {details}{pdf}</div>
</header>
<main><div id="score"><div id="status">Engraving the score…</div></div></main>
{credit}
<script>
  function fail(msg) {{ document.getElementById("status").textContent = msg; }}
</script>
<script src="{verovio}" onerror="fail('Could not load the Verovio music engraver. It needs an internet connection the first time; try again when online.')"></script>
<script>
  const XML = new TextDecoder().decode(Uint8Array.from(atob("{xml}"), c => c.charCodeAt(0)));
  const BARS = new Set({bars});
  function start() {{
    const tk = new verovio.toolkit();
    const el = document.getElementById("score");
    let loaded = false, lastWidth = 0, scrolled = false;
    function render() {{
      const width = el.clientWidth;
      if (loaded && Math.abs(width - lastWidth) < 24) return;
      lastWidth = width;
      const scale = width < 640 ? 30 : 40;
      tk.setOptions({{
        scale, pageWidth: Math.round(width * 100 / scale), pageHeight: 60000, adjustPageHeight: true,
        breaks: "auto", header: "none", footer: "none", mnumInterval: 1,
        svgAdditionalAttribute: ["measure@n"],
        pageMarginLeft: 40, pageMarginRight: 40, pageMarginTop: 40, pageMarginBottom: 40,
      }});
      if (!loaded) {{
        if (!tk.loadData(XML)) {{ fail("Verovio could not read this score."); return; }}
        loaded = true;
      }} else {{
        tk.redoLayout();
      }}
      let svg = "";
      for (let p = 1; p <= tk.getPageCount(); p++) svg += tk.renderToSVG(p);
      el.innerHTML = svg;
      mark();
    }}
    function mark() {{
      let first = null;
      for (const m of el.querySelectorAll("g.measure[data-n]")) {{
        if (!BARS.has(m.getAttribute("data-n"))) continue;
        const b = m.getBBox();
        const r = document.createElementNS("http://www.w3.org/2000/svg", "rect");
        r.setAttribute("x", b.x); r.setAttribute("y", b.y - 60);
        r.setAttribute("width", b.width); r.setAttribute("height", b.height + 120);
        r.setAttribute("class", "band");
        m.insertBefore(r, m.firstChild);
        first = first || m;
      }}
      if (first && !scrolled) {{ first.scrollIntoView({{ block: "center" }}); scrolled = true; }}
    }}
    render();
    let t;
    addEventListener("resize", () => {{ clearTimeout(t); t = setTimeout(render, 200); }});
  }}
  if (typeof verovio !== "undefined") {{
    if (verovio.module.calledRun) start(); else verovio.module.onRuntimeInitialized = start;
  }}
</script>
</body>
</html>
"##,
        title = esc(&p.title),
        segment = esc(&p.segment),
        details = esc(&p.details),
        pdf = pdf,
        credit = credit,
        verovio = VEROVIO_URL,
        xml = base64(p.xml.as_bytes()),
        bars = bars,
    )
}

pub fn page_for(st: &Store, l: &Loaded) -> Result<Page> {
    let xml = st.score_xml(&l.row.score_revision)?;
    let mut bars: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    for u in l.segment.start..=l.segment.end {
        let m = l.score.unfolded[u].measure;
        if seen.insert(m) {
            bars.push(l.score.measure_label(m).to_string());
        }
    }
    let piece = crate::repertoire::find(&l.row.score_revision)?;
    let time = l.score.measures[l.score.unfolded[l.segment.start].measure].time;
    Ok(Page {
        title: l.score.title.clone(),
        segment: format!("Segment {}: {}", l.row.id, l.segment.describe(&l.score)),
        details: format!(
            "{}/{} · target {} quarter notes per minute · record it with: piano record {}",
            time.beats, time.beat_type, l.row.target_bpm, l.row.id
        ),
        xml,
        bars,
        pdf_url: piece.as_ref().and_then(|p| p.pdf_url.clone()),
        credit: piece.map(|p| format!("{} {}", p.licence, p.credit)),
    })
}

/// Write the page for a segment and open it.
pub fn show(
    st: &Store,
    segment: i64,
    dir: &Path,
    out: Option<&Path>,
    open: bool,
) -> Result<PathBuf> {
    let l = pipeline::load_segment(st, segment)?;
    let page = page_for(st, &l)?;
    let path = match out {
        Some(p) => p.to_path_buf(),
        None => dir.join(format!("segment-{segment}.html")),
    };
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    std::fs::write(&path, html(&page)).with_context(|| format!("writing {}", path.display()))?;
    println!("Score of segment {segment}: {}", path.display());
    if open && !open_in_browser(&path) {
        println!("Open that file in your browser.");
    }
    Ok(path)
}

fn open_in_browser(path: &Path) -> bool {
    use std::process::{Command, Stdio};
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    cmd.arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64("é<>".as_bytes()), "w6k8Pg==");
    }

    #[test]
    fn page_embeds_the_score_and_the_bars() {
        let p = Page {
            title: "A <b> & c".into(),
            segment: "Segment 1".into(),
            details: "3/4".into(),
            xml: "<score-partwise/>".into(),
            bars: vec!["5".into(), "6".into()],
            pdf_url: Some("https://example.org/x.pdf".into()),
            credit: None,
        };
        let h = html(&p);
        assert!(h.contains("<title>A &lt;b&gt; &amp; c</title>"));
        assert!(h.contains(&base64(b"<score-partwise/>")));
        assert!(h.contains(r#"new Set(["5","6"])"#));
        assert!(h.contains(VEROVIO_URL));
        assert!(h.contains("https://example.org/x.pdf"));
        assert!(!h.contains("{{"), "unformatted braces left in the page");
    }
}
