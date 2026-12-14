//! Extensible NLE (Non-Linear Editor) compatibility layer.
//!
//! Provides a unified `NleAdapter` abstraction so OrangeLink can send assets
//! and marked subclips directly to editing timelines. Premiere Pro is the first
//! full adapter (via a local inbox bridge + bundled CEP/ExtendScript panel),
//! while DaVinci Resolve, After Effects, CapCut, and Generic FCP7 XML plug into
//! the same request/adapter pipeline.

use crate::{
    library::Library,
    model::{Clip, Item, MediaKind},
};
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

/// Supported NLE targets for the compatibility layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NleKind {
    #[default]
    PremierePro,
    DavinciResolve,
    AfterEffects,
    CapCut,
    GenericXml,
}

impl NleKind {
    pub const ALL: [NleKind; 5] = [
        NleKind::PremierePro,
        NleKind::DavinciResolve,
        NleKind::AfterEffects,
        NleKind::CapCut,
        NleKind::GenericXml,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NleKind::PremierePro => "Premiere Pro",
            NleKind::DavinciResolve => "DaVinci Resolve",
            NleKind::AfterEffects => "After Effects",
            NleKind::CapCut => "CapCut / 剪映",
            NleKind::GenericXml => t!("通用剪輯 XML (FCP7)"),
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            NleKind::PremierePro => "premiere",
            NleKind::DavinciResolve => "resolve",
            NleKind::AfterEffects => "after_effects",
            NleKind::CapCut => "capcut",
            NleKind::GenericXml => "fcp7_xml",
        }
    }
}

/// How an NLE adapter should place incoming clips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsertMode {
    /// Insert at the current timeline playhead.
    #[default]
    AtPlayhead,
    /// Append sequentially to the end of the active timeline.
    AppendToTimeline,
    /// Import into the OrangeLink bin without touching the timeline.
    ImportToBin,
}

impl InsertMode {
    pub const ALL: [InsertMode; 3] = [InsertMode::AtPlayhead, InsertMode::AppendToTimeline, InsertMode::ImportToBin];

    pub fn label(self) -> &'static str {
        match self {
            InsertMode::AtPlayhead => t!("插入到播放頭位置"),
            InsertMode::AppendToTimeline => t!("附加到時間軸結尾"),
            InsertMode::ImportToBin => t!("僅匯入到素材箱（Bin）"),
        }
    }
}

/// Capabilities advertised by an `NleAdapter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NleCapabilities {
    pub direct_timeline_bridge: bool,
    pub subclip_in_out: bool,
    pub xml_sequence: bool,
}

/// A single asset or marked clip prepared for NLE handoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NleClipPayload {
    pub item_id: String,
    pub name: String,
    pub path: String,
    pub kind: String,
    pub fps: Option<f64>,
    pub duration: Option<f64>,
    pub in_sec: Option<f64>,
    pub out_sec: Option<f64>,
    pub label: Option<String>,
}

impl NleClipPayload {
    pub fn from_item(lib: &Library, it: &Item) -> Self {
        Self {
            item_id: it.id.clone(),
            name: it.name.clone(),
            path: clean_path_str(&lib.file_path(it)),
            kind: match it.kind {
                MediaKind::Image => "image",
                MediaKind::Video => "video",
                MediaKind::Audio => "audio",
                MediaKind::Other => "other",
            }
            .to_string(),
            fps: it.fps,
            duration: it.duration,
            in_sec: None,
            out_sec: None,
            label: None,
        }
    }

    pub fn from_clip(lib: &Library, it: &Item, clip: &Clip) -> Self {
        let mut payload = Self::from_item(lib, it);
        payload.in_sec = Some(clip.start);
        payload.out_sec = Some(clip.end);
        payload.label = Some(clip.name.clone());
        payload
    }
}

/// Versioned handoff request written to the NLE bridge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NleRequest {
    pub schema_version: u32,
    pub id: String,
    pub created_at_ms: i64,
    pub target: NleKind,
    pub mode: InsertMode,
    pub sequence_name: String,
    pub clips: Vec<NleClipPayload>,
}

impl NleRequest {
    pub fn new(target: NleKind, mode: InsertMode, sequence_name: impl Into<String>, clips: Vec<NleClipPayload>) -> Self {
        Self {
            schema_version: 1,
            id: crate::model::new_id(),
            created_at_ms: crate::model::now_ms(),
            target,
            mode,
            sequence_name: sequence_name.into(),
            clips,
        }
    }
}

/// Outcome of dispatching an `NleRequest` through an adapter.
#[derive(Clone, Debug)]
pub struct DispatchResult {
    pub target: NleKind,
    pub clip_count: usize,
    /// Path to the queued bridge JSON command (when applicable).
    pub bridge_job: Option<PathBuf>,
    /// Path to an auxiliary artifact (e.g. `.jsx` or `.xml`) generated alongside.
    pub artifact: Option<PathBuf>,
}

/// Common interface implemented by every NLE backend.
pub trait NleAdapter {
    fn kind(&self) -> NleKind;
    fn capabilities(&self) -> NleCapabilities;
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String>;
}

/// Returns the adapter for the requested NLE.
pub fn adapter_for(kind: NleKind) -> Box<dyn NleAdapter> {
    match kind {
        NleKind::PremierePro => Box::new(PremiereProAdapter),
        NleKind::DavinciResolve => Box::new(DavinciResolveAdapter),
        NleKind::AfterEffects => Box::new(AfterEffectsAdapter),
        NleKind::CapCut => Box::new(CapCutAdapter),
        NleKind::GenericXml => Box::new(GenericXmlAdapter),
    }
}

fn app_data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("OrangeLink")
}

/// Root directory for NLE bridge queues: `%APPDATA%\OrangeLink\nle-bridge`.
pub fn bridge_dir() -> PathBuf {
    app_data_dir().join("nle-bridge")
}

/// Dispatches `req` through its target adapter using the default bridge directory.
pub fn send_request(req: &NleRequest) -> Result<DispatchResult, String> {
    if req.clips.is_empty() {
        return Err(t!("沒有可傳送到剪輯軟體的素材").to_string());
    }
    let dir = bridge_dir();
    adapter_for(req.target).dispatch(req, &dir)
}

fn clean_path_str(path: &Path) -> String {
    let raw = path.to_string_lossy();
    match raw.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string(),
    }
}

/// Atomic file write: write to sibling `.tmp` then rename so watchers never see half-written JSON/XML.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("{}.tmp", crate::model::new_id()));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

fn queue_inbox_json(req: &NleRequest, bridge_dir: &Path) -> Result<PathBuf, String> {
    let path = bridge_dir.join("inbox").join(format!("{}-{}.json", req.target.slug(), req.id));
    let json = serde_json::to_vec_pretty(req).map_err(|e| e.to_string())?;
    write_atomic(&path, &json)?;
    Ok(path)
}

fn escape_js_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn escape_xml(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn path_to_file_url(raw: &str) -> String {
    let s = raw.replace('\\', "/");
    let (mut out, rest) = match s.strip_prefix("//") {
        Some(unc) => {
            let (host, rest) = unc.split_once('/').unwrap_or((unc, ""));
            (format!("file://{host}/"), rest.to_string())
        }
        None => ("file://localhost/".to_string(), s.trim_start_matches('/').to_string()),
    };
    for b in rest.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else if b == b':' {
            out.push_str("%3a");
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Generates a lightweight FCP7 xmeml sequence for `req` (compatible with Premiere Pro,
/// DaVinci Resolve, and Final Cut Pro).
pub fn build_fcp7_xml(req: &NleRequest) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE xmeml>\n<xmeml version=\"4\">\n<sequence id=\"orangelink-seq\">\n",
    );
    let _ = writeln!(out, "  <name>{}</name>", escape_xml(&req.sequence_name));
    out.push_str("  <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>\n  <media>\n    <video>\n      <track>\n");
    let mut cursor: u64 = 0;
    for (idx, clip) in req.clips.iter().enumerate() {
        let fps = clip.fps.unwrap_or(30.0).max(1.0);
        let tb = fps.round().max(1.0) as u32;
        let total = ((clip.duration.unwrap_or(5.0) * fps).round() as u64).max(1);
        let in_f = clip.in_sec.map(|s| (s * fps).round() as u64).unwrap_or(0);
        let out_f = clip.out_sec.map(|s| (s * fps).round() as u64).unwrap_or(total).max(in_f + 1);
        let len = out_f - in_f;
        let title = clip.label.as_deref().unwrap_or(&clip.name);
        let url = path_to_file_url(&clip.path);
        let _ = writeln!(
            out,
            "        <clipitem id=\"clip-{idx}\"><name>{}</name><rate><timebase>{tb}</timebase><ntsc>FALSE</ntsc></rate>\
             <start>{cursor}</start><end>{}</end><in>{in_f}</in><out>{out_f}</out>\
             <file id=\"file-{idx}\"><name>{}</name><pathurl>{}</pathurl></file></clipitem>",
            escape_xml(title),
            cursor + len,
            escape_xml(&clip.name),
            escape_xml(&url),
        );
        cursor += len;
    }
    out.push_str("      </track>\n    </video>\n  </media>\n</sequence>\n</xmeml>\n");
    out
}

/// Generates an ExtendScript snippet for Premiere Pro that imports and inserts `req.clips`.
pub fn build_premiere_jsx(req: &NleRequest) -> String {
    let mut out = String::from("// Auto-generated by OrangeLink NLE Bridge (Premiere Pro)\n(function () {\n  if (!app || !app.project) return;\n  var bin = app.project.rootItem.createBin(\"OrangeLink\");\n  var seq = app.project.activeSequence;\n  var paths = [\n");
    for clip in &req.clips {
        let _ = writeln!(out, "    \"{}\",", escape_js_string(&clip.path));
    }
    let mode = match req.mode {
        InsertMode::AtPlayhead => "playhead",
        InsertMode::AppendToTimeline => "append",
        InsertMode::ImportToBin => "bin",
    };
    let _ = writeln!(
        out,
        "  ];\n  app.project.importFiles(paths, true, bin, false);\n  if (\"{mode}\" === \"bin\" || !seq) return;\n  var vTrack = seq.videoTracks[0];\n  var pos = (\"{mode}\" === \"playhead\") ? seq.getPlayerPosition() : seq.end;\n  for (var i = 0; i < bin.children.numItems; i++) {{\n    var item = bin.children[i];\n    vTrack.insertClip(item, pos);\n  }}\n}})();\n"
    );
    out
}

/// Generates an ExtendScript snippet for After Effects that imports footage and adds layers.
pub fn build_after_effects_jsx(req: &NleRequest) -> String {
    let mut out = String::from("// Auto-generated by OrangeLink NLE Bridge (After Effects)\n(function () {\n  if (!app || !app.project) return;\n  app.beginUndoGroup(\"OrangeLink Import\");\n  var comp = app.project.activeItem;\n");
    for clip in &req.clips {
        let escaped = escape_js_string(&clip.path);
        let _ = writeln!(out, "  var f = new ImportOptions(new File(\"{escaped}\"));");
        let _ = writeln!(out, "  var footage = app.project.importFile(f);");
        if req.mode != InsertMode::ImportToBin {
            out.push_str("  if (comp && comp instanceof CompItem) {\n    var layer = comp.layers.add(footage);\n");
            if let Some(i) = clip.in_sec {
                let _ = writeln!(out, "    layer.inPoint = {i:.3};");
            }
            if let Some(o) = clip.out_sec {
                let _ = writeln!(out, "    layer.outPoint = {o:.3};");
            }
            out.push_str("  }\n");
        }
    }
    out.push_str("  app.endUndoGroup();\n})();\n");
    out
}

struct PremiereProAdapter;
impl NleAdapter for PremiereProAdapter {
    fn kind(&self) -> NleKind {
        NleKind::PremierePro
    }
    fn capabilities(&self) -> NleCapabilities {
        NleCapabilities { direct_timeline_bridge: true, subclip_in_out: true, xml_sequence: true }
    }
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String> {
        let bridge_job = queue_inbox_json(req, bridge_dir)?;
        let jsx_path = bridge_dir.join("outbox").join(format!("premiere-{}.jsx", req.id));
        write_atomic(&jsx_path, build_premiere_jsx(req).as_bytes())?;
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: Some(jsx_path) })
    }
}

struct DavinciResolveAdapter;
impl NleAdapter for DavinciResolveAdapter {
    fn kind(&self) -> NleKind {
        NleKind::DavinciResolve
    }
    fn capabilities(&self) -> NleCapabilities {
        NleCapabilities { direct_timeline_bridge: false, subclip_in_out: true, xml_sequence: true }
    }
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String> {
        let bridge_job = queue_inbox_json(req, bridge_dir)?;
        let xml_path = bridge_dir.join("outbox").join(format!("resolve-{}.xml", req.id));
        write_atomic(&xml_path, build_fcp7_xml(req).as_bytes())?;
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: Some(xml_path) })
    }
}

struct AfterEffectsAdapter;
impl NleAdapter for AfterEffectsAdapter {
    fn kind(&self) -> NleKind {
        NleKind::AfterEffects
    }
    fn capabilities(&self) -> NleCapabilities {
        NleCapabilities { direct_timeline_bridge: true, subclip_in_out: true, xml_sequence: false }
    }
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String> {
        let bridge_job = queue_inbox_json(req, bridge_dir)?;
        let jsx_path = bridge_dir.join("outbox").join(format!("ae-{}.jsx", req.id));
        write_atomic(&jsx_path, build_after_effects_jsx(req).as_bytes())?;
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: Some(jsx_path) })
    }
}

struct CapCutAdapter;
impl NleAdapter for CapCutAdapter {
    fn kind(&self) -> NleKind {
        NleKind::CapCut
    }
    fn capabilities(&self) -> NleCapabilities {
        NleCapabilities { direct_timeline_bridge: false, subclip_in_out: true, xml_sequence: false }
    }
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String> {
        let bridge_job = queue_inbox_json(req, bridge_dir)?;
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: None })
    }
}

struct GenericXmlAdapter;
impl NleAdapter for GenericXmlAdapter {
    fn kind(&self) -> NleKind {
        NleKind::GenericXml
    }
    fn capabilities(&self) -> NleCapabilities {
        NleCapabilities { direct_timeline_bridge: false, subclip_in_out: true, xml_sequence: true }
    }
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String> {
        let xml_path = bridge_dir.join("outbox").join(format!("sequence-{}.xml", req.id));
        write_atomic(&xml_path, build_fcp7_xml(req).as_bytes())?;
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: None, artifact: Some(xml_path) })
    }
}

/// Writes the bundled Premiere Pro CEP extension (`com.orangelink.nlebridge`)
/// into `%APPDATA%\OrangeLink\premiere-cep\com.orangelink.nlebridge\` so users
/// can install it into Adobe's CEP extensions folder with one copy.
pub fn write_premiere_cep_extension() -> Result<PathBuf, String> {
    write_premiere_cep_extension_into(&app_data_dir().join("premiere-cep").join("com.orangelink.nlebridge"))
}

pub fn write_premiere_cep_extension_into(root: &Path) -> Result<PathBuf, String> {
    let manifest = r#"<?xml version="1.0" encoding="UTF-8"?>
<ExtensionManifest Version="7.0" ExtensionBundleId="com.orangelink.nlebridge" ExtensionBundleVersion="1.0.0" ExtensionBundleName="OrangeLink NLE Bridge">
  <ExtensionList>
    <Extension Id="com.orangelink.nlebridge.panel" Version="1.0.0" />
  </ExtensionList>
  <ExecutionEnvironment>
    <HostList>
      <Host Name="PPRO" Version="[13.0,99.9]" />
    </HostList>
    <LocaleList>
      <Locale Code="All" />
    </LocaleList>
    <RequiredRuntimeList>
      <RequiredRuntime Name="CSXS" Version="9.0" />
    </RequiredRuntimeList>
  </ExecutionEnvironment>
  <DispatchInfoList>
    <Extension Id="com.orangelink.nlebridge.panel">
      <DispatchInfo>
        <Resources>
          <MainPath>./index.html</MainPath>
          <ScriptPath>./jsx/orangelink_bridge.jsx</ScriptPath>
          <CEFCommandLine>
            <Parameter>--enable-nodejs</Parameter>
          </CEFCommandLine>
        </Resources>
        <Lifecycle>
          <AutoVisible>true</AutoVisible>
        </Lifecycle>
        <UI>
          <Type>Panel</Type>
          <Menu>OrangeLink Bridge</Menu>
          <Geometry>
            <Size><Height>220</Height><Width>320</Width></Size>
          </Geometry>
        </UI>
      </DispatchInfo>
    </Extension>
  </DispatchInfoList>
</ExtensionManifest>
"#;

    let html = r#"<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <title>OrangeLink NLE Bridge</title>
  <style>
    body { background: #1e1e1e; color: #ececec; font-family: "Segoe UI", sans-serif; margin: 12px; font-size: 13px; }
    h3 { margin: 0 0 8px 0; color: #f2994a; }
    #status { color: #b5b5b5; margin-bottom: 8px; }
    #log { background: #141414; border: 1px solid #333; padding: 8px; height: 110px; overflow: auto; font-family: Consolas, monospace; font-size: 11px; }
  </style>
</head>
<body>
  <h3>OrangeLink NLE Bridge</h3>
  <div id="status">Watching OrangeLink inbox…</div>
  <div id="log"></div>
  <script src="./main.js"></script>
</body>
</html>
"#;

    let main_js = r#"/* OrangeLink Premiere Pro CEP Bridge Panel */
(function () {
  var fs = require("fs");
  var path = require("path");
  var appData = process.env.APPDATA || "";
  var bridgeRoot = path.join(appData, "OrangeLink", "nle-bridge");
  var inboxDir = path.join(bridgeRoot, "inbox");
  var doneDir = path.join(bridgeRoot, "processed");
  var logEl = document.getElementById("log");
  var statusEl = document.getElementById("status");

  function log(msg) {
    var line = document.createElement("div");
    line.textContent = "[" + new Date().toLocaleTimeString() + "] " + msg;
    logEl.appendChild(line);
    logEl.scrollTop = logEl.scrollHeight;
  }

  function evalExtendScript(script, cb) {
    if (window.__adobe_cep__ && window.__adobe_cep__.evalScript) {
      window.__adobe_cep__.evalScript(script, cb || function () {});
    }
  }

  function poll() {
    try {
      if (!fs.existsSync(inboxDir)) return;
      var files = fs.readdirSync(inboxDir).filter(function (f) {
        return f.indexOf("premiere-") === 0 && f.slice(-5) === ".json";
      });
      files.sort();
      files.forEach(function (file) {
        var full = path.join(inboxDir, file);
        var raw = fs.readFileSync(full, "utf8");
        var escaped = JSON.stringify(raw);
        evalExtendScript("OrangeLink_ProcessRequest(" + escaped + ")", function (res) {
          log(file + " -> " + (res || "ok"));
          statusEl.textContent = "Last import: " + file;
        });
        fs.mkdirSync(doneDir, { recursive: true });
        fs.renameSync(full, path.join(doneDir, file));
      });
    } catch (err) {
      log("Error: " + err.message);
    }
  }

  setInterval(poll, 800);
  log("Bridge ready: " + inboxDir);
})();
"#;

    let jsx = r#"/* OrangeLink ExtendScript helper for Premiere Pro */
function OrangeLink_FindOrCreateBin(name) {
  var root = app.project.rootItem;
  for (var i = 0; i < root.children.numItems; i++) {
    var child = root.children[i];
    if (child.type === ProjectItemType.BIN && child.name === name) {
      return child;
    }
  }
  return root.createBin(name);
}

function OrangeLink_ProcessRequest(jsonText) {
  if (!app || !app.project) return "no-project";
  var req = JSON.parse(jsonText);
  if (!req || !req.clips || !req.clips.length) return "empty";
  var bin = OrangeLink_FindOrCreateBin("OrangeLink");
  var seq = app.project.activeSequence;
  var paths = [];
  for (var i = 0; i < req.clips.length; i++) {
    paths.push(req.clips[i].path);
  }
  app.project.importFiles(paths, true, bin, false);
  if (req.mode === "ImportToBin" || !seq) {
    return "imported:" + paths.length;
  }
  var vTrack = seq.videoTracks[0];
  var aTrack = seq.audioTracks[0];
  var cursor = (req.mode === "AtPlayhead") ? seq.getPlayerPosition().seconds : Number(seq.end) / 254016000000.0;
  var inserted = 0;
  for (var j = 0; j < req.clips.length; j++) {
    var c = req.clips[j];
    var targetItem = null;
    for (var k = bin.children.numItems - 1; k >= 0; k--) {
      var candidate = bin.children[k];
      if (candidate.getMediaPath && candidate.getMediaPath().toLowerCase() === c.path.toLowerCase()) {
        targetItem = candidate;
        break;
      }
    }
    if (!targetItem) continue;
    if (c.in_sec !== null && c.in_sec !== undefined) {
      targetItem.setInPoint(c.in_sec, 4);
    }
    if (c.out_sec !== null && c.out_sec !== undefined) {
      targetItem.setOutPoint(c.out_sec, 4);
    }
    if (c.kind === "audio" && aTrack) {
      aTrack.insertClip(targetItem, cursor);
    } else if (vTrack) {
      vTrack.insertClip(targetItem, cursor);
    }
    inserted++;
  }
  return "inserted:" + inserted;
}
"#;

    let readme = "OrangeLink Premiere Pro CEP Bridge\r\n\
==================================\r\n\
1. Copy the entire `com.orangelink.nlebridge` folder into:\r\n\
   %APPDATA%\\Adobe\\CEP\\extensions\\com.orangelink.nlebridge\r\n\
2. Enable CEP PlayerDebugMode in Registry (HKCU\\Software\\Adobe\\CSXS.11 -> PlayerDebugMode = \"1\").\r\n\
3. Restart Premiere Pro and open: Window -> Extensions -> OrangeLink Bridge.\r\n\
4. In OrangeLink, right-click any asset or marked clip and choose \"傳送到 Premiere Pro\".\r\n";

    write_atomic(&root.join("CSXS").join("manifest.xml"), manifest.as_bytes())?;
    write_atomic(&root.join("index.html"), html.as_bytes())?;
    write_atomic(&root.join("main.js"), main_js.as_bytes())?;
    write_atomic(&root.join("jsx").join("orangelink_bridge.jsx"), jsx.as_bytes())?;
    write_atomic(&root.join("README.txt"), readme.as_bytes())?;
    Ok(root.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_clip(path: &str, in_sec: Option<f64>, out_sec: Option<f64>) -> NleClipPayload {
        NleClipPayload {
            item_id: "item1".into(),
            name: "clip_a.mp4".into(),
            path: path.into(),
            kind: "video".into(),
            fps: Some(30.0),
            duration: Some(12.0),
            in_sec,
            out_sec,
            label: Some("高光片段".into()),
        }
    }

    #[test]
    fn all_nle_kinds_resolve_to_matching_adapter() {
        for kind in NleKind::ALL {
            let adapter = adapter_for(kind);
            assert_eq!(adapter.kind(), kind);
            let _ = adapter.capabilities();
        }
    }

    #[test]
    fn premiere_adapter_queues_atomic_json_and_jsx() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-ppro-{}", crate::model::new_id()));
        let req = NleRequest::new(
            NleKind::PremierePro,
            InsertMode::AtPlayhead,
            "OrangeLink",
            vec![sample_clip(r"F:\Media\test clip.mp4", Some(2.0), Some(7.5))],
        );
        let res = adapter_for(NleKind::PremierePro).dispatch(&req, &dir).unwrap();
        assert_eq!(res.clip_count, 1);
        let job = res.bridge_job.expect("inbox json");
        let jsx = res.artifact.expect("jsx artifact");
        assert!(job.is_file());
        assert!(jsx.is_file());
        let parsed: NleRequest = serde_json::from_str(&std::fs::read_to_string(&job).unwrap()).unwrap();
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.clips[0].in_sec, Some(2.0));
        let jsx_src = std::fs::read_to_string(&jsx).unwrap();
        assert!(jsx_src.contains(r"F:\\Media\\test clip.mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn after_effects_adapter_generates_valid_extendscript_with_escaped_paths() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-ae-{}", crate::model::new_id()));
        let req = NleRequest::new(
            NleKind::AfterEffects,
            InsertMode::AppendToTimeline,
            "Comp 1",
            vec![sample_clip(r#"C:\Clip "A"\v.mp4"#, Some(1.5), Some(4.0))],
        );
        let res = adapter_for(NleKind::AfterEffects).dispatch(&req, &dir).unwrap();
        let jsx = std::fs::read_to_string(res.artifact.unwrap()).unwrap();
        assert!(jsx.contains(r#"C:\\Clip \"A\"\\v.mp4"#));
        assert!(jsx.contains("layer.inPoint = 1.500;"));
        assert!(jsx.contains("layer.outPoint = 4.000;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn davinci_and_generic_adapters_write_fcp7_xml_with_subclips() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-xml-{}", crate::model::new_id()));
        let req = NleRequest::new(
            NleKind::DavinciResolve,
            InsertMode::AtPlayhead,
            "Resolve Seq",
            vec![sample_clip(r"D:\Clips\a b.mp4", Some(1.0), Some(3.0))],
        );
        let res = adapter_for(NleKind::DavinciResolve).dispatch(&req, &dir).unwrap();
        let xml = std::fs::read_to_string(res.artifact.unwrap()).unwrap();
        assert!(xml.contains("<xmeml version=\"4\">"));
        assert!(xml.contains("<in>30</in><out>90</out>"));
        assert!(xml.contains("file://localhost/D%3a/Clips/a%20b.mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn premiere_cep_bundle_writes_all_required_files() {
        let dir = std::env::temp_dir().join(format!("orangelink-cep-{}", crate::model::new_id()));
        let out = write_premiere_cep_extension_into(&dir).unwrap();
        assert!(out.join("CSXS").join("manifest.xml").is_file());
        assert!(out.join("index.html").is_file());
        assert!(out.join("main.js").is_file());
        assert!(out.join("jsx").join("orangelink_bridge.jsx").is_file());
        assert!(out.join("README.txt").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
