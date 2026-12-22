use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_BASE_URL: &str = "https://kylebing.cn/wubi/portal/";
pub const CONFIG_DIR_NAME: &str = "wubi-dict-editor";
pub const CONFIG_FILE_NAME: &str = "config.json";
pub const CONFIG_DICT_MAP_FILE_NAME: &str = "dict_map.txt";
pub const SYNC_MAX_WORD_COUNT: usize = 40_000;
pub const USER_DICT_FILE_NAME: &str = "wubi86_jidian_user.dict.yaml";
pub const EXTRA_DICT_FILE_NAME: &str = "wubi86_jidian_extra.dict.yaml";
pub const WEASEL_DEPLOYER: &str = "WeaselDeployer.exe";

const LEGACY_ONLINE_BASE_URLS: &[&str] = &[
    "https://kylebing.cn/portal/wubi/",
    "https://kylebing.cn/portal-wubi/",
    "https://kylebing.cn/wubi-manager/",
    "https://kylebing.cn/portal/",
    "https://kylebing.cn/wubi/",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNamePair {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WordOperationVisibility {
    #[serde(default = "default_true")]
    pub move_up_down: bool,
    #[serde(default = "default_true")]
    pub swap_priority: bool,
    #[serde(default = "default_true")]
    pub edit: bool,
    #[serde(default = "default_true")]
    pub delete: bool,
}

impl Default for WordOperationVisibility {
    fn default() -> Self {
        Self {
            move_up_down: true,
            swap_priority: true,
            edit: true,
            delete: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_init_file_name")]
    pub init_file_name: String,
    #[serde(default = "default_base_url", rename = "baseURL")]
    pub base_url: String,
    #[serde(default)]
    pub auto_deploy_on_add: bool,
    #[serde(default)]
    pub auto_deploy_on_delete: bool,
    #[serde(default)]
    pub auto_deploy_on_edit: bool,
    #[serde(default = "default_true")]
    pub auto_deploy_on_save: bool,
    #[serde(default)]
    pub auto_sync_user_dict: bool,
    #[serde(default = "default_enter_key_behavior")]
    pub enter_key_behavior: String,
    #[serde(default)]
    pub rime_home_dir: String,
    #[serde(default)]
    pub rime_exec_dir: String,
    #[serde(default = "default_search_method")]
    pub search_method: String,
    #[serde(default = "default_chosen_group_index")]
    pub chosen_group_index: i64,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_font_size")]
    pub font_size: i32,
    #[serde(default)]
    pub word_operations: WordOperationVisibility,
    #[serde(default)]
    pub has_set_dict_map: bool,
    #[serde(default = "default_true")]
    pub is_tool_panel_showing: bool,
    #[serde(default)]
    pub file_name_list: Vec<FileNamePair>,
    #[serde(default = "default_main_dict_file_name")]
    pub main_dict_file_name: String,
    #[serde(default = "default_pinyin_dict_file_name")]
    pub pinyin_dict_file_name: String,
    /// 可拆分分析：按码表文件名记住排除的分组名
    #[serde(default)]
    pub compound_exclude_groups: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub user_info: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_init_file_name() -> String {
    USER_DICT_FILE_NAME.to_string()
}
fn default_base_url() -> String {
    DEFAULT_BASE_URL.to_string()
}
fn default_true() -> bool {
    true
}
fn default_enter_key_behavior() -> String {
    "add".to_string()
}
fn default_search_method() -> String {
    "both".to_string()
}
fn default_chosen_group_index() -> i64 {
    -1
}
fn default_theme() -> String {
    "auto".to_string()
}
fn default_font_size() -> i32 {
    13
}
fn default_main_dict_file_name() -> String {
    "wubi86_jidian.dict.yaml".to_string()
}
fn default_pinyin_dict_file_name() -> String {
    "pinyin_simp.dict.yaml".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            init_file_name: default_init_file_name(),
            base_url: default_base_url(),
            auto_deploy_on_add: false,
            auto_deploy_on_delete: false,
            auto_deploy_on_edit: false,
            auto_deploy_on_save: true,
            auto_sync_user_dict: false,
            enter_key_behavior: default_enter_key_behavior(),
            rime_home_dir: String::new(),
            rime_exec_dir: String::new(),
            search_method: default_search_method(),
            chosen_group_index: -1,
            theme: default_theme(),
            font_size: 13,
            word_operations: WordOperationVisibility::default(),
            has_set_dict_map: false,
            is_tool_panel_showing: true,
            file_name_list: Vec::new(),
            main_dict_file_name: default_main_dict_file_name(),
            pinyin_dict_file_name: default_pinyin_dict_file_name(),
            compound_exclude_groups: BTreeMap::new(),
            user_info: None,
            extra: Map::new(),
        }
    }
}

pub fn migrate_base_url(base_url: &str) -> String {
    let mut base = base_url.trim().to_string();
    if base.is_empty() {
        return DEFAULT_BASE_URL.to_string();
    }
    if let Some(rest) = base.strip_prefix("http://kylebing.cn/") {
        base = format!("https://kylebing.cn/{rest}");
    }
    let with_slash = if base.ends_with('/') {
        base.clone()
    } else {
        format!("{base}/")
    };
    if with_slash == DEFAULT_BASE_URL {
        return DEFAULT_BASE_URL.to_string();
    }
    if LEGACY_ONLINE_BASE_URLS
        .iter()
        .any(|prefix| with_slash == *prefix || with_slash.starts_with(prefix))
    {
        return DEFAULT_BASE_URL.to_string();
    }
    base
}

pub fn resolve_base_url(base_url: &str) -> String {
    let mut base = migrate_base_url(if base_url.trim().is_empty() {
        DEFAULT_BASE_URL
    } else {
        base_url
    });
    if !base.ends_with('/') {
        base.push('/');
    }
    base
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

pub fn get_app_config_dir() -> PathBuf {
    home_dir().join(CONFIG_DIR_NAME)
}

pub fn read_config_file() -> AppConfig {
    let path = get_app_config_dir().join(CONFIG_FILE_NAME);
    let Ok(content) = fs::read_to_string(&path) else {
        return AppConfig::default();
    };
    let mut config: AppConfig = serde_json::from_str(&content).unwrap_or_default();
    let migrated = migrate_base_url(&config.base_url);
    if migrated != config.base_url {
        config.base_url = migrated;
        let _ = write_config_file(&config);
    }
    config
}

pub fn write_config_file(config: &AppConfig) -> Result<(), String> {
    let dir = get_app_config_dir();
    if !dir.exists() {
        fs::create_dir_all(&dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    let path = dir.join(CONFIG_FILE_NAME);
    let text = serde_json::to_string_pretty(config).map_err(|e| format!("序列化配置失败: {e}"))?;
    fs::write(&path, text).map_err(|e| format!("写入配置文件失败: {e}"))
}

pub fn persist_renewed_token(new_token: &str) -> Option<AppConfig> {
    if new_token.is_empty() {
        return None;
    }
    let mut config = read_config_file();
    let user_obj = config.user_info.as_mut()?.as_object_mut()?;
    let old = user_obj.get("token").and_then(|v| v.as_str()).unwrap_or("");
    if old == new_token {
        return None;
    }
    user_obj.insert("token".to_string(), Value::String(new_token.to_string()));
    if write_config_file(&config).is_ok() {
        Some(config)
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutHomes {
    pub rime: String,
    pub meifeng: String,
    pub platform: String,
}

pub fn get_shortcut_homes() -> ShortcutHomes {
    let home = home_dir();
    #[cfg(target_os = "macos")]
    {
        ShortcutHomes {
            rime: home.join("Library").join("Rime").to_string_lossy().to_string(),
            meifeng: home
                .join("Library")
                .join("Application Support")
                .join("MeifengWubi")
                .join("rime")
                .to_string_lossy()
                .to_string(),
            platform: "darwin".to_string(),
        }
    }
    #[cfg(target_os = "windows")]
    {
        ShortcutHomes {
            rime: home
                .join("AppData")
                .join("Roaming")
                .join("Rime")
                .to_string_lossy()
                .to_string(),
            meifeng: home
                .join("AppData")
                .join("Roaming")
                .join("MeifengWubi")
                .join("rime")
                .to_string_lossy()
                .to_string(),
            platform: "win32".to_string(),
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        ShortcutHomes {
            rime: home
                .join(".config")
                .join("ibus")
                .join("rime")
                .to_string_lossy()
                .to_string(),
            meifeng: home
                .join(".config")
                .join("MeifengWubi")
                .join("rime")
                .to_string_lossy()
                .to_string(),
            platform: "linux".to_string(),
        }
    }
}

pub fn get_rime_config_dir(config: &AppConfig) -> PathBuf {
    if !config.rime_home_dir.trim().is_empty() {
        return PathBuf::from(config.rime_home_dir.trim());
    }
    PathBuf::from(get_shortcut_homes().rime)
}

pub fn get_label_name_from_file_name(file_name: &str) -> String {
    match file_name {
        "wubi86_jidian_user_hamster.dict.yaml" => "iOS仓".to_string(),
        "wubi86_jidian_user.dict.yaml" => "❤ 用户词库".to_string(),
        "wubi86_jidian_extra.dict.yaml" => "分类词库".to_string(),
        "wubi86_jidian.dict.yaml" => "极点主表".to_string(),
        "pinyin_simp.dict.yaml" => "pīnyīn 词库".to_string(),
        "wubi86_jidian_english.dict.yaml" => "英文".to_string(),
        "wubi86_jidian_extra_district.dict.yaml" => "扩展-行政区域".to_string(),
        "test_main.dict.yaml" => "测试 - 主表 ⛳".to_string(),
        "test_group.dict.yaml" => "测试 - 分组 ⛳".to_string(),
        "test.dict.yaml" => "测试 - 普通 ⛳".to_string(),
        _ => file_name
            .strip_suffix(".dict.yaml")
            .unwrap_or(file_name)
            .to_string(),
    }
}

pub fn list_dict_files(config: &AppConfig) -> Vec<FileNamePair> {
    let dir = get_rime_config_dir(config);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut list: Vec<FileNamePair> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.contains(".dict.yaml") && name != ".dict.yaml" {
                Some(FileNamePair {
                    name: get_label_name_from_file_name(&name),
                    path: name,
                })
            } else {
                None
            }
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

fn parse_weasel_version(folder_name: &str) -> Option<Vec<u32>> {
    let bytes = folder_name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut dots = 0;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                if bytes[i] == b'.' {
                    dots += 1;
                }
                i += 1;
            }
            if dots >= 1 {
                let slice = &folder_name[start..i];
                let parts: Vec<u32> = slice
                    .split('.')
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse::<u32>().ok())
                    .collect();
                if parts.len() >= 2 {
                    return Some(parts);
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn is_valid_weasel_dir(dir: &Path) -> bool {
    dir.join(WEASEL_DEPLOYER).is_file()
}

fn list_weasel_install_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if path.is_dir() && name.contains("weasel") && is_valid_weasel_dir(&path) {
                Some(path)
            } else {
                None
            }
        })
        .collect()
}

fn pick_latest_weasel_dir(mut candidates: Vec<PathBuf>) -> Option<PathBuf> {
    if candidates.is_empty() {
        return None;
    }
    candidates.sort_by(|a, b| {
        let va = a.file_name().and_then(|s| parse_weasel_version(&s.to_string_lossy()));
        let vb = b.file_name().and_then(|s| parse_weasel_version(&s.to_string_lossy()));
        if let (Some(va), Some(vb)) = (va, vb) {
            let len = va.len().max(vb.len());
            for i in 0..len {
                let x = *va.get(i).unwrap_or(&0);
                let y = *vb.get(i).unwrap_or(&0);
                if x != y {
                    return x.cmp(&y);
                }
            }
        }
        let ma = fs::metadata(a.join(WEASEL_DEPLOYER)).and_then(|m| m.modified()).ok();
        let mb = fs::metadata(b.join(WEASEL_DEPLOYER)).and_then(|m| m.modified()).ok();
        ma.cmp(&mb)
    });
    candidates.pop()
}

pub fn normalize_configured_exec_dir(config_dir: &str) -> Option<PathBuf> {
    let trimmed = config_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    if !path.is_dir() {
        return None;
    }
    if is_valid_weasel_dir(&path) {
        return Some(path);
    }
    pick_latest_weasel_dir(list_weasel_install_dirs(&path))
}

#[cfg(target_os = "windows")]
pub fn get_rime_exec_dir(config_dir: &str) -> Option<PathBuf> {
    if let Some(dir) = normalize_configured_exec_dir(config_dir) {
        return Some(dir);
    }
    if let Ok(output) = Command::new("where").arg(WEASEL_DEPLOYER).output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(line) = stdout.lines().map(|l| l.trim()).find(|l| !l.is_empty()) {
                let p = PathBuf::from(line);
                if let Some(parent) = p.parent() {
                    if is_valid_weasel_dir(parent) {
                        return Some(parent.to_path_buf());
                    }
                }
            }
        }
    }
    let mut candidates = Vec::new();
    for root in ["C:/Program Files/Rime", "C:/Program Files (x86)/Rime"] {
        candidates.extend(list_weasel_install_dirs(Path::new(root)));
    }
    pick_latest_weasel_dir(candidates)
}

#[cfg(target_os = "macos")]
pub fn get_rime_exec_dir(_config_dir: &str) -> Option<PathBuf> {
    Some(PathBuf::from("/Library/Input Methods/Squirrel.app/Contents/MacOS"))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn get_rime_exec_dir(_config_dir: &str) -> Option<PathBuf> {
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyRimeResult {
    pub success: bool,
    pub message: String,
    pub exec_dir: Option<String>,
}

pub fn apply_rime(config: &AppConfig) -> ApplyRimeResult {
    let Some(dir) = get_rime_exec_dir(&config.rime_exec_dir) else {
        return ApplyRimeResult {
            success: false,
            message: "未找到 WeaselDeployer.exe，请在设置中指定输入法程序目录".to_string(),
            exec_dir: None,
        };
    };
    #[cfg(target_os = "macos")]
    {
        let bin = dir.join("Squirrel");
        let _ = Command::new(bin).arg("--reload").spawn();
        ApplyRimeResult {
            success: true,
            message: "已触发部署".to_string(),
            exec_dir: Some(dir.to_string_lossy().to_string()),
        }
    }
    #[cfg(target_os = "windows")]
    {
        let bin = dir.join(WEASEL_DEPLOYER);
        let _ = Command::new(bin).arg("/deploy").spawn();
        ApplyRimeResult {
            success: true,
            message: "已触发部署".to_string(),
            exec_dir: Some(dir.to_string_lossy().to_string()),
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        ApplyRimeResult {
            success: false,
            message: "当前系统不支持自动部署".to_string(),
            exec_dir: Some(dir.to_string_lossy().to_string()),
        }
    }
}

pub fn sync_base_file_path(app_data_dir: &Path, dict_file_path: &str) -> PathBuf {
    let dir = app_data_dir.join("sync-base");
    let _ = fs::create_dir_all(&dir);
    let key = if dict_file_path.is_empty() {
        "default"
    } else {
        dict_file_path
    };
    let encoded = STANDARD.encode(key.as_bytes()).replace('/', "_");
    dir.join(format!("{encoded}.yaml"))
}

pub fn sync_revision_file_path(app_data_dir: &Path, dict_file_path: &str) -> PathBuf {
    let mut p = sync_base_file_path(app_data_dir, dict_file_path);
    let name = p
        .file_name()
        .map(|n| format!("{}.rev", n.to_string_lossy()))
        .unwrap_or_else(|| "default.yaml.rev".to_string());
    p.set_file_name(name);
    p
}
