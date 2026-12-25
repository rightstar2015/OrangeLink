use serde::{Deserialize, Serialize};

/// Condition kind for automatic tagging and folder routing on import.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoRuleMatch {
    /// Portrait / 9:16 images or videos (`height > width`).
    #[default]
    VerticalMedia,
    /// Landscape / 16:9 images or videos (`width > height`).
    LandscapeMedia,
    /// Short audio effects (`kind == Audio` and `duration < threshold_secs`).
    ShortAudioSfx,
    /// Longer music / BGM (`kind == Audio` and `duration >= threshold_secs`).
    LongAudioBgm,
    /// Source URL contains a domain/substring (case-insensitive, e.g. `pixiv`, `x.com`).
    UrlDomain,
    /// Item name or filename contains a keyword (case-insensitive).
    NameContains,
    /// Extension matches one of comma-separated values (e.g. `ttf,otf,ttc` or `cube`).
    ExtensionIs,
}

impl AutoRuleMatch {
    pub const ALL: [AutoRuleMatch; 7] = [
        AutoRuleMatch::VerticalMedia,
        AutoRuleMatch::LandscapeMedia,
        AutoRuleMatch::ShortAudioSfx,
        AutoRuleMatch::LongAudioBgm,
        AutoRuleMatch::UrlDomain,
        AutoRuleMatch::NameContains,
        AutoRuleMatch::ExtensionIs,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoRuleMatch::VerticalMedia => t!("直式畫面（9:16／高 > 寬）"),
            AutoRuleMatch::LandscapeMedia => t!("橫式畫面（寬 > 高）"),
            AutoRuleMatch::ShortAudioSfx => t!("短音效（長度小於秒數）"),
            AutoRuleMatch::LongAudioBgm => t!("長音訊／BGM（長度大於等於秒數）"),
            AutoRuleMatch::UrlDomain => t!("來源網址包含"),
            AutoRuleMatch::NameContains => t!("檔案名稱包含"),
            AutoRuleMatch::ExtensionIs => t!("副檔名符合（逗號分隔）"),
        }
    }

    pub fn uses_seconds(self) -> bool {
        matches!(self, AutoRuleMatch::ShortAudioSfx | AutoRuleMatch::LongAudioBgm)
    }

    pub fn uses_pattern(self) -> bool {
        matches!(self, AutoRuleMatch::UrlDomain | AutoRuleMatch::NameContains | AutoRuleMatch::ExtensionIs)
    }
}

/// User-configurable rule applied automatically when items enter the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoImportRule {
    pub enabled: bool,
    pub condition: AutoRuleMatch,
    pub pattern: String,
    pub threshold_secs: f32,
    /// Optional target library folder name (matched case-insensitively or created).
    pub folder_name: String,
    /// Comma / `、` separated tags to attach automatically.
    pub tags_text: String,
}

impl Default for AutoImportRule {
    fn default() -> Self {
        Self {
            enabled: true,
            condition: AutoRuleMatch::VerticalMedia,
            pattern: String::new(),
            threshold_secs: 15.0,
            folder_name: String::new(),
            tags_text: "Shorts".into(),
        }
    }
}

impl AutoImportRule {
    pub fn parsed_tags(&self) -> Vec<String> {
        self.tags_text
            .split([',', '，', '、'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    pub fn matches(&self, it: &crate::model::Item) -> bool {
        if !self.enabled {
            return false;
        }
        match self.condition {
            AutoRuleMatch::VerticalMedia => it.width > 0 && it.height > it.width,
            AutoRuleMatch::LandscapeMedia => it.height > 0 && it.width > it.height,
            AutoRuleMatch::ShortAudioSfx => {
                it.kind == crate::model::MediaKind::Audio
                    && it.duration.is_some_and(|d| d > 0.0 && d < self.threshold_secs.max(0.5) as f64)
            }
            AutoRuleMatch::LongAudioBgm => {
                it.kind == crate::model::MediaKind::Audio
                    && it.duration.is_some_and(|d| d >= self.threshold_secs.max(1.0) as f64)
            }
            AutoRuleMatch::UrlDomain => {
                let needle = self.pattern.trim().to_lowercase();
                !needle.is_empty() && it.url.to_lowercase().contains(&needle)
            }
            AutoRuleMatch::NameContains => {
                let needle = self.pattern.trim().to_lowercase();
                !needle.is_empty()
                    && (it.name.to_lowercase().contains(&needle) || it.file_name.to_lowercase().contains(&needle))
            }
            AutoRuleMatch::ExtensionIs => {
                let item_ext = it.ext.trim().trim_start_matches('.').to_ascii_lowercase();
                !item_ext.is_empty()
                    && self
                        .pattern
                        .split([',', '，', '、', ' '])
                        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
                        .any(|e| !e.is_empty() && e == item_ext)
            }
        }
    }
}

pub fn preset_auto_rules() -> Vec<AutoImportRule> {
    vec![
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::VerticalMedia,
            pattern: String::new(),
            threshold_secs: 15.0,
            folder_name: String::new(),
            tags_text: "Shorts".into(),
        },
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::ShortAudioSfx,
            pattern: String::new(),
            threshold_secs: 15.0,
            folder_name: t!("音效").into(),
            tags_text: t!("音效").into(),
        },
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::LongAudioBgm,
            pattern: String::new(),
            threshold_secs: 45.0,
            folder_name: "BGM".into(),
            tags_text: "BGM".into(),
        },
        AutoImportRule {
            enabled: true,
            condition: AutoRuleMatch::ExtensionIs,
            pattern: "cube,3dl".into(),
            threshold_secs: 15.0,
            folder_name: "LUT".into(),
            tags_text: "LUT".into(),
        },
    ]
}
