//! Extensible NLE (Non-Linear Editor) compatibility layer.
//!
//! Provides a unified `NleAdapter` abstraction so OrangeLink can send assets
//! and marked subclips directly to editing timelines. Premiere Pro is supported
//! via a local inbox bridge + bundled CEP/ExtendScript panel (with one-click
//! CEP installation), CapCut / JianYing via native draft directory generation
//! (`draft_content.json` + `draft_meta_info.json`), DaVinci Resolve via NTSC-exact
//! FCP7 XML + Python `DaVinciResolveScript`, and After Effects via ExtendScript.

use crate::{
    library::Library,
    model::{Clip, Item, MediaKind},
    premiere::{esc as escape_xml, exact_fps, motion_dims, path_url, rate, rate_xml},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

/// Maximum historical artifact files/folders retained in `outbox/` and `processed/`.
const BRIDGE_HISTORY_KEEP: usize = 60;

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

    pub fn from_slug(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "premiere" | "premiere_pro" | "ppro" => Some(NleKind::PremierePro),
            "resolve" | "davinci" | "davinci_resolve" => Some(NleKind::DavinciResolve),
            "after_effects" | "ae" => Some(NleKind::AfterEffects),
            "capcut" | "jianying" => Some(NleKind::CapCut),
            "fcp7_xml" | "xml" | "generic_xml" => Some(NleKind::GenericXml),
            _ => None,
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

    pub fn from_slug(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "playhead" | "at_playhead" => Some(InsertMode::AtPlayhead),
            "append" | "append_to_timeline" => Some(InsertMode::AppendToTimeline),
            "bin" | "import_to_bin" => Some(InsertMode::ImportToBin),
            _ => None,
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
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    pub fps: Option<f64>,
    pub duration: Option<f64>,
    pub in_sec: Option<f64>,
    pub out_sec: Option<f64>,
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f32>,
}

impl NleClipPayload {
    pub fn from_item(lib: &Library, it: &Item) -> Self {
        let subtitle_path = matches!(it.kind, MediaKind::Video | MediaKind::Audio)
            .then(|| lib.find_subtitle(&it.id))
            .flatten()
            .map(|p| clean_path_str(&p));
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
            width: it.width,
            height: it.height,
            fps: it.fps,
            duration: it.duration,
            in_sec: None,
            out_sec: None,
            label: None,
            crop_x: None,
            note: None,
            subtitle_path,
            score: None,
        }
    }

    pub fn from_clip(lib: &Library, it: &Item, clip: &Clip) -> Self {
        let mut payload = Self::from_item(lib, it);
        payload.in_sec = Some(clip.start);
        payload.out_sec = Some(clip.end);
        payload.label = Some(clip.name.clone());
        payload.crop_x = clip.crop_x;
        payload.note = clip.note.clone();
        payload.score = clip.score;
        payload
    }

    /// Effective clip duration in seconds on the timeline.
    pub fn effective_duration(&self) -> f64 {
        match (self.in_sec, self.out_sec) {
            (Some(i), Some(o)) if o > i => o - i,
            (Some(i), None) => (self.duration.unwrap_or(i + 5.0) - i).max(0.1),
            (None, Some(o)) if o > 0.0 => o,
            _ => self.duration.filter(|d| d.is_finite() && *d > 0.0).unwrap_or(5.0),
        }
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
    /// Path to an auxiliary artifact (e.g. `.jsx`, `.xml`, or CapCut draft directory).
    pub artifact: Option<PathBuf>,
    /// Path to a companion helper script (e.g. DaVinci Resolve `.py` auto-import script).
    pub companion_script: Option<PathBuf>,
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
    if cfg!(test) {
        return std::env::temp_dir().join("orangelink-test-appdata");
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("OrangeLink")
}

fn adobe_cep_extensions_dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join("orangelink-test-adobe-cep");
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Adobe")
        .join("CEP")
        .join("extensions")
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
    let res = adapter_for(req.target).dispatch(req, &dir)?;
    prune_old_bridge_files(&dir, BRIDGE_HISTORY_KEEP);
    Ok(res)
}

/// Removes the oldest files/folders in `outbox/` and `processed/` once they exceed `keep`.
pub fn prune_old_bridge_files(bridge_dir: &Path, keep: usize) {
    for sub in ["outbox", "processed"] {
        let dir = bridge_dir.join(sub);
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<(std::time::SystemTime, PathBuf)> = read
            .flatten()
            .map(|e| {
                let t = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                (t, e.path())
            })
            .collect();
        if entries.len() <= keep {
            continue;
        }
        entries.sort_by_key(|(t, _)| *t);
        let drop_n = entries.len() - keep;
        for (_, p) in entries.into_iter().take(drop_n) {
            if p.is_dir() {
                let _ = std::fs::remove_dir_all(&p);
            } else {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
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

fn safe_folder_slug(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() { '_' } else { c })
        .take(40)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() { "OrangeLink".to_string() } else { trimmed.to_string() }
}

/// Generates an NTSC-accurate FCP7 xmeml sequence for `req` (compatible with
/// Premiere Pro, DaVinci Resolve, and Final Cut Pro), sharing `premiere.rs`
/// frame-rate math, audio tracks, markers, and optional 9:16 crop motion.
pub fn build_fcp7_xml(req: &NleRequest) -> String {
    let first_fps = req.clips.first().and_then(|c| c.fps);
    let (seq_tb, seq_ntsc) = rate(first_fps);
    let seq_r = rate_xml(seq_tb, seq_ntsc);
    let seq_fps = exact_fps(seq_tb, seq_ntsc);
    let frames = |secs: f64| (secs.max(0.0) * seq_fps).round() as u64;

    let any_video = req.clips.iter().any(|c| c.kind != "audio");
    let vertical = any_video
        && req
            .clips
            .iter()
            .filter(|c| c.kind == "video")
            .all(|c| c.crop_x.is_some() || (c.height > c.width && c.width > 0));
    let (seq_w, seq_h) = if vertical {
        (1080u32, 1920u32)
    } else {
        req.clips
            .iter()
            .find(|c| c.width > 0 && c.height > 0)
            .map(|c| (c.width, c.height))
            .unwrap_or((1920, 1080))
    };

    let mut video = String::new();
    let mut audio = String::new();
    let mut markers = String::new();
    let mut declared_files: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut cursor: u64 = 0;

    let audio_chars = "<audio><samplecharacteristics><depth>16</depth><samplerate>48000</samplerate></samplecharacteristics>\
                       <channelcount>2</channelcount></audio>";

    for (idx, clip) in req.clips.iter().enumerate() {
        let dur_sec = clip.duration.filter(|d| d.is_finite() && *d > 0.0).unwrap_or_else(|| clip.out_sec.unwrap_or(5.0).max(5.0));
        let total = if clip.kind == "image" { 5 * seq_tb as u64 } else { frames(dur_sec).max(1) };
        let in_f = clip.in_sec.map(frames).unwrap_or(0).min(total.saturating_sub(1));
        let out_f = clip.out_sec.map(frames).unwrap_or(total).min(total).max(in_f + 1);
        let len = out_f - in_f;
        let (start, end) = (cursor, cursor + len);
        let title = escape_xml(clip.label.as_deref().unwrap_or(&clip.name));
        let is_audio = clip.kind == "audio";
        let has_audio = clip.kind == "video" || is_audio;

        let next_file_idx = declared_files.len() + 1;
        let (file_idx, first_ref) = match declared_files.get(clip.path.as_str()) {
            Some(&existing) => (existing, false),
            None => {
                declared_files.insert(clip.path.as_str(), next_file_idx);
                (next_file_idx, true)
            }
        };

        let file_tag = if first_ref {
            let url = path_url(Path::new(&clip.path));
            let w = if clip.width > 0 { clip.width } else { seq_w };
            let h = if clip.height > 0 { clip.height } else { seq_h };
            let file_media = if is_audio {
                audio_chars.to_string()
            } else {
                format!(
                    "<video><samplecharacteristics>{seq_r}<width>{w}</width><height>{h}</height><anamorphic>FALSE</anamorphic>\
                     <pixelaspectratio>square</pixelaspectratio><fielddominance>none</fielddominance></samplecharacteristics></video>{}",
                    if has_audio { audio_chars } else { "" }
                )
            };
            format!(
                "<file id=\"file-{file_idx}\"><name>{}</name><pathurl>{}</pathurl>{seq_r}<duration>{total}</duration>\
                 <timecode>{seq_r}<string>00:00:00:00</string><frame>0</frame><displayformat>NDF</displayformat></timecode>\
                 <media>{file_media}</media></file>",
                escape_xml(&clip.name),
                escape_xml(&url),
            )
        } else {
            format!("<file id=\"file-{file_idx}\"/>")
        };

        let mut audio_used_first_ref = false;
        if !is_audio {
            let fx = match (vertical, clip.kind == "video", clip.crop_x) {
                (true, true, Some(cx)) if clip.width > clip.height => motion_dims(clip.width, clip.height, cx),
                _ => String::new(),
            };
            let _ = writeln!(
                video,
                "        <clipitem id=\"clip-v{idx}\"><name>{title}</name><duration>{total}</duration>{seq_r}\
                 <start>{start}</start><end>{end}</end><in>{in_f}</in><out>{out_f}</out>{file_tag}{fx}</clipitem>"
            );
        } else {
            audio_used_first_ref = first_ref;
        }

        if has_audio {
            let a_file = if audio_used_first_ref { file_tag } else { format!("<file id=\"file-{file_idx}\"/>") };
            let _ = writeln!(
                audio,
                "        <clipitem id=\"clip-a{idx}\"><name>{title}</name><duration>{total}</duration>{seq_r}\
                 <start>{start}</start><end>{end}</end><in>{in_f}</in><out>{out_f}</out>{a_file}\
                 <sourcetrack><mediatype>audio</mediatype><trackindex>1</trackindex></sourcetrack></clipitem>"
            );
        }

        if clip.label.is_some() || clip.note.is_some() || clip.score.is_some() {
            let mut comment_parts = Vec::new();
            if let Some(note) = clip.note.as_deref().filter(|n| !n.trim().is_empty()) {
                comment_parts.push(note.trim().to_string());
            }
            if let Some(sc) = clip.score.filter(|s| s.is_finite()) {
                comment_parts.push(format!("[score {sc:.2}]"));
            }
            let comment = escape_xml(&comment_parts.join(" "));
            let color_tag = clip.score.filter(|s| s.is_finite()).map(|sc| {
                let (r, g, b) = if sc >= 0.8 {
                    (229, 57, 53)
                } else if sc >= 0.5 {
                    (251, 140, 0)
                } else {
                    (67, 160, 71)
                };
                format!("<color><alpha>0</alpha><red>{r}</red><green>{g}</green><blue>{b}</blue></color>")
            }).unwrap_or_default();
            let _ = writeln!(markers, "  <marker><name>{title}</name><comment>{comment}</comment><in>{start}</in><out>{end}</out>{color_tag}</marker>");
        }
        cursor = end;
    }

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE xmeml>\n<xmeml version=\"4\">\n");
    let _ = writeln!(
        out,
        "<sequence id=\"orangelink-seq\">\n  <name>{}</name>\n  <duration>{cursor}</duration>\n  {seq_r}\n  \
         <timecode>{seq_r}<string>00:00:00:00</string><frame>0</frame><displayformat>NDF</displayformat></timecode>\n  \
         <media>\n    <video>\n      <format><samplecharacteristics>{seq_r}<width>{seq_w}</width><height>{seq_h}</height>\
         <anamorphic>FALSE</anamorphic><pixelaspectratio>square</pixelaspectratio><fielddominance>none</fielddominance>\
         </samplecharacteristics></format>\n      <track>\n{video}      </track>\n    </video>\n    \
         <audio>\n      <track>\n{audio}      </track>\n    </audio>\n  </media>\n{markers}</sequence>\n</xmeml>",
        escape_xml(&req.sequence_name)
    );
    out
}

/// Shared ExtendScript helper functions for Premiere Pro (used by both the CEP
/// bridge panel and standalone `.jsx` scripts so chronological `cursor` advancement,
/// deduplicated bin lookup, and subclip in/out handling stay identical).
const PREMIERE_JSX_HELPERS: &str = r#"function OrangeLink_FindOrCreateBin(name) {
  var root = app.project.rootItem;
  for (var i = 0; i < root.children.numItems; i++) {
    var child = root.children[i];
    if (child.type === ProjectItemType.BIN && child.name === name) {
      return child;
    }
  }
  return root.createBin(name);
}

function OrangeLink_FindOrCreateSubBin(parent, name) {
  for (var i = 0; i < parent.children.numItems; i++) {
    var child = parent.children[i];
    if (child.type === ProjectItemType.BIN && child.name === name) {
      return child;
    }
  }
  return parent.createBin(name);
}

function OrangeLink_ProcessPayload(req) {
  if (!app || !app.project) return "no-project";
  if (!req || !req.clips || !req.clips.length) return "empty";
  var bin = OrangeLink_FindOrCreateBin("OrangeLink");
  var seq = app.project.activeSequence;
  var uniquePaths = [];
  var seen = {};
  var uniqueSubs = [];
  var seenSubs = {};
  for (var i = 0; i < req.clips.length; i++) {
    var key = String(req.clips[i].path || "").toLowerCase();
    if (key && !seen[key]) {
      seen[key] = true;
      uniquePaths.push(req.clips[i].path);
    }
    var subPath = req.clips[i].subtitle_path;
    var subKey = subPath ? String(subPath).toLowerCase() : "";
    if (subKey && !seenSubs[subKey]) {
      seenSubs[subKey] = true;
      uniqueSubs.push(subPath);
    }
  }
  if (uniquePaths.length > 0) {
    app.project.importFiles(uniquePaths, true, bin, false);
  }
  if (uniqueSubs.length > 0) {
    var subBin = OrangeLink_FindOrCreateSubBin(bin, "Subtitles");
    app.project.importFiles(uniqueSubs, true, subBin, false);
  }
  if (req.mode === "ImportToBin" || !seq) {
    return "imported:" + uniquePaths.length;
  }
  var vTrack = seq.videoTracks[0];
  var aTrack = seq.audioTracks[0];
  var cursor = (req.mode === "AtPlayhead")
    ? seq.getPlayerPosition().seconds
    : Number(seq.end) / 254016000000.0;
  var inserted = 0;
  for (var j = 0; j < req.clips.length; j++) {
    var c = req.clips[j];
    var wantPath = String(c.path || "").toLowerCase();
    var targetItem = null;
    for (var k = bin.children.numItems - 1; k >= 0; k--) {
      var candidate = bin.children[k];
      if (candidate.getMediaPath && String(candidate.getMediaPath()).toLowerCase() === wantPath) {
        targetItem = candidate;
        break;
      }
    }
    if (!targetItem) continue;
    var hasIn = (c.in_sec !== null && c.in_sec !== undefined);
    var hasOut = (c.out_sec !== null && c.out_sec !== undefined);
    var itemToInsert = targetItem;
    if ((hasIn || hasOut) && targetItem.createSubClip) {
      var subIn = hasIn ? Number(c.in_sec) : 0.0;
      var subOut = hasOut ? Number(c.out_sec) : (c.duration ? Number(c.duration) : subIn + 5.0);
      if (subOut > subIn) {
        var subName = (c.label ? (c.name + " - " + c.label) : (c.name + " [" + subIn.toFixed(1) + "s]"));
        try {
          var sub = targetItem.createSubClip(subName, subIn, subOut, 0, 1, 1);
          if (sub) itemToInsert = sub;
        } catch (_e) {}
      }
    }
    if (itemToInsert === targetItem) {
      if (hasIn) targetItem.setInPoint(Number(c.in_sec), 4);
      if (hasOut) targetItem.setOutPoint(Number(c.out_sec), 4);
    }
    var dur = (hasIn && hasOut && Number(c.out_sec) > Number(c.in_sec))
      ? (Number(c.out_sec) - Number(c.in_sec))
      : (c.duration && Number(c.duration) > 0 ? Number(c.duration) : 5.0);
    if (c.kind === "audio" && aTrack) {
      aTrack.insertClip(itemToInsert, cursor);
    } else if (vTrack) {
      vTrack.insertClip(itemToInsert, cursor);
    }
    if (seq.markers && (c.label || c.note || (c.score !== null && c.score !== undefined))) {
      try {
        var m = seq.markers.createMarker(cursor);
        if (m) {
          m.name = c.label ? String(c.label) : String(c.name || "");
          var parts = [];
          if (c.note) parts.push(String(c.note));
          if (c.score !== null && c.score !== undefined) parts.push("[score " + Number(c.score).toFixed(2) + "]");
          m.comments = parts.join(" ");
          m.end = cursor + Math.max(0.04, dur);
          if (m.setColorByIndex && c.score !== null && c.score !== undefined) {
            var sc = Number(c.score);
            m.setColorByIndex(sc >= 0.8 ? 1 : (sc >= 0.5 ? 3 : 0));
          }
        }
      } catch (_me) {}
    }
    cursor += Math.max(0.04, dur);
    inserted++;
  }
  return "inserted:" + inserted;
}
"#;

/// Generates a standalone ExtendScript snippet for Premiere Pro that imports and
/// inserts `req.clips` in forward chronological order.
pub fn build_premiere_jsx(req: &NleRequest) -> String {
    let json = serde_json::to_string(req).unwrap_or_else(|_| "{}".into());
    format!(
        "// Auto-generated by OrangeLink NLE Bridge (Premiere Pro)\n(function () {{\n{PREMIERE_JSX_HELPERS}\n  var payload = JSON.parse(\"{}\");\n  return OrangeLink_ProcessPayload(payload);\n}})();\n",
        escape_js_string(&json)
    )
}

/// Generates an ExtendScript snippet for After Effects that imports footage and adds layers,
/// sequencing layer start times in `AppendToTimeline` mode.
pub fn build_after_effects_jsx(req: &NleRequest) -> String {
    let mut out = String::from(
        "// Auto-generated by OrangeLink NLE Bridge (After Effects)\n(function () {\n  if (!app || !app.project) return;\n  app.beginUndoGroup(\"OrangeLink Import\");\n  var comp = app.project.activeItem;\n  var cursor = (comp && comp instanceof CompItem) ? comp.time : 0.0;\n",
    );
    if req.mode == InsertMode::AppendToTimeline {
        out.push_str("  cursor = 0.0;\n  if (comp && comp instanceof CompItem) {\n    for (var li = 1; li <= comp.numLayers; li++) {\n      if (comp.layer(li).outPoint > cursor) cursor = comp.layer(li).outPoint;\n    }\n  }\n");
    }
    for clip in &req.clips {
        let escaped = escape_js_string(&clip.path);
        let _ = writeln!(out, "  var f = new ImportOptions(new File(\"{escaped}\"));");
        let _ = writeln!(out, "  var footage = app.project.importFile(f);");
        if req.mode != InsertMode::ImportToBin {
            out.push_str("  if (comp && comp instanceof CompItem) {\n    var layer = comp.layers.add(footage);\n");
            let in_pt = clip.in_sec.unwrap_or(0.0).max(0.0);
            let dur = clip.effective_duration().max(0.04);
            let _ = writeln!(out, "    layer.startTime = cursor - {in_pt:.3};");
            if clip.in_sec.is_some() || req.mode == InsertMode::AppendToTimeline {
                let _ = writeln!(out, "    layer.inPoint = cursor;");
            }
            if clip.out_sec.is_some() || req.mode == InsertMode::AppendToTimeline {
                let _ = writeln!(out, "    layer.outPoint = cursor + {dur:.3};");
            }
            if req.mode == InsertMode::AppendToTimeline {
                let _ = writeln!(out, "    cursor += {dur:.3};");
            }
            out.push_str("  }\n");
        }
    }
    out.push_str("  app.endUndoGroup();\n})();\n");
    out
}

/// Generates a DaVinci Resolve Python (`DaVinciResolveScript`) companion script
/// that imports the generated FCP7 XML timeline directly into the open Resolve project.
pub fn build_davinci_resolve_py(xml_path: &Path, seq_name: &str) -> String {
    let xml_escaped = escape_js_string(&clean_path_str(xml_path));
    let seq_escaped = escape_js_string(seq_name);
    format!(
        "#!/usr/bin/env python3\n\
         # Auto-generated by OrangeLink NLE Bridge (DaVinci Resolve)\n\
         import os, sys\n\
         api = os.environ.get('RESOLVE_SCRIPT_API', r'C:\\ProgramData\\Blackmagic Design\\DaVinci Resolve\\Support\\Developer\\Scripting')\n\
         mod = os.path.join(api, 'Modules')\n\
         if os.path.isdir(mod) and mod not in sys.path:\n\
         \x20   sys.path.append(mod)\n\
         import DaVinciResolveScript as dvr\n\
         resolve = dvr.scriptapp('Resolve')\n\
         if not resolve:\n\
         \x20   raise SystemExit('DaVinci Resolve is not running or external scripting is disabled.')\n\
         project = resolve.GetProjectManager().GetCurrentProject()\n\
         if not project:\n\
         \x20   raise SystemExit('No active project in DaVinci Resolve.')\n\
         pool = project.GetMediaPool()\n\
         pool.ImportTimelineFromFile(\"{xml_escaped}\", {{\"timelineName\": \"{seq_escaped}\"}})\n\
         print('Imported OrangeLink timeline:', \"{seq_escaped}\")\n"
    )
}

/// Builds a native CapCut / JianYing (`剪映`) draft directory containing
/// `draft_content.json` and `draft_meta_info.json` with microsecond source/target
/// timeranges, 9:16 vertical auto-canvas, and synchronized SRT subtitle text segments.
pub fn write_capcut_draft(req: &NleRequest, draft_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(draft_dir).map_err(|e| e.to_string())?;
    let to_us = |sec: f64| (sec.max(0.0) * 1_000_000.0).round() as i64;

    let any_video = req.clips.iter().any(|c| c.kind != "audio");
    let vertical = any_video
        && req
            .clips
            .iter()
            .filter(|c| c.kind == "video")
            .all(|c| c.crop_x.is_some() || (c.height > c.width && c.width > 0));
    let (canvas_w, canvas_h) = if vertical { (1080u32, 1920u32) } else { (1920u32, 1080u32) };

    let mut mat_videos = Vec::new();
    let mut mat_audios = Vec::new();
    let mut mat_texts = Vec::new();
    let mut seg_videos = Vec::new();
    let mut seg_audios = Vec::new();
    let mut seg_texts = Vec::new();

    let mut cursor_us: i64 = 0;
    for clip in &req.clips {
        let dur_sec = clip.effective_duration().max(0.05);
        let in_us = to_us(clip.in_sec.unwrap_or(0.0));
        let dur_us = to_us(dur_sec).max(40_000);
        let total_us = to_us(clip.duration.unwrap_or(dur_sec)).max(in_us + dur_us);
        let mat_id = crate::model::new_id().to_uppercase();
        let seg_id = crate::model::new_id().to_uppercase();

        if clip.kind == "audio" {
            mat_audios.push(json!({
                "id": mat_id,
                "type": "extract_music",
                "name": clip.label.as_deref().unwrap_or(&clip.name),
                "path": clip.path,
                "duration": total_us,
            }));
            seg_audios.push(json!({
                "id": seg_id,
                "material_id": mat_id,
                "source_timerange": { "start": in_us, "duration": dur_us },
                "target_timerange": { "start": cursor_us, "duration": dur_us },
                "speed": 1.0,
                "volume": 1.0,
            }));
        } else {
            let mat_type = if clip.kind == "image" { "photo" } else { "video" };
            let w = if clip.width > 0 { clip.width } else { canvas_w };
            let h = if clip.height > 0 { clip.height } else { canvas_h };
            mat_videos.push(json!({
                "id": mat_id,
                "type": mat_type,
                "material_name": clip.label.as_deref().unwrap_or(&clip.name),
                "path": clip.path,
                "width": w,
                "height": h,
                "duration": total_us,
            }));
            seg_videos.push(json!({
                "id": seg_id,
                "material_id": mat_id,
                "source_timerange": { "start": if clip.kind == "image" { 0 } else { in_us }, "duration": dur_us },
                "target_timerange": { "start": cursor_us, "duration": dur_us },
                "speed": 1.0,
                "volume": 1.0,
            }));
        }

        // Convert overlapping subtitle cues into synchronized CapCut text track segments.
        if let Some(sub_path) = clip.subtitle_path.as_deref() {
            let clip_start = clip.in_sec.unwrap_or(0.0);
            let clip_end = clip_start + dur_sec;
            let cues = crate::media::read_text(Path::new(sub_path), 2 << 20)
                .map(|t| crate::media::parse_cues(&t))
                .unwrap_or_default();
            for cue in cues {
                let s = cue.start.max(clip_start);
                let e = cue.end.min(clip_end);
                if e - s < 0.05 || cue.text.trim().is_empty() {
                    continue;
                }
                let text_id = crate::model::new_id().to_uppercase();
                let tseg_id = crate::model::new_id().to_uppercase();
                let rel_start_us = cursor_us + to_us(s - clip_start);
                let cue_dur_us = to_us(e - s).max(40_000);
                let content_json = json!({
                    "text": cue.text.trim(),
                    "styles": [{ "range": [0, cue.text.trim().chars().count()], "size": 8.0 }]
                })
                .to_string();
                mat_texts.push(json!({
                    "id": text_id,
                    "type": "subtitle",
                    "content": content_json,
                }));
                seg_texts.push(json!({
                    "id": tseg_id,
                    "material_id": text_id,
                    "target_timerange": { "start": rel_start_us, "duration": cue_dur_us },
                }));
            }
        }

        cursor_us += dur_us;
    }

    let mut tracks = Vec::new();
    if !seg_videos.is_empty() {
        tracks.push(json!({ "id": crate::model::new_id().to_uppercase(), "type": "video", "attribute": 0, "flag": 0, "segments": seg_videos }));
    }
    if !seg_audios.is_empty() {
        tracks.push(json!({ "id": crate::model::new_id().to_uppercase(), "type": "audio", "attribute": 0, "flag": 0, "segments": seg_audios }));
    }
    if !seg_texts.is_empty() {
        tracks.push(json!({ "id": crate::model::new_id().to_uppercase(), "type": "text", "attribute": 0, "flag": 0, "segments": seg_texts }));
    }

    let fps = req.clips.first().and_then(|c| c.fps).unwrap_or(30.0).clamp(1.0, 120.0);
    let draft_content = json!({
        "id": req.id.to_uppercase(),
        "name": req.sequence_name,
        "duration": cursor_us,
        "fps": fps,
        "canvas_config": {
            "width": canvas_w,
            "height": canvas_h,
            "ratio": if vertical { "9:16" } else { "16:9" },
        },
        "materials": {
            "videos": mat_videos,
            "audios": mat_audios,
            "texts": mat_texts,
        },
        "tracks": tracks,
    });

    let now_us = req.created_at_ms.saturating_mul(1000);
    let draft_meta = json!({
        "draft_id": req.id.to_uppercase(),
        "draft_name": req.sequence_name,
        "draft_fold_path": clean_path_str(draft_dir),
        "draft_root_path": draft_dir.parent().map(clean_path_str).unwrap_or_default(),
        "tm_draft_create": now_us,
        "tm_draft_modified": now_us,
        "tm_duration": cursor_us,
    });

    let content_bytes = serde_json::to_vec_pretty(&draft_content).map_err(|e| e.to_string())?;
    let meta_bytes = serde_json::to_vec_pretty(&draft_meta).map_err(|e| e.to_string())?;
    write_atomic(&draft_dir.join("draft_content.json"), &content_bytes)?;
    write_atomic(&draft_dir.join("draft_meta_info.json"), &meta_bytes)?;
    Ok(draft_dir.to_path_buf())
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
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: Some(jsx_path), companion_script: None })
    }
}

struct DavinciResolveAdapter;
impl NleAdapter for DavinciResolveAdapter {
    fn kind(&self) -> NleKind {
        NleKind::DavinciResolve
    }
    fn capabilities(&self) -> NleCapabilities {
        NleCapabilities { direct_timeline_bridge: true, subclip_in_out: true, xml_sequence: true }
    }
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String> {
        let bridge_job = queue_inbox_json(req, bridge_dir)?;
        let xml_path = bridge_dir.join("outbox").join(format!("resolve-{}.xml", req.id));
        write_atomic(&xml_path, build_fcp7_xml(req).as_bytes())?;
        let py_path = bridge_dir.join("outbox").join(format!("resolve-{}.py", req.id));
        write_atomic(&py_path, build_davinci_resolve_py(&xml_path, &req.sequence_name).as_bytes())?;
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: Some(xml_path), companion_script: Some(py_path) })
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
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: Some(jsx_path), companion_script: None })
    }
}

struct CapCutAdapter;
impl NleAdapter for CapCutAdapter {
    fn kind(&self) -> NleKind {
        NleKind::CapCut
    }
    fn capabilities(&self) -> NleCapabilities {
        NleCapabilities { direct_timeline_bridge: true, subclip_in_out: true, xml_sequence: false }
    }
    fn dispatch(&self, req: &NleRequest, bridge_dir: &Path) -> Result<DispatchResult, String> {
        let bridge_job = queue_inbox_json(req, bridge_dir)?;
        let short_id: String = req.id.chars().take(8).collect();
        let folder_name = format!("CapCut_{}_{}", safe_folder_slug(&req.sequence_name), short_id);
        let draft_dir = bridge_dir.join("outbox").join(folder_name);
        write_capcut_draft(req, &draft_dir)?;
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: Some(bridge_job), artifact: Some(draft_dir), companion_script: None })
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
        Ok(DispatchResult { target: self.kind(), clip_count: req.clips.len(), bridge_job: None, artifact: Some(xml_path), companion_script: None })
    }
}

/// Writes the bundled Premiere Pro CEP extension (`com.orangelink.nlebridge`)
/// into `%APPDATA%\OrangeLink\premiere-cep\com.orangelink.nlebridge\`.
pub fn write_premiere_cep_extension() -> Result<PathBuf, String> {
    write_premiere_cep_extension_into(&app_data_dir().join("premiere-cep").join("com.orangelink.nlebridge"))
}

/// Adobe CSXS registry versions for enabling unsigned CEP extensions (`PlayerDebugMode`).
pub fn csxs_registry_versions() -> &'static [&'static str] {
    &["9", "10", "11", "12", "13"]
}

/// Outcome of one-click Premiere Pro CEP installation.
#[derive(Clone, Debug)]
pub struct CepInstallReport {
    pub dir: PathBuf,
    pub debug_mode_ok: bool,
    pub failed_keys: Vec<String>,
}

/// One-click installation: writes `com.orangelink.nlebridge` directly into
/// `%APPDATA%\Adobe\CEP\extensions\com.orangelink.nlebridge` and enables
/// `PlayerDebugMode = "1"` under `HKCU\Software\Adobe\CSXS.9..13` on Windows.
pub fn install_premiere_cep_to_adobe() -> Result<CepInstallReport, String> {
    let dest = adobe_cep_extensions_dir().join("com.orangelink.nlebridge");
    write_premiere_cep_extension_into(&dest)?;
    let mut failed_keys = Vec::new();
    #[cfg(windows)]
    if !cfg!(test) {
        for ver in csxs_registry_versions() {
            let key = format!(r"HKCU\Software\Adobe\CSXS.{ver}");
            let status = crate::process::hidden("reg")
                .args(["add", &key, "/v", "PlayerDebugMode", "/t", "REG_SZ", "/d", "1", "/f"])
                .status();
            if !matches!(status, Ok(s) if s.success()) {
                failed_keys.push(format!("CSXS.{ver}"));
            }
        }
    }
    Ok(CepInstallReport { dir: dest, debug_mode_ok: failed_keys.is_empty(), failed_keys })
}

pub fn write_premiere_cep_extension_into(root: &Path) -> Result<PathBuf, String> {
    let manifest = r#"<?xml version="1.0" encoding="UTF-8"?>
<ExtensionManifest Version="7.0" ExtensionBundleId="com.orangelink.nlebridge" ExtensionBundleVersion="1.1.0" ExtensionBundleName="OrangeLink NLE Bridge">
  <ExtensionList>
    <Extension Id="com.orangelink.nlebridge.panel" Version="1.1.0" />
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
  var busy = false;

  function log(msg) {
    var line = document.createElement("div");
    line.textContent = "[" + new Date().toLocaleTimeString() + "] " + msg;
    logEl.appendChild(line);
    while (logEl.childNodes.length > 120) {
      logEl.removeChild(logEl.firstChild);
    }
    logEl.scrollTop = logEl.scrollHeight;
  }

  function evalExtendScript(script, cb) {
    if (window.__adobe_cep__ && window.__adobe_cep__.evalScript) {
      window.__adobe_cep__.evalScript(script, cb || function () {});
    } else if (cb) {
      cb("no-cep");
    }
  }

  function processNext(files, idx) {
    if (idx >= files.length) {
      busy = false;
      return;
    }
    var file = files[idx];
    var full = path.join(inboxDir, file);
    if (!fs.existsSync(full)) {
      processNext(files, idx + 1);
      return;
    }
    var raw = "";
    try {
      raw = fs.readFileSync(full, "utf8");
    } catch (err) {
      log("Read error: " + err.message);
      processNext(files, idx + 1);
      return;
    }
    var escaped = JSON.stringify(raw);
    evalExtendScript("OrangeLink_ProcessRequest(" + escaped + ")", function (res) {
      if (res === "no-project") {
        statusEl.textContent = "Waiting for an open Premiere Pro project…";
        busy = false;
        return;
      }
      try {
        fs.mkdirSync(doneDir, { recursive: true });
        fs.renameSync(full, path.join(doneDir, file));
      } catch (moveErr) {
        log("Archive warning: " + moveErr.message);
      }
      log(file + " -> " + (res || "ok"));
      statusEl.textContent = "Last import: " + file + " (" + (res || "ok") + ")";
      processNext(files, idx + 1);
    });
  }

  function poll() {
    if (busy) return;
    try {
      if (!fs.existsSync(inboxDir)) return;
      var files = fs.readdirSync(inboxDir).filter(function (f) {
        return f.indexOf("premiere-") === 0 && f.slice(-5) === ".json";
      });
      if (!files.length) return;
      files.sort();
      busy = true;
      processNext(files, 0);
    } catch (err) {
      busy = false;
      log("Error: " + err.message);
    }
  }

  setInterval(poll, 800);
  log("Bridge ready: " + inboxDir);
})();
"#;

    let jsx = format!(
        "/* OrangeLink ExtendScript helper for Premiere Pro */\n{PREMIERE_JSX_HELPERS}\nfunction OrangeLink_ProcessRequest(jsonText) {{\n  var req = JSON.parse(jsonText);\n  return OrangeLink_ProcessPayload(req);\n}}\n"
    );

    let readme = "OrangeLink Premiere Pro CEP Bridge\r\n\
==================================\r\n\
1. Use \"一鍵安裝到 Premiere Pro\" in OrangeLink Settings -> 整合, or copy `com.orangelink.nlebridge` into:\r\n\
   %APPDATA%\\Adobe\\CEP\\extensions\\com.orangelink.nlebridge\r\n\
2. Ensure CEP PlayerDebugMode is enabled (HKCU\\Software\\Adobe\\CSXS.9..12 -> PlayerDebugMode = \"1\").\r\n\
3. Restart Premiere Pro and open: Window -> Extensions -> OrangeLink Bridge.\r\n\
4. In OrangeLink, right-click assets or multi-select clips and choose \"傳送到 Premiere Pro\".\r\n";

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
            width: 1920,
            height: 1080,
            fps: Some(30.0),
            duration: Some(12.0),
            in_sec,
            out_sec,
            label: Some("高光片段".into()),
            crop_x: None,
            note: Some("聊天 ×3.2".into()),
            subtitle_path: None,
            score: None,
        }
    }

    #[test]
    fn all_nle_kinds_resolve_to_matching_adapter_and_slugs_roundtrip() {
        for kind in NleKind::ALL {
            let adapter = adapter_for(kind);
            assert_eq!(adapter.kind(), kind);
            assert_eq!(NleKind::from_slug(kind.slug()), Some(kind));
            let _ = adapter.capabilities();
        }
        assert_eq!(InsertMode::from_slug("playhead"), Some(InsertMode::AtPlayhead));
        assert_eq!(InsertMode::from_slug("append"), Some(InsertMode::AppendToTimeline));
        assert_eq!(InsertMode::from_slug("bin"), Some(InsertMode::ImportToBin));
    }

    #[test]
    fn premiere_adapter_advances_cursor_in_forward_order_and_creates_subclips() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-ppro-{}", crate::model::new_id()));
        let req = NleRequest::new(
            NleKind::PremierePro,
            InsertMode::AtPlayhead,
            "OrangeLink",
            vec![
                sample_clip(r"F:\Media\stream.mp4", Some(2.0), Some(7.5)),
                sample_clip(r"F:\Media\stream.mp4", Some(20.0), Some(25.0)),
            ],
        );
        let res = adapter_for(NleKind::PremierePro).dispatch(&req, &dir).unwrap();
        assert_eq!(res.clip_count, 2);
        let job = res.bridge_job.expect("inbox json");
        let jsx = res.artifact.expect("jsx artifact");
        assert!(job.is_file() && jsx.is_file());
        let jsx_src = std::fs::read_to_string(&jsx).unwrap();
        assert!(jsx_src.contains("cursor += Math.max(0.04, dur);"), "cursor must advance after each clip so clips are not reversed");
        assert!(jsx_src.contains("createSubClip"), "multiple subclips from the same source video should use subclips");
        assert!(jsx_src.contains("OrangeLink_FindOrCreateBin"), "standalone jsx must reuse existing OrangeLink bin");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn after_effects_adapter_sequences_layers_in_append_mode() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-ae-{}", crate::model::new_id()));
        let req = NleRequest::new(
            NleKind::AfterEffects,
            InsertMode::AppendToTimeline,
            "Comp 1",
            vec![
                sample_clip(r#"C:\Clip "A"\v1.mp4"#, Some(1.5), Some(4.0)),
                sample_clip(r#"C:\Clip "A"\v2.mp4"#, Some(0.0), Some(3.0)),
            ],
        );
        let res = adapter_for(NleKind::AfterEffects).dispatch(&req, &dir).unwrap();
        let jsx = std::fs::read_to_string(res.artifact.unwrap()).unwrap();
        assert!(jsx.contains(r#"C:\\Clip \"A\"\\v1.mp4"#));
        assert!(jsx.contains("layer.startTime = cursor - 1.500;"));
        assert!(jsx.contains("layer.outPoint = cursor + 2.500;"));
        assert!(jsx.contains("cursor += 2.500;"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn davinci_and_generic_adapters_use_exact_ntsc_rates_and_audio_tracks() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-xml-{}", crate::model::new_id()));
        let mut ntsc_clip = sample_clip(r"D:\Clips\a b.mp4", Some(0.0), Some(3600.0));
        ntsc_clip.fps = Some(29.97);
        ntsc_clip.duration = Some(3600.0);
        ntsc_clip.crop_x = Some(0.25);
        let req = NleRequest::new(NleKind::DavinciResolve, InsertMode::AtPlayhead, "Resolve Seq", vec![ntsc_clip]);
        let res = adapter_for(NleKind::DavinciResolve).dispatch(&req, &dir).unwrap();
        let xml_path = res.artifact.unwrap();
        let xml = std::fs::read_to_string(&xml_path).unwrap();
        assert!(xml.contains("<ntsc>TRUE</ntsc>"), "29.97 fps must emit NTSC TRUE");
        // 1 hour at 29.97 NTSC is 107892 frames, not 108000 (prevents 3.6 s drift).
        assert!(xml.contains("<out>107892</out>"), "{xml}");
        assert!(xml.contains("<audio>") && xml.contains("<mediatype>audio</mediatype>"), "video sequence must include audio track");
        assert!(xml.contains("<width>1080</width><height>1920</height>") && xml.contains("Basic Motion"), "crop_x should emit 9:16 vertical motion");
        assert!(xml.contains("file://localhost/D%3a/Clips/a%20b.mp4"));
        let expected_py = dir.join("outbox").join(format!("resolve-{}.py", req.id));
        assert_eq!(res.companion_script.as_deref(), Some(expected_py.as_path()), "companion Resolve script returned");
        assert!(expected_py.is_file(), "companion Resolve script written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn premiere_cep_registry_versions_include_csxs_13() {
        assert_eq!(csxs_registry_versions(), &["9", "10", "11", "12", "13"]);
    }

    #[test]
    fn capcut_adapter_writes_draft_content_with_microseconds_and_srt_subtitles() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-capcut-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let srt = dir.join("stream.srt");
        std::fs::write(&srt, "1\n00:00:03,000 --> 00:00:05,500\n太神啦！\n\n2\n00:00:15,000 --> 00:00:18,000\n範圍外的台詞\n").unwrap();

        let mut clip = sample_clip(r"F:\Stream\stream.mp4", Some(2.0), Some(7.0));
        clip.crop_x = Some(0.5);
        clip.subtitle_path = Some(srt.to_string_lossy().to_string());
        let req = NleRequest::new(NleKind::CapCut, InsertMode::AppendToTimeline, "精華草稿", vec![clip]);
        let res = adapter_for(NleKind::CapCut).dispatch(&req, &dir).unwrap();
        let draft_dir = res.artifact.expect("capcut draft dir");
        assert!(draft_dir.join("draft_content.json").is_file());
        assert!(draft_dir.join("draft_meta_info.json").is_file());

        let content: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(draft_dir.join("draft_content.json")).unwrap()).unwrap();
        assert_eq!(content["duration"], 5_000_000);
        assert_eq!(content["canvas_config"]["ratio"], "9:16");
        assert_eq!(content["materials"]["videos"].as_array().unwrap().len(), 1);
        assert_eq!(content["materials"]["texts"].as_array().unwrap().len(), 1, "only overlapping SRT cue is imported");
        assert!(content["materials"]["texts"][0]["content"].as_str().unwrap().contains("太神啦"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn premiere_cep_bundle_waits_for_callback_before_moving_inbox_and_prunes_history() {
        let dir = std::env::temp_dir().join(format!("orangelink-cep-{}", crate::model::new_id()));
        let out = write_premiere_cep_extension_into(&dir).unwrap();
        assert!(out.join("CSXS").join("manifest.xml").is_file());
        let main_js = std::fs::read_to_string(out.join("main.js")).unwrap();
        assert!(main_js.contains("res === \"no-project\""), "CEP panel must leave jobs queued when no project is open");
        assert!(main_js.contains("var busy = false;"), "CEP panel must prevent overlapping polls");

        let outbox = dir.join("outbox");
        std::fs::create_dir_all(&outbox).unwrap();
        for i in 0..8 {
            std::fs::write(outbox.join(format!("old-{i}.xml")), b"x").unwrap();
        }
        prune_old_bridge_files(&dir, 3);
        assert_eq!(std::fs::read_dir(&outbox).unwrap().count(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn capcut_draft_preserves_smaller_and_portrait_clip_dimensions() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-capcut-dims-{}", crate::model::new_id()));
        let mut small = sample_clip(r"F:\Stream\720p.mp4", Some(0.0), Some(3.0));
        small.width = 1280;
        small.height = 720;
        let mut portrait = sample_clip(r"F:\Stream\portrait.mp4", Some(0.0), Some(3.0));
        portrait.width = 1080;
        portrait.height = 1920;
        let mut unknown = sample_clip(r"F:\Stream\unknown.mp4", Some(0.0), Some(3.0));
        unknown.width = 0;
        unknown.height = 0;
        let req = NleRequest::new(NleKind::CapCut, InsertMode::AppendToTimeline, "Mixed Res", vec![small, portrait, unknown]);
        let res = adapter_for(NleKind::CapCut).dispatch(&req, &dir).unwrap();
        let draft_dir = res.artifact.expect("capcut draft dir");
        let content: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(draft_dir.join("draft_content.json")).unwrap()).unwrap();
        assert_eq!(content["canvas_config"]["width"], 1920);
        assert_eq!(content["canvas_config"]["height"], 1080);
        let videos = content["materials"]["videos"].as_array().unwrap();
        assert_eq!((videos[0]["width"].as_u64(), videos[0]["height"].as_u64()), (Some(1280), Some(720)));
        assert_eq!((videos[1]["width"].as_u64(), videos[1]["height"].as_u64()), (Some(1080), Some(1920)));
        assert_eq!((videos[2]["width"].as_u64(), videos[2]["height"].as_u64()), (Some(1920), Some(1080)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fcp7_xml_and_premiere_jsx_include_range_markers_score_colors_and_subtitles() {
        let dir = std::env::temp_dir().join(format!("orangelink-nle-markers-{}", crate::model::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lib = crate::library::Library::create(&dir).unwrap();
        let it: Item = serde_json::from_value(serde_json::json!({
            "id": "v1",
            "name": "vod",
            "file_name": "vod.mp4",
            "ext": "mp4",
            "kind": "video",
            "size": 100,
            "added_at": 0,
            "modified_at": 0,
            "width": 1280,
            "height": 720,
            "fps": 30.0,
            "duration": 20.0
        }))
        .unwrap();
        let clip_hi = Clip { id: "c1".into(), name: "Peak".into(), start: 2.0, end: 5.0, note: Some("chat".into()), score: Some(0.92), ..Default::default() };
        let clip_mid = Clip { id: "c2".into(), name: "Mid".into(), start: 8.0, end: 11.0, note: None, score: Some(0.6), ..Default::default() };
        let clip_lo = Clip { id: "c3".into(), name: "Lo".into(), start: 12.0, end: 14.0, note: None, score: Some(0.2), ..Default::default() };
        let mut p1 = NleClipPayload::from_clip(&lib, &it, &clip_hi);
        p1.subtitle_path = Some(r"F:\Subs\vod.srt".into());
        assert_eq!(p1.score, Some(0.92));
        let p2 = NleClipPayload::from_clip(&lib, &it, &clip_mid);
        let p3 = NleClipPayload::from_clip(&lib, &it, &clip_lo);

        let req = NleRequest::new(NleKind::PremierePro, InsertMode::AppendToTimeline, "Markers", vec![p1, p2, p3]);
        let xml = build_fcp7_xml(&req);
        // 1280x720 clip is preserved (not inflated to seq_w/seq_h if different; here seq matches 1280x720).
        assert!(xml.contains("<width>1280</width><height>720</height>"));
        // Range markers (out == end, not -1) with score-based colors and comment text.
        assert!(xml.contains("<marker><name>Peak</name><comment>chat [score 0.92]</comment><in>0</in><out>90</out><color><alpha>0</alpha><red>229</red><green>57</green><blue>53</blue></color></marker>"), "{xml}");
        assert!(xml.contains("<marker><name>Mid</name><comment>[score 0.60]</comment><in>90</in><out>180</out><color><alpha>0</alpha><red>251</red><green>140</green><blue>0</blue></color></marker>"), "{xml}");
        assert!(xml.contains("<marker><name>Lo</name><comment>[score 0.20]</comment><in>180</in><out>240</out><color><alpha>0</alpha><red>67</red><green>160</green><blue>71</blue></color></marker>"), "{xml}");

        let jsx = build_premiere_jsx(&req);
        assert!(jsx.contains("OrangeLink_FindOrCreateSubBin(bin, \"Subtitles\")"));
        assert!(jsx.contains("seq.markers.createMarker(cursor)"));
        assert!(jsx.contains("m.setColorByIndex("));
        assert!(jsx.contains("vod.srt"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
