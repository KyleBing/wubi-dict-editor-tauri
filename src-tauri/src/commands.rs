use ahash::{AHashMap, AHashSet};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::analyze::{
    analyze_compound_splits, compound_indicator, filter_hits_by_kind, CompoundAnalysisReport,
    SPLIT_KIND_TWO_WORDS, SPLIT_KIND_WORD_CHAR,
};
use crate::batch_replace::{apply_batch_changes, plan_batch_replace, BatchReplacePreview};
use crate::api::{self, ApiResponse};
use crate::config::{
    self, apply_rime, get_app_config_dir, get_rime_config_dir, get_rime_exec_dir,
    get_shortcut_homes, list_dict_files, normalize_configured_exec_dir, read_config_file,
    sync_base_file_path, sync_revision_file_path, write_config_file, AppConfig, ApplyRimeResult,
    FileNamePair, ShortcutHomes, CONFIG_DICT_MAP_FILE_NAME, EXTRA_DICT_FILE_NAME,
    SYNC_MAX_WORD_COUNT, USER_DICT_FILE_NAME,
};
use crate::dict::{search_same_code_in_all_dicts, Dict, GroupMeta, SameCodeHit, Word, WordGroup};
use crate::dict_map::DictMap;
use crate::diff::{
    apply_chosen, compare_dicts, compare_dicts_with_options, incremental_merge, snapshot_dict,
    three_way_merge, DiffSummary,
};
use crate::pinyin::{add_words_to_pinyin_dict, PinyinAddReport};
use crate::state::{AppState, CompareRowDto, MainCompareMeta, MainCompareState, SessionMeta, ViewRowDto};

fn emit_config_updated(app: &AppHandle, config: &AppConfig) {
    let _ = app.emit("config-updated", config);
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    let cfg = read_config_file();
    if let Ok(mut guard) = state.inner.lock() {
        guard.config = cfg.clone();
    }
    cfg
}

#[tauri::command]
pub fn save_config(app: AppHandle, state: State<'_, AppState>, mut config: AppConfig) -> Result<AppConfig, String> {
    config.base_url = config::migrate_base_url(&config.base_url);
    write_config_file(&config)?;
    {
        let mut guard = state.inner.lock().map_err(|e| e.to_string())?;
        let rime_changed = guard.config.rime_home_dir != config.rime_home_dir;
        let main_changed = guard.config.main_dict_file_name != config.main_dict_file_name;
        let pinyin_changed = guard.config.pinyin_dict_file_name != config.pinyin_dict_file_name;
        guard.config = config.clone();
        if rime_changed {
            guard.file_list = list_dict_files(&config);
            guard.dict_main = None;
            guard.pinyin_dict = None;
            guard.target_dict = None;
        }
        if main_changed {
            guard.dict_main = None;
        }
        if pinyin_changed {
            guard.pinyin_dict = None;
        }
    }
    emit_config_updated(&app, &config);
    Ok(config)
}

#[tauri::command]
pub fn get_file_list(state: State<'_, AppState>) -> Vec<FileNamePair> {
    let mut guard = state.inner.lock().unwrap();
    let files = list_dict_files(&guard.config);
    guard.file_list = files.clone();
    files
}

#[tauri::command]
pub fn get_shortcut_homes_cmd() -> ShortcutHomes {
    get_shortcut_homes()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedExecDir {
    pub configured: String,
    pub resolved: String,
}

#[tauri::command]
pub fn resolve_rime_exec_dir(state: State<'_, AppState>) -> ResolvedExecDir {
    let guard = state.inner.lock().unwrap();
    let configured = guard.config.rime_exec_dir.clone();
    let resolved = get_rime_exec_dir(&configured)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    ResolvedExecDir {
        configured,
        resolved,
    }
}

#[tauri::command]
pub fn validate_rime_exec_dir(dir: String) -> Result<String, String> {
    normalize_configured_exec_dir(&dir)
        .map(|p| p.to_string_lossy().to_string())
        .ok_or_else(|| "所选目录中未找到 WeaselDeployer.exe".to_string())
}

#[tauri::command]
pub fn apply_rime_cmd(state: State<'_, AppState>) -> ApplyRimeResult {
    let cfg = state.inner.lock().unwrap().config.clone();
    apply_rime(&cfg)
}

#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, kind: String) -> Result<(), String> {
    let cfg = state.inner.lock().unwrap().config.clone();
    let path: PathBuf = match kind.as_str() {
        "rime" => get_rime_config_dir(&cfg),
        "exec" => get_rime_exec_dir(&cfg.rime_exec_dir)
            .ok_or_else(|| "未找到 Rime 程序目录".to_string())?,
        "config" => {
            let d = get_app_config_dir();
            let _ = fs::create_dir_all(&d);
            d
        }
        _ => return Err("未知目录类型".to_string()),
    };
    open_path_system(&path)
}

#[tauri::command]
pub fn open_dict_outside(state: State<'_, AppState>, file_name: String) -> Result<(), String> {
    let cfg = state.inner.lock().unwrap().config.clone();
    let p = PathBuf::from(&file_name);
    let full = if p.is_absolute() {
        p
    } else {
        get_rime_config_dir(&cfg).join(file_name)
    };
    open_path_system(&full)
}

pub fn open_path_system(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("打开失败: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| format!("打开失败: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("打开失败: {e}"))?;
        Ok(())
    }
}

pub fn load_initial_dict_map(config: &AppConfig) -> DictMap {
    let map_path = get_app_config_dir().join(CONFIG_DICT_MAP_FILE_NAME);
    if let Ok(content) = fs::read_to_string(&map_path) {
        if !content.is_empty() {
            return DictMap::load_from_dict_map_file(&content);
        }
    }
    let default_dict = get_rime_config_dir(config).join("wubi86_jidian.dict.yaml");
    if let Ok(content) = fs::read_to_string(&default_dict) {
        if !content.is_empty() {
            return DictMap::build_from_rime_dict(&content);
        }
    }
    DictMap::default()
}

#[tauri::command]
pub async fn reload_dict_map(state: State<'_, AppState>) -> Result<usize, String> {
    let cfg = state.inner.lock().unwrap().config.clone();
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let dm = load_initial_dict_map(&cfg);
        let count = dm.character_map.len();
        inner.lock().unwrap().dict_map = dm;
        Ok(count)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn import_dict_map_file(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<usize, String> {
    let inner = state.inner.clone();
    let (count, cfg) = tokio::task::spawn_blocking(move || -> Result<(usize, AppConfig), String> {
        let content = fs::read_to_string(&file_path).map_err(|e| format!("读取参考码表失败: {e}"))?;
        let dm = DictMap::build_from_rime_dict(&content);
        let exported = dm.to_export_string();
        let dir = get_app_config_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
        fs::write(dir.join(CONFIG_DICT_MAP_FILE_NAME), exported)
            .map_err(|e| format!("保存字典文件失败: {e}"))?;
        let count = dm.character_map.len();
        let mut guard = inner.lock().unwrap();
        guard.dict_map = dm;
        guard.config.has_set_dict_map = true;
        let cfg = guard.config.clone();
        let _ = write_config_file(&cfg);
        Ok((count, cfg))
    })
    .await
    .map_err(|e| e.to_string())??;
    emit_config_updated(&app, &cfg);
    let _ = app.emit("dict-map-updated", count);
    Ok(count)
}

#[tauri::command]
pub fn decode_word_cmd(state: State<'_, AppState>, word: String) -> String {
    state.inner.lock().unwrap().dict_map.decode_word(&word)
}

#[tauri::command]
pub async fn load_main_dict_file(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: Option<String>,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| get_app_config_dir());
    let (meta, need_bg_main) = tokio::task::spawn_blocking(move || -> Result<(SessionMeta, Option<String>), String> {
        let cfg = inner.lock().unwrap().config.clone();
        let target_name = file_name
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cfg.init_file_name.clone());
        let rime_dir = get_rime_config_dir(&cfg);
        let full_path = rime_dir.join(&target_name);
        let content = fs::read_to_string(&full_path)
            .map_err(|e| format!("读取码表失败 ({target_name}): {e}"))?;
        let full_path_str = full_path.to_string_lossy().to_string();
        let mut dict = Dict::parse_yaml(&content, &target_name, &full_path_str, false)?;
        // 扩展词库：合并同 category_id 的碎片分组，并写回文件
        if target_name == EXTRA_DICT_FILE_NAME && dict.coalesce_groups_by_id() {
            let yaml = dict.serialize_yaml();
            let _ = fs::write(&full_path, &yaml);
        }

        // 打开用户词库时若还没有基线，记一份当前内容
        if target_name == USER_DICT_FILE_NAME {
            let base_path = sync_base_file_path(&app_data_dir, &full_path_str);
            if !base_path.exists() {
                let _ = fs::write(&base_path, dict.serialize_yaml());
            }
        }

        let main_name = if cfg.main_dict_file_name.is_empty() {
            "wubi86_jidian.dict.yaml".to_string()
        } else {
            cfg.main_dict_file_name.clone()
        };

        let mut guard = inner.lock().unwrap();
        if target_name == main_name {
            guard.dict_main = Some(dict.clone());
        }
        let chosen_group = guard.config.chosen_group_index;
        guard.main_session.set_dict(dict, chosen_group);
        guard.main_compare = None;
        let meta = guard.main_session.meta();

        let need_bg = match guard.dict_main.as_ref() {
            Some(m) if m.file_name == main_name => None,
            _ if target_name != main_name => Some(main_name),
            _ => None,
        };
        Ok((meta, need_bg))
    })
    .await
    .map_err(|e| e.to_string())??;

    // 后台预加载主码表（用于重码提示 / 工具去重）
    if let Some(main_name) = need_bg_main {
        let inner2 = state.inner.clone();
        tokio::task::spawn_blocking(move || {
            let cfg = inner2.lock().unwrap().config.clone();
            let full_path = get_rime_config_dir(&cfg).join(&main_name);
            if let Ok(content) = fs::read_to_string(&full_path) {
                if let Ok(d) = Dict::parse_yaml(&content, &main_name, &full_path.to_string_lossy(), true) {
                    inner2.lock().unwrap().dict_main = Some(d);
                }
            }
        });
    }

    Ok(meta)
}

#[tauri::command]
pub async fn load_tool_dict_file(
    state: State<'_, AppState>,
    file_path: String,
    separator: String,
    format: String,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<SessionMeta, String> {
        let content = fs::read_to_string(&file_path).map_err(|e| format!("读取文件失败: {e}"))?;
        let file_name = Path::new(&file_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| file_path.clone());
        let dict = Dict::parse_other(&content, &file_name, &file_path, &separator, &format);
        let mut guard = inner.lock().unwrap();
        guard.tool_session.set_dict(dict, -1);
        Ok(guard.tool_session.meta())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_session_meta(state: State<'_, AppState>, session: String) -> SessionMeta {
    let guard = state.inner.lock().unwrap();
    AppState::session_ref(&guard, &session).meta()
}

#[tauri::command]
pub fn get_view_slice(
    state: State<'_, AppState>,
    session: String,
    offset: usize,
    limit: usize,
) -> Vec<ViewRowDto> {
    let guard = state.inner.lock().unwrap();
    AppState::session_ref(&guard, &session).get_slice(offset, limit)
}

#[tauri::command]
pub fn get_word_by_id(state: State<'_, AppState>, session: String, word_id: u64) -> Option<Word> {
    let guard = state.inner.lock().unwrap();
    AppState::session_ref(&guard, &session)
        .dict
        .as_ref()
        .and_then(|d| d.get_word(word_id).cloned())
}

#[tauri::command]
pub fn refresh_view(state: State<'_, AppState>, session: String) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    s.selection.clear();
    s.rebuild_all_view();
    s.bump();
    s.meta()
}

#[tauri::command]
pub fn set_active_group(
    app: AppHandle,
    state: State<'_, AppState>,
    session: String,
    group_index: i64,
) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let meta = {
        let s = AppState::session_mut(&mut guard, &session);
        s.active_group_index = group_index;
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        s.meta()
    };
    if session == "main" {
        guard.config.chosen_group_index = group_index;
        let cfg = guard.config.clone();
        drop(guard);
        let _ = write_config_file(&cfg);
        emit_config_updated(&app, &cfg);
    }
    meta
}

#[tauri::command]
pub async fn search_words(
    state: State<'_, AppState>,
    session: String,
    code: String,
    word: String,
    regex: Option<bool>,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    let use_regex = regex.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let method = guard.config.search_method.clone();
        let s = AppState::session_mut(&mut guard, &session);
        s.apply_search(&code, &word, &method, use_regex)?;
        Ok(s.meta())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn filter_by_length(
    state: State<'_, AppState>,
    session: String,
    length: usize,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let s = AppState::session_mut(&mut guard, &session);
        s.apply_length_filter(length);
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn select_toggle(state: State<'_, AppState>, session: String, word_id: u64) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    if !s.selection.remove(&word_id) {
        s.selection.insert(word_id);
    }
    s.bump();
    s.meta()
}

#[tauri::command]
pub fn select_range(
    state: State<'_, AppState>,
    session: String,
    from_row: usize,
    to_row: usize,
) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    s.select_range(from_row, to_row);
    s.meta()
}

#[tauri::command]
pub fn select_all(state: State<'_, AppState>, session: String) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    s.select_all();
    s.meta()
}

#[tauri::command]
pub fn select_group(state: State<'_, AppState>, session: String, group_index: i64) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    s.select_group(group_index);
    s.meta()
}

#[tauri::command]
pub fn select_clear(state: State<'_, AppState>, session: String) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    s.selection.clear();
    s.bump();
    s.meta()
}

#[tauri::command]
pub fn select_invert(state: State<'_, AppState>, session: String) -> SessionMeta {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    s.select_invert();
    s.meta()
}

#[tauri::command]
pub fn get_selected_word_ids(state: State<'_, AppState>, session: String) -> Vec<u64> {
    let guard = state.inner.lock().unwrap();
    let s = AppState::session_ref(&guard, &session);
    let mut ids: Vec<u64> = s.selection.iter().copied().collect();
    ids.sort_unstable();
    ids
}

#[tauri::command]
pub fn add_word(
    state: State<'_, AppState>,
    session: String,
    word: String,
    code: String,
    priority: String,
    note: String,
) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    let active_group = s.active_group_index;
    let dict = s.dict.as_mut().ok_or("未载入码表")?;
    if session == "tool" {
        dict.sort(-1);
    }
    dict.add_new_word(word, code, priority, note, active_group);
    s.selection.clear();
    s.rebuild_all_view();
    s.bump();
    Ok(s.meta())
}

#[tauri::command]
pub fn update_word(
    state: State<'_, AppState>,
    session: String,
    id: u64,
    word: String,
    code: String,
    priority: String,
    note: String,
) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    let dict = s.dict.as_mut().ok_or("未载入码表")?;
    dict.update_word(id, word, code, priority, note);
    s.bump();
    Ok(s.meta())
}

fn batch_replace_selected_only(scope: Option<&str>) -> Result<bool, String> {
    match scope.unwrap_or("all") {
        "all" | "" => Ok(false),
        "selected" => Ok(true),
        _ => Err("请选择应用于全部或选中词条".to_string()),
    }
}

fn batch_replace_plan(
    state: &AppState,
    session: &str,
    field: &str,
    pattern: &str,
    replacement: &str,
    ignore_case: bool,
    replace_all: bool,
    selected_only: bool,
    use_regex: bool,
) -> Result<(BatchReplacePreview, Vec<crate::batch_replace::BatchReplaceChange>), String> {
    let guard = state.inner.lock().unwrap();
    let s = AppState::session_ref(&guard, session);
    let dict = s.dict.as_ref().ok_or("未载入码表")?;
    let ids = s.replace_target_ids(selected_only);
    if selected_only && ids.is_empty() {
        return Err("未选中词条".to_string());
    }
    plan_batch_replace(
        dict,
        &ids,
        field,
        pattern,
        replacement,
        ignore_case,
        replace_all,
        use_regex,
    )
}

/// 预览正则替换，不改码表。scope 为 all（当前列表）或 selected（选中词条）。
#[tauri::command]
pub fn preview_batch_replace(
    state: State<'_, AppState>,
    session: String,
    field: String,
    pattern: String,
    replacement: String,
    ignore_case: Option<bool>,
    replace_all: Option<bool>,
    scope: Option<String>,
    regex: Option<bool>,
) -> Result<BatchReplacePreview, String> {
    let selected_only = batch_replace_selected_only(scope.as_deref())?;
    let (preview, _) = batch_replace_plan(
        &state,
        &session,
        &field,
        &pattern,
        &replacement,
        ignore_case.unwrap_or(false),
        replace_all.unwrap_or(true),
        selected_only,
        regex.unwrap_or(false),
    )?;
    Ok(preview)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReplaceApplyResult {
    pub changed: usize,
    pub meta: SessionMeta,
}

/// 对当前列表或选中词条做正则替换。管理员处理扩展词库时同步线上。
#[tauri::command]
pub async fn apply_batch_replace(
    app: AppHandle,
    state: State<'_, AppState>,
    session: String,
    field: String,
    pattern: String,
    replacement: String,
    ignore_case: Option<bool>,
    replace_all: Option<bool>,
    scope: Option<String>,
    regex: Option<bool>,
) -> Result<BatchReplaceApplyResult, String> {
    let ignore_case = ignore_case.unwrap_or(false);
    let replace_all = replace_all.unwrap_or(true);
    let selected_only = batch_replace_selected_only(scope.as_deref())?;
    let (preview, changes) = batch_replace_plan(
        &state,
        &session,
        &field,
        &pattern,
        &replacement,
        ignore_case,
        replace_all,
        selected_only,
        regex.unwrap_or(false),
    )?;
    if changes.is_empty() {
        let guard = state.inner.lock().unwrap();
        let meta = AppState::session_ref(&guard, &session).meta();
        return Ok(BatchReplaceApplyResult { changed: 0, meta });
    }

    let sync_online = {
        let guard = state.inner.lock().unwrap();
        let s = AppState::session_ref(&guard, &session);
        let is_extra = s
            .dict
            .as_ref()
            .map(|d| d.file_name == EXTRA_DICT_FILE_NAME)
            .unwrap_or(false);
        is_extra && user_is_admin(&guard.config.user_info)
    };

    if sync_online {
        let (base_url, user_info) = {
            let guard = state.inner.lock().unwrap();
            (guard.config.base_url.clone(), guard.config.user_info.clone())
        };
        for c in &changes {
            let cat_id = {
                let guard = state.inner.lock().unwrap();
                let d = AppState::session_ref(&guard, &session)
                    .dict
                    .as_ref()
                    .ok_or("未载入码表")?;
                let mut found = None;
                for g in &d.groups {
                    if g.dict.iter().any(|w| w.id == c.id) {
                        found = Some(g.id);
                        break;
                    }
                }
                found.ok_or_else(|| format!("找不到词条 {} 所属分类", c.id))?
            };
            let body = json!({
                "id": c.id,
                "word": c.word,
                "code": c.code,
                "priority": parse_priority_i64(&c.priority),
                "comment": c.note,
                "category_id": cat_id,
                "up": 0,
                "down": 0,
            });
            let res = api::request_json(
                &state.http,
                Method::PUT,
                &base_url,
                "word/modify",
                user_info.as_ref(),
                None,
                Some(&body),
            )
            .await
            .map_err(|e| e.message)?;
            handle_renewed(&app, &state, &res);
            if !res.success {
                return Err(if res.message.is_empty() {
                    format!("线上修改失败（已处理到词条 {}）", c.id)
                } else {
                    res.message
                });
            }
        }
    }

    let (cfg, yaml, save_extra, meta) = {
        let mut guard = state.inner.lock().unwrap();
        let cfg = guard.config.clone();
        let s = AppState::session_mut(&mut guard, &session);
        let (save_extra, yaml) = {
            let dict = s.dict.as_mut().ok_or("未载入码表")?;
            apply_batch_changes(dict, &changes);
            let save_extra = dict.file_name == EXTRA_DICT_FILE_NAME && sync_online;
            let yaml = if save_extra {
                dict.serialize_yaml()
            } else {
                String::new()
            };
            (save_extra, yaml)
        };
        // 保留当前搜索/筛选列表，只刷新词条内容
        s.bump();
        (cfg, yaml, save_extra, s.meta())
    };
    if save_extra {
        fs::write(get_rime_config_dir(&cfg).join(EXTRA_DICT_FILE_NAME), yaml)
            .map_err(|e| format!("保存本地扩展词库失败: {e}"))?;
        if cfg.auto_deploy_on_save || cfg.auto_deploy_on_edit {
            let _ = apply_rime(&cfg);
        }
    }
    let _ = preview;
    Ok(BatchReplaceApplyResult {
        changed: changes.len(),
        meta,
    })
}

#[tauri::command]
pub fn delete_word(state: State<'_, AppState>, session: String, word_id: u64) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    let mut ids = AHashSet::new();
    ids.insert(word_id);
    s.selection.remove(&word_id);
    if let Some(d) = s.dict.as_mut() {
        d.delete_words(&ids);
    }
    s.rebuild_all_view();
    s.bump();
    Ok(s.meta())
}

#[tauri::command]
pub fn delete_selected(state: State<'_, AppState>, session: String) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    let ids = std::mem::take(&mut s.selection);
    if let Some(d) = s.dict.as_mut() {
        d.delete_words(&ids);
    }
    s.rebuild_all_view();
    s.bump();
    Ok(s.meta())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveWordResult {
    pub message: String,
    pub meta: SessionMeta,
}

#[tauri::command]
pub fn move_word(
    state: State<'_, AppState>,
    session: String,
    word_id: u64,
    direction: String,
    switch_priority: bool,
) -> MoveWordResult {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    let message = s.move_word(word_id, &direction, switch_priority);
    MoveWordResult {
        message,
        meta: s.meta(),
    }
}

#[tauri::command]
pub async fn sort_dict(state: State<'_, AppState>, session: String) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let s = AppState::session_mut(&mut guard, &session);
        let group_idx = s.active_group_index;
        if let Some(d) = s.dict.as_mut() {
            d.sort(group_idx);
        }
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn shuffle_dict(state: State<'_, AppState>, session: String) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let s = AppState::session_mut(&mut guard, &session);
        if let Some(d) = s.dict.as_mut() {
            d.shuffle();
        }
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_common_priority(state: State<'_, AppState>, session: String) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let s = AppState::session_mut(&mut guard, &session);
        if let Some(d) = s.dict.as_mut() {
            d.add_common_priority();
        }
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_repetition(
    state: State<'_, AppState>,
    session: String,
    filter_single: bool,
    with_all: bool,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let s = AppState::session_mut(&mut guard, &session);
        s.apply_repetition(filter_single, with_all);
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_same_code_with_single(
    state: State<'_, AppState>,
    session: String,
    mode: Option<String>,
    common_tier: Option<String>,
    only_without_shorter: Option<bool>,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let s = AppState::session_mut(&mut guard, &session);
        s.apply_same_code_filtered_opts(
            mode.as_deref().unwrap_or("all"),
            common_tier.as_deref(),
            only_without_shorter.unwrap_or(false),
        );
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_error_words(
    state: State<'_, AppState>,
    session: String,
    single: bool,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let dm = guard.dict_map.clone();
        let s = AppState::session_mut(&mut guard, &session);
        s.apply_error_words(&dm, single);
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompoundAnalyzeResult {
    pub report: CompoundAnalysisReport,
    pub meta: SessionMeta,
}

/// 词库分析：词条是否可由两个已有词条组成，并标注拆分词是否为其编码首位。
/// 语料 = 配置主词库 + 其 header `import_tables` 中的五笔词库。
/// `min_score`: 0=不限首位, 1=至少单侧首位, 2=双侧首位。
/// `split_kind`: `twoWords` | `wordChar` | `all`（默认 all）。
/// `exclude_group_names`: 这些分组不作为被拆分对象（仍计入语料）。
/// `same_code`: `any` 不限重码, `has` 仅有重码, `none` 仅无重码。
#[tauri::command]
pub async fn analyze_compound_entries(
    state: State<'_, AppState>,
    session: String,
    min_score: Option<u8>,
    split_kind: Option<String>,
    exclude_group_names: Option<Vec<String>>,
    same_code: Option<String>,
) -> Result<CompoundAnalyzeResult, String> {
    let min_score = min_score.unwrap_or(0).min(2);
    let split_kind = split_kind.unwrap_or_else(|| "all".to_string());
    let exclude_group_names = exclude_group_names.unwrap_or_default();
    let same_code = match same_code.unwrap_or_default().as_str() {
        "has" => "has".to_string(),
        "none" => "none".to_string(),
        _ => "any".to_string(),
    };
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<CompoundAnalyzeResult, String> {
        let (cfg, main_opt, current_opt) = {
            let guard = inner.lock().unwrap();
            let current = AppState::session_ref(&guard, &session).dict.clone();
            (guard.config.clone(), guard.dict_main.clone(), current)
        };
        let rime_dir = get_rime_config_dir(&cfg);
        let main_name = if cfg.main_dict_file_name.is_empty() {
            "wubi86_jidian.dict.yaml".to_string()
        } else {
            cfg.main_dict_file_name.clone()
        };
        let report = analyze_compound_splits(
            &rime_dir,
            &main_name,
            main_opt.as_ref(),
            current_opt.as_ref(),
            &exclude_group_names,
        )?;

        // 按拆分方式筛选后，再按词面取最优（同分时优先两词）
        let filtered = filter_hits_by_kind(&report.hits, &split_kind);
        let mut indicators: AHashMap<String, String> = AHashMap::new();
        let mut scores: AHashMap<String, u8> = AHashMap::new();
        for hit in filtered {
            let ind = compound_indicator(hit);
            let prefer_two = hit.split_kind == SPLIT_KIND_TWO_WORDS;
            let replace = match scores.get(&hit.word) {
                None => true,
                Some(&s) if hit.first_rank_score > s => true,
                Some(&s) if hit.first_rank_score == s && prefer_two => true,
                _ => false,
            };
            if replace {
                scores.insert(hit.word.clone(), hit.first_rank_score);
                indicators.insert(hit.word.clone(), ind);
            }
        }

        let exclude_set: AHashSet<String> = exclude_group_names.into_iter().collect();
        let title_kind = match split_kind.as_str() {
            x if x == SPLIT_KIND_TWO_WORDS => "两词",
            x if x == SPLIT_KIND_WORD_CHAR => "词+字",
            _ => "可拆分",
        };
        let mut guard = inner.lock().unwrap();
        let s = AppState::session_mut(&mut guard, &session);
        s.apply_compound_split(
            &indicators,
            min_score,
            &scores,
            &exclude_set,
            title_kind,
            &report.code_candidates,
            &same_code,
        );
        let meta = s.meta();
        Ok(CompoundAnalyzeResult { report, meta })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CorrectReport {
    pub corrected: usize,
    pub failed: usize,
    pub meta: SessionMeta,
}

#[tauri::command]
pub fn correct_selected_words(state: State<'_, AppState>, session: String) -> CorrectReport {
    let mut guard = state.inner.lock().unwrap();
    let dm = guard.dict_map.clone();
    let s = AppState::session_mut(&mut guard, &session);
    let selected = s.selection.clone();
    let mut corrected = 0usize;
    let mut failed = 0usize;

    let mut fix = |w: &mut Word| {
        if !selected.contains(&w.id) {
            return;
        }
        if w.word.chars().count() == 1 {
            let key = format!("{}-{}", w.word, w.code.len());
            if let Some(c) = dm.decode_word_single(&key) {
                w.code = c.to_string();
                corrected += 1;
            } else {
                w.code = "orz".to_string();
                failed += 1;
            }
        } else {
            let c = dm.decode_word(&w.word);
            if !c.is_empty() {
                w.code = c;
                corrected += 1;
            }
        }
    };

    if let Some(d) = s.dict.as_mut() {
        if d.is_group_mode {
            for g in &mut d.groups {
                for w in &mut g.dict {
                    fix(w);
                }
            }
        } else {
            for w in &mut d.words {
                fix(w);
            }
        }
        if corrected + failed > 0 {
            d.invalidate_indexes();
        }
    }
    s.bump();
    CorrectReport {
        corrected,
        failed,
        meta: s.meta(),
    }
}

#[tauri::command]
pub async fn generate_codes_for_all(state: State<'_, AppState>, session: String) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        let dm = guard.dict_map.clone();
        let s = AppState::session_mut(&mut guard, &session);
        if let Some(d) = s.dict.as_mut() {
            for w in &mut d.words {
                w.code = dm.decode_word(&w.word);
            }
            d.invalidate_indexes();
        }
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        s.meta()
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveReport {
    pub removed: usize,
    pub meta: SessionMeta,
}

#[tauri::command]
pub fn remove_priority_zero(state: State<'_, AppState>, session: String) -> RemoveReport {
    let mut guard = state.inner.lock().unwrap();
    let s = AppState::session_mut(&mut guard, &session);
    let removed = s.dict.as_mut().map(|d| d.remove_priority_zero()).unwrap_or(0);
    s.selection.clear();
    s.rebuild_all_view();
    s.bump();
    RemoveReport {
        removed,
        meta: s.meta(),
    }
}

#[tauri::command]
pub async fn remove_words_in_main_dict(state: State<'_, AppState>, session: String) -> Result<RemoveReport, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<RemoveReport, String> {
        let (cfg, has_main) = {
            let g = inner.lock().unwrap();
            (g.config.clone(), g.dict_main.is_some())
        };
        if !has_main {
            let main_name = if cfg.main_dict_file_name.is_empty() {
                "wubi86_jidian.dict.yaml".to_string()
            } else {
                cfg.main_dict_file_name.clone()
            };
            let full = get_rime_config_dir(&cfg).join(&main_name);
            let content = fs::read_to_string(&full).map_err(|e| format!("载入主码表失败: {e}"))?;
            let d = Dict::parse_yaml(&content, &main_name, &full.to_string_lossy(), true)?;
            inner.lock().unwrap().dict_main = Some(d);
        }
        let mut guard = inner.lock().unwrap();
        let word_set = guard
            .dict_main
            .as_mut()
            .ok_or("主码表未载入")?
            .get_word_set()
            .clone();
        let s = AppState::session_mut(&mut guard, &session);
        let removed = s.dict.as_mut().map(|d| d.remove_words_in_set(&word_set)).unwrap_or(0);
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        Ok(RemoveReport {
            removed,
            meta: s.meta(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn add_group_before(state: State<'_, AppState>, group_index: usize) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = &mut guard.main_session;
    let d = s.dict.as_mut().ok_or("未载入码表")?;
    d.add_group_before(group_index);
    s.rebuild_all_view();
    s.bump();
    Ok(s.meta())
}

#[tauri::command]
pub fn delete_group(state: State<'_, AppState>, group_id: u64) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = &mut guard.main_session;
    let d = s.dict.as_mut().ok_or("未载入码表")?;
    d.delete_group(group_id);
    s.active_group_index = -1;
    s.rebuild_all_view();
    s.bump();
    Ok(s.meta())
}

#[tauri::command]
pub fn rename_group(state: State<'_, AppState>, group_id: u64, name: String) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = &mut guard.main_session;
    let d = s.dict.as_mut().ok_or("未载入码表")?;
    d.rename_group(group_id, name);
    s.bump();
    Ok(s.meta())
}

fn with_active_group_follow(
    s: &mut crate::state::DictSession,
    mutate: impl FnOnce(&mut crate::dict::Dict) -> bool,
) {
    let active_id = s.dict.as_ref().and_then(|dict| {
        if s.active_group_index >= 0 {
            dict.groups.get(s.active_group_index as usize).map(|g| g.id)
        } else {
            None
        }
    });
    let new_active = {
        let Some(dict) = s.dict.as_mut() else { return };
        if !mutate(dict) {
            return;
        }
        active_id.and_then(|id| dict.groups.iter().position(|g| g.id == id))
    };
    if let Some(idx) = new_active {
        s.active_group_index = idx as i64;
    }
    s.rebuild_all_view();
    s.bump();
}

#[tauri::command]
pub fn move_group(state: State<'_, AppState>, group_id: u64, direction: String) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = &mut guard.main_session;
    if s.dict.is_none() {
        return Err("未载入码表".to_string());
    }
    with_active_group_follow(s, |d| d.move_group(group_id, &direction));
    Ok(s.meta())
}

#[tauri::command]
pub fn reorder_group(state: State<'_, AppState>, group_id: u64, to_index: usize) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let s = &mut guard.main_session;
    if s.dict.is_none() {
        return Err("未载入码表".to_string());
    }
    with_active_group_follow(s, |d| d.reorder_group(group_id, to_index));
    Ok(s.meta())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedundancyWord {
    pub id: String,
    pub word: String,
    pub code: String,
    pub priority: String,
    pub note: String,
    pub origin: String,
}

#[tauri::command]
pub fn get_words_redundancy(state: State<'_, AppState>, code: String) -> Vec<RedundancyWord> {
    let normalized: String = code.chars().filter(|c| c.is_ascii_alphabetic() || *c == ' ').collect();
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut guard = state.inner.lock().unwrap();
    let main_file = guard.config.main_dict_file_name.clone();
    let main_origin = guard
        .config
        .file_name_list
        .iter()
        .find(|p| p.path == main_file)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| config::get_label_name_from_file_name(&main_file));

    let mut out = Vec::new();
    if let Some(dm) = guard.dict_main.as_mut() {
        for w in dm.get_words_by_code(&normalized) {
            out.push(RedundancyWord {
                id: format!("m-{}", w.id),
                word: w.word,
                code: w.code,
                priority: w.priority,
                note: w.note,
                origin: main_origin.clone(),
            });
        }
    }
    if let Some(cur) = guard.main_session.dict.as_mut() {
        for w in cur.get_words_by_code(&normalized) {
            out.push(RedundancyWord {
                id: format!("c-{}", w.id),
                word: w.word,
                code: w.code,
                priority: w.priority,
                note: w.note,
                origin: "当前码表".to_string(),
            });
        }
    }
    out
}

#[tauri::command]
pub async fn search_same_code_all(state: State<'_, AppState>, code: String) -> Result<Vec<SameCodeHit>, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = inner.lock().unwrap();
        if guard.file_list.is_empty() {
            guard.file_list = list_dict_files(&guard.config);
        }
        let rime_dir = get_rime_config_dir(&guard.config);
        let files = guard.file_list.clone();
        drop(guard);
        search_same_code_in_all_dicts(&rime_dir, &files, &code)
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub file_name: String,
    pub deployed: bool,
}

#[tauri::command]
pub async fn save_main_dict(state: State<'_, AppState>) -> Result<SaveResult, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<SaveResult, String> {
        let (cfg, file_name, yaml, dict_clone) = {
            let guard = inner.lock().unwrap();
            let d = guard.main_session.dict.as_ref().ok_or("未载入码表")?;
            (guard.config.clone(), d.file_name.clone(), d.serialize_yaml(), d.clone())
        };
        let path = get_rime_config_dir(&cfg).join(&file_name);
        fs::write(&path, yaml).map_err(|e| format!("保存失败: {e}"))?;
        {
            let mut guard = inner.lock().unwrap();
            if file_name == cfg.main_dict_file_name {
                guard.dict_main = Some(dict_clone);
            }
            if let Some(cmp) = guard.main_compare.as_mut() {
                cmp.left_dirty = false;
            }
        }
        let deployed = if cfg.auto_deploy_on_save {
            apply_rime(&cfg).success
        } else {
            false
        };
        Ok(SaveResult { file_name, deployed })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_tool_dict(
    state: State<'_, AppState>,
    to_original: bool,
    separator: String,
    format: String,
    out_path: Option<String>,
) -> Result<String, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<String, String> {
        let (dest, content) = {
            let guard = inner.lock().unwrap();
            let d = guard.tool_session.dict.as_ref().ok_or("未载入码表")?;
            if to_original {
                (d.file_path.clone(), d.serialize_yaml())
            } else {
                let p = out_path.ok_or("缺少输出文件路径")?;
                (p, d.export_other(&separator, &format))
            }
        };
        fs::write(&dest, content).map_err(|e| format!("保存失败: {e}"))?;
        Ok(dest)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn generate_sql_file(state: State<'_, AppState>) -> Result<String, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<String, String> {
        let (cfg, sql) = {
            let guard = inner.lock().unwrap();
            let d = guard.main_session.dict.as_ref().ok_or("未载入码表")?;
            (guard.config.clone(), d.generate_sql())
        };
        let path = get_rime_config_dir(&cfg).join("sql.sql");
        fs::write(&path, sql).map_err(|e| format!("写入 sql.sql 失败: {e}"))?;
        Ok(path.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetDictInfo {
    pub file_name: String,
    pub is_group_mode: bool,
    pub groups: Vec<GroupMeta>,
}

#[tauri::command]
pub async fn load_target_dict(state: State<'_, AppState>, file_name: String) -> Result<TargetDictInfo, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<TargetDictInfo, String> {
        // 优先用内存中的码表（含未保存的新增/改名分组），避免移动目标列表落后于当前编辑状态
        {
            let mut guard = inner.lock().unwrap();
            let live = guard
                .main_session
                .dict
                .as_ref()
                .filter(|d| d.file_name == file_name)
                .or_else(|| {
                    guard
                        .tool_session
                        .dict
                        .as_ref()
                        .filter(|d| d.file_name == file_name)
                })
                .cloned();
            if let Some(d) = live {
                let info = TargetDictInfo {
                    file_name: d.file_name.clone(),
                    is_group_mode: d.is_group_mode,
                    groups: if d.is_group_mode {
                        d.group_metas()
                    } else {
                        Vec::new()
                    },
                };
                guard.target_dict = Some(d);
                return Ok(info);
            }
        }

        let cfg = inner.lock().unwrap().config.clone();
        let path = get_rime_config_dir(&cfg).join(&file_name);
        let content = fs::read_to_string(&path).map_err(|e| format!("读取目标码表失败: {e}"))?;
        let d = Dict::parse_yaml(&content, &file_name, &path.to_string_lossy(), false)?;
        let info = TargetDictInfo {
            file_name: d.file_name.clone(),
            is_group_mode: d.is_group_mode,
            groups: if d.is_group_mode { d.group_metas() } else { Vec::new() },
        };
        inner.lock().unwrap().target_dict = Some(d);
        Ok(info)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn move_selected_to_target(
    state: State<'_, AppState>,
    session: String,
    group_index: i64,
) -> Result<SessionMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<SessionMeta, String> {
        let mut guard = inner.lock().unwrap();
        let cfg = guard.config.clone();
        let target_name = guard
            .target_dict
            .as_ref()
            .ok_or("未选择目标码表")?
            .file_name
            .clone();

        let (selected_words, src_file_name, src_file_path) = {
            let s = AppState::session_ref(&guard, &session);
            let d = s.dict.as_ref().ok_or("未载入码表")?;
            (d.get_selected_words(&s.selection), d.file_name.clone(), d.file_path.clone())
        };
        if selected_words.is_empty() {
            return Err("未选中任何词条".to_string());
        }

        let rime_dir = get_rime_config_dir(&cfg);
        if session == "main" && src_file_name == target_name {
            let s = &mut guard.main_session;
            let ids = std::mem::take(&mut s.selection);
            let d = s.dict.as_mut().unwrap();
            d.delete_words(&ids);
            d.add_words_in_order(&selected_words, group_index);
            let yaml = d.serialize_yaml();
            fs::write(rime_dir.join(&src_file_name), yaml).map_err(|e| format!("保存失败: {e}"))?;
            s.rebuild_all_view();
            s.bump();
            let meta = s.meta();
            guard.target_dict = None;
            drop(guard);
            if cfg.auto_deploy_on_save {
                let _ = apply_rime(&cfg);
            }
            return Ok(meta);
        }

        // Cross-file move
        let target_yaml = {
            let td = guard.target_dict.as_mut().unwrap();
            td.add_words_in_order(&selected_words, group_index);
            td.serialize_yaml()
        };
        fs::write(rime_dir.join(&target_name), target_yaml).map_err(|e| format!("保存目标码表失败: {e}"))?;

        let (src_yaml, meta) = {
            let s = AppState::session_mut(&mut guard, &session);
            let ids = std::mem::take(&mut s.selection);
            let d = s.dict.as_mut().unwrap();
            d.delete_words(&ids);
            let yaml = d.serialize_yaml();
            s.rebuild_all_view();
            s.bump();
            (yaml, s.meta())
        };

        let src_dest = if session == "tool" {
            PathBuf::from(&src_file_path)
        } else {
            rime_dir.join(&src_file_name)
        };
        fs::write(src_dest, src_yaml).map_err(|e| format!("保存源码表失败: {e}"))?;
        guard.target_dict = None;
        drop(guard);
        if session == "main" && cfg.auto_deploy_on_save {
            let _ = apply_rime(&cfg);
        }
        Ok(meta)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn add_selection_to_pinyin(state: State<'_, AppState>) -> Result<PinyinAddReport, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<PinyinAddReport, String> {
        let (cfg, selected, cur_name, has_pinyin) = {
            let g = inner.lock().unwrap();
            let d = g.main_session.dict.as_ref().ok_or("未载入码表")?;
            let sel = d.get_selected_words(&g.main_session.selection);
            let cached = g
                .pinyin_dict
                .as_ref()
                .map(|p| p.file_name == g.config.pinyin_dict_file_name)
                .unwrap_or(false);
            (g.config.clone(), sel, d.file_name.clone(), cached)
        };
        if cfg.pinyin_dict_file_name.is_empty() {
            return Err("请先在设置中指定拼音词库".to_string());
        }
        if cur_name == cfg.pinyin_dict_file_name {
            return Err("拼音词库不能与当前码表相同".to_string());
        }
        if selected.is_empty() {
            return Err("未选中任何词条".to_string());
        }
        let rime_dir = get_rime_config_dir(&cfg);
        let pinyin_path = rime_dir.join(&cfg.pinyin_dict_file_name);
        if !has_pinyin {
            let content = fs::read_to_string(&pinyin_path)
                .map_err(|e| format!("载入拼音词库失败: {e}"))?;
            let pd = Dict::parse_yaml(
                &content,
                &cfg.pinyin_dict_file_name,
                &pinyin_path.to_string_lossy(),
                false,
            )?;
            inner.lock().unwrap().pinyin_dict = Some(pd);
        }
        let (report, yaml_opt) = {
            let mut g = inner.lock().unwrap();
            let pd = g.pinyin_dict.as_mut().unwrap();
            let report = add_words_to_pinyin_dict(pd, &selected);
            let yaml_opt = if report.added_count > 0 {
                Some(pd.serialize_yaml())
            } else {
                None
            };
            (report, yaml_opt)
        };
        if let Some(yaml) = yaml_opt {
            fs::write(&pinyin_path, yaml).map_err(|e| format!("保存拼音词库失败: {e}"))?;
            if cfg.auto_deploy_on_save {
                let _ = apply_rime(&cfg);
            }
        }
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ==================== Main: Side-by-Side Local 2-Dict Diff ====================

fn read_text_file_auto_encoding(path: &str) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("读取对比码表失败: {e}"))?;
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    String::from_utf8(bytes).map_err(|_| {
        "读取对比码表失败：文件不是 UTF-8 或 UTF-16 编码（请先转为 UTF-8 后重试）".to_string()
    })
}

fn is_plausible_code(s: &str, strict_lowercase: bool) -> bool {
    if s.is_empty() || s.len() > 16 {
        return false;
    }
    let mut has_letter = false;
    for b in s.bytes() {
        let is_letter = if strict_lowercase {
            b.is_ascii_lowercase()
        } else {
            b.is_ascii_alphabetic()
        };
        if is_letter {
            has_letter = true;
            continue;
        }
        if b.is_ascii_digit() || matches!(b, b';' | b'\'' | b',' | b'_' | b'-') {
            continue;
        }
        return false;
    }
    has_letter
}

fn is_skip_line(trimmed: &str) -> bool {
    trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with(';')
        || trimmed.starts_with("//")
        || trimmed == "---"
        || trimmed == "..."
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || trimmed.eq_ignore_ascii_case("end_table")
}

fn line_matches_format(trimmed: &str, sep: &str, fmt: &str, strict: bool) -> bool {
    if is_skip_line(trimmed) {
        return false;
    }
    if fmt == "w" {
        return !trimmed.contains('=');
    }
    let parts: Vec<&str> = trimmed.split(sep).filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return false;
    }
    match fmt {
        "wc" | "rime_auto" => !parts[0].contains('=') && is_plausible_code(parts[1], strict),
        "cw" => {
            is_plausible_code(parts[0], strict)
                && !parts[1].contains('=')
                && (!strict || parts[1].chars().any(|c| !c.is_ascii()) || parts.len() == 2)
        }
        "cww" => {
            is_plausible_code(parts[0], strict)
                && parts[1..].iter().all(|w| !w.contains('='))
                && (!strict || parts[1..].iter().any(|w| w.chars().any(|c| !c.is_ascii())))
        }
        _ => true,
    }
}

fn strip_explicit_header(content: &str) -> Option<(usize, usize, usize, bool)> {
    // 返回 (body_start, body_end, skipped_lines, is_yaml_marker)
    let bom_len = if content.starts_with('\u{feff}') { 3 } else { 0 };
    let mut pos = 0usize;
    let mut line_idx = 0usize;
    let bytes = content.as_bytes();
    let len = bytes.len();
    while pos < len && line_idx < 500 {
        let end = memchr::memchr(b'\n', &bytes[pos..]).map(|r| pos + r).unwrap_or(len);
        let next_pos = if end < len { end + 1 } else { len };
        let line_start = if line_idx == 0 { bom_len } else { pos };
        let trimmed = content[line_start..end].trim_end_matches('\r').trim();

        let is_table_marker = trimmed.eq_ignore_ascii_case("[text]")
            || trimmed.eq_ignore_ascii_case("[data]")
            || trimmed.eq_ignore_ascii_case("[table]")
            || trimmed == "[数据]"
            || trimmed == "[词库]"
            || trimmed.eq_ignore_ascii_case("begin_table");
        if is_table_marker {
            let mut body_end = len;
            if trimmed.eq_ignore_ascii_case("begin_table") {
                let mut scan = next_pos;
                while scan < len {
                    let se = memchr::memchr(b'\n', &bytes[scan..]).map(|r| scan + r).unwrap_or(len);
                    let st = content[scan..se].trim_end_matches('\r').trim();
                    if st.eq_ignore_ascii_case("end_table") {
                        body_end = scan;
                        break;
                    }
                    scan = if se < len { se + 1 } else { len };
                }
            }
            return Some((next_pos, body_end, line_idx + 1, false));
        }

        if line_idx < 200 && trimmed == "..." {
            return Some((next_pos, len, line_idx + 1, true));
        }

        pos = next_pos;
        line_idx += 1;
    }
    None
}

fn sniff_sep_and_format(body: &str, default_sep: &str) -> (&'static str, &'static str) {
    let mut samples: Vec<&str> = Vec::with_capacity(40);
    for raw in body.lines() {
        let t = raw.trim_end_matches('\r').trim();
        if is_skip_line(t) {
            continue;
        }
        if t.contains('\t') || t.contains(' ') {
            samples.push(t);
            if samples.len() >= 40 {
                break;
            }
        }
    }
    let tab_count = samples.iter().filter(|l| l.contains('\t')).count();
    let space_count = samples.iter().filter(|l| !l.contains('\t') && l.contains(' ')).count();
    let sep: &'static str = if tab_count >= space_count && tab_count > 0 {
        "\t"
    } else if space_count > 0 {
        " "
    } else if default_sep == " " {
        " "
    } else {
        "\t"
    };

    let mut wc_hits = 0usize;
    let mut cw_hits = 0usize;
    let mut cww_hits = 0usize;
    for t in &samples {
        let parts: Vec<&str> = t.split(sep).filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            continue;
        }
        let p0_code = is_plausible_code(parts[0], true);
        let p1_code = is_plausible_code(parts[1], true);
        if p1_code && (!p0_code || parts[0].chars().any(|c| !c.is_ascii())) && !parts[0].contains('=') {
            wc_hits += 1;
        } else if p0_code && !parts[1].contains('=') {
            cw_hits += 1;
            if parts.len() >= 3 && !parts[2].bytes().all(|b| b.is_ascii_digit()) {
                cww_hits += 1;
            }
        }
    }
    let fmt: &'static str = if wc_hits > cw_hits {
        "wc"
    } else if cww_hits >= 2 || (cww_hits > 0 && cww_hits * 2 >= cw_hits) {
        "cww"
    } else if cw_hits > 0 {
        "cw"
    } else {
        "wc"
    };
    (sep, fmt)
}

fn find_first_valid_body_offset(body: &str, sep: &str, fmt: &str) -> (usize, usize) {
    let bytes = body.as_bytes();
    let len = bytes.len();
    let bom_len = if body.starts_with('\u{feff}') { 3 } else { 0 };
    // 最多扫描前 2000 行定位正文起始位置
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut pos = 0usize;
    while pos < len && lines.len() < 2000 {
        let end = memchr::memchr(b'\n', &bytes[pos..]).map(|r| pos + r).unwrap_or(len);
        let start = if lines.is_empty() { bom_len } else { pos };
        let trimmed = body[start..end].trim_end_matches('\r').trim();
        lines.push((pos, trimmed));
        pos = if end < len { end + 1 } else { len };
    }

    for strict in [true, false] {
        let mut first_single: Option<(usize, usize)> = None;
        for (idx, &(byte_pos, trimmed)) in lines.iter().enumerate() {
            if !line_matches_format(trimmed, sep, fmt, strict) {
                continue;
            }
            if first_single.is_none() {
                first_single = Some((byte_pos, idx));
            }
            // 向后看 5 条非空/非注释行，确认不是孤立的说明行
            let mut checked = 0usize;
            for &(_, nt) in &lines[idx + 1..] {
                if is_skip_line(nt) {
                    continue;
                }
                checked += 1;
                if line_matches_format(nt, sep, fmt, strict) {
                    return (byte_pos, idx);
                }
                if checked >= 5 {
                    break;
                }
            }
        }
        if let Some(found) = first_single {
            return found;
        }
    }
    (0, 0)
}

fn clean_body_for_compare(body: &str, sep: &str, fmt: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut first = true;
    for raw in body.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if is_skip_line(trimmed) {
            continue;
        }
        if fmt != "w" && !trimmed.contains(sep) {
            continue;
        }
        if !first {
            out.push('\n');
        }
        first = false;
        out.push_str(trimmed);
    }
    out
}

pub(crate) struct ParsedCompareDict {
    pub dict: Dict,
    pub is_yaml: bool,
    pub format: String,
    pub separator: String,
    pub prefix: String,
    pub suffix: String,
    pub skipped_header_lines: usize,
}

pub(crate) fn parse_compare_dict(
    content: &str,
    fname: &str,
    path: &str,
    format: Option<&str>,
    separator: Option<&str>,
    force_ungroup: bool,
) -> Result<ParsedCompareDict, String> {
    let default_sep = match separator {
        Some(" ") => " ",
        _ => "\t",
    };
    let req_fmt = format.unwrap_or("auto");
    let explicit = strip_explicit_header(content);

    // 1. 显式选 YAML 或自动识别到标准 Rime YAML（含 `...` 结束行）
    let lower = fname.to_lowercase();
    let has_yaml_marker = explicit.map(|(_, _, _, is_yaml)| is_yaml).unwrap_or(false);
    let try_yaml = match req_fmt {
        "yaml" => true,
        "wc" | "cw" | "cww" | "w" | "rime_auto" => false,
        _ => has_yaml_marker && (lower.ends_with(".yaml") || lower.ends_with(".yml") || content.contains("---")),
    };
    if try_yaml {
        let clean_content = content.strip_prefix('\u{feff}').unwrap_or(content);
        if let Ok(dict) = Dict::parse_yaml(clean_content, fname, path, force_ungroup) {
            let skipped = explicit.map(|(_, _, n, _)| n).unwrap_or(0);
            return Ok(ParsedCompareDict {
                dict,
                is_yaml: true,
                format: "yaml".to_string(),
                separator: "\t".to_string(),
                prefix: String::new(),
                suffix: String::new(),
                skipped_header_lines: skipped,
            });
        }
        if req_fmt == "yaml" {
            // 用户显式选了 YAML 但文件缺少 `...` 行时，自动降级为去头按 wc/Tab 解析
        }
    }

    // 2. 自动去头：先认显式标记（[Text]/[Data]/BEGIN_TABLE/...），再启发式定位第一条有效词条
    let (mut body_start, body_end, mut skipped) = match explicit {
        Some((s, e, n, _)) => (s, e, n),
        None => (0, content.len(), 0),
    };
    let candidate = &content[body_start..body_end];
    let (sep, actual_fmt): (&str, &str) = match req_fmt {
        "wc" => (default_sep, "wc"),
        "cw" => (default_sep, "cw"),
        "cww" => (default_sep, "cww"),
        "w" => (default_sep, "w"),
        "rime_auto" => (default_sep, "rime_auto"),
        "yaml" => ("\t", "wc"),
        _ => sniff_sep_and_format(candidate, default_sep),
    };

    let (rel_start, extra_skip) = find_first_valid_body_offset(candidate, sep, actual_fmt);
    body_start += rel_start;
    skipped += extra_skip;

    let prefix = content[..body_start].to_string();
    let suffix = content[body_end..].to_string();
    let cleaned = clean_body_for_compare(&content[body_start..body_end], sep, actual_fmt);
    let dict = Dict::parse_other(&cleaned, fname, path, sep, actual_fmt);

    Ok(ParsedCompareDict {
        dict,
        is_yaml: false,
        format: actual_fmt.to_string(),
        separator: sep.to_string(),
        prefix,
        suffix,
        skipped_header_lines: skipped,
    })
}

#[tauri::command]
pub async fn main_compare_start(
    state: State<'_, AppState>,
    other_path: String,
    format: Option<String>,
    separator: Option<String>,
) -> Result<MainCompareMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<MainCompareMeta, String> {
        let (left_path, left_name) = {
            let guard = inner.lock().unwrap();
            let left = guard.main_session.dict.as_ref().ok_or("请先载入当前码表")?;
            (left.file_path.clone(), left.file_name.clone())
        };
        let norm_left = fs::canonicalize(&left_path).unwrap_or_else(|_| PathBuf::from(&left_path));
        let norm_other = fs::canonicalize(&other_path).unwrap_or_else(|_| PathBuf::from(&other_path));
        if norm_left == norm_other {
            return Err(format!("不能与当前正在编辑的同一个码表 ({left_name}) 对比"));
        }

        let content = read_text_file_auto_encoding(&other_path)?;
        let fname = Path::new(&other_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| other_path.clone());
        let parsed = parse_compare_dict(
            &content,
            &fname,
            &other_path,
            format.as_deref(),
            separator.as_deref(),
            false,
        )?;

        let mut guard = inner.lock().unwrap();
        let left = guard.main_session.dict.as_ref().ok_or("请先载入当前码表")?;
        let store = compare_dicts_with_options(left, Some(&parsed.dict), false);
        let cmp = MainCompareState::new(
            parsed.dict,
            parsed.is_yaml,
            parsed.format,
            parsed.separator,
            parsed.prefix,
            parsed.suffix,
            parsed.skipped_header_lines,
            store,
        );
        let meta = cmp.meta(left);
        guard.main_compare = Some(cmp);
        Ok(meta)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn main_compare_set_filter(
    state: State<'_, AppState>,
    filter: String,
    query: String,
) -> Result<MainCompareMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let g = &mut *guard;
    let left = g.main_session.dict.as_ref().ok_or("未载入当前码表")?;
    let cmp = g.main_compare.as_mut().ok_or("当前未处于对比模式")?;
    cmp.filter = match filter.as_str() {
        "onlyLeft" | "onlyRight" | "changed" => filter,
        _ => "all".to_string(),
    };
    cmp.query = query;
    cmp.rebuild_filtered();
    cmp.revision += 1;
    Ok(cmp.meta(left))
}

#[tauri::command]
pub fn main_compare_get_slice(
    state: State<'_, AppState>,
    offset: usize,
    limit: usize,
) -> Vec<CompareRowDto> {
    let guard = state.inner.lock().unwrap();
    match guard.main_compare.as_ref() {
        Some(cmp) => cmp.get_slice(offset, limit),
        None => Vec::new(),
    }
}

#[tauri::command]
pub fn main_compare_apply(
    state: State<'_, AppState>,
    kind: String,
    key: String,
    action: String,
) -> Result<MainCompareMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let g = &mut *guard;
    let left = g.main_session.dict.as_mut().ok_or("未载入当前码表")?;
    let cmp = g.main_compare.as_mut().ok_or("当前未处于对比模式")?;

    let mut mutated = false;
    match kind.as_str() {
        "onlyLeft" => {
            if let Some(pos) = cmp.diff.only_local.iter().position(|it| it.key == key) {
                match action.as_str() {
                    "toRight" => {
                        let it = cmp.diff.only_local.remove(pos);
                        cmp.right_dict.upsert_word_by_key(&it.word, &it.code, &it.priority, &it.note, &it.group_name);
                        cmp.diff.remote_count = cmp.right_dict.count();
                        cmp.diff.same_count += 1;
                        cmp.right_dirty = true;
                        mutated = true;
                    }
                    "deleteLeft" => {
                        let it = cmp.diff.only_local.remove(pos);
                        left.remove_word_by_key(&it.word, &it.code);
                        cmp.diff.local_count = left.count();
                        cmp.left_dirty = true;
                        mutated = true;
                    }
                    _ => {}
                }
            }
        }
        "onlyRight" => {
            if let Some(pos) = cmp.diff.only_remote.iter().position(|it| it.key == key) {
                match action.as_str() {
                    "toLeft" => {
                        let it = cmp.diff.only_remote.remove(pos);
                        left.upsert_word_by_key(&it.word, &it.code, &it.priority, &it.note, &it.group_name);
                        cmp.diff.local_count = left.count();
                        cmp.diff.same_count += 1;
                        cmp.left_dirty = true;
                        mutated = true;
                    }
                    "deleteRight" => {
                        let it = cmp.diff.only_remote.remove(pos);
                        cmp.right_dict.remove_word_by_key(&it.word, &it.code);
                        cmp.diff.remote_count = cmp.right_dict.count();
                        cmp.right_dirty = true;
                        mutated = true;
                    }
                    _ => {}
                }
            }
        }
        "changed" => {
            if let Some(pos) = cmp.diff.changed.iter().position(|p| p.local.key == key) {
                match action.as_str() {
                    "toRight" => {
                        let pair = cmp.diff.changed.remove(pos);
                        cmp.right_dict.upsert_word_by_key(
                            &pair.local.word,
                            &pair.local.code,
                            &pair.local.priority,
                            &pair.local.note,
                            &pair.local.group_name,
                        );
                        cmp.diff.remote_count = cmp.right_dict.count();
                        cmp.diff.same_count += 1;
                        cmp.right_dirty = true;
                        mutated = true;
                    }
                    "toLeft" => {
                        let pair = cmp.diff.changed.remove(pos);
                        left.upsert_word_by_key(
                            &pair.remote.word,
                            &pair.remote.code,
                            &pair.remote.priority,
                            &pair.remote.note,
                            &pair.remote.group_name,
                        );
                        cmp.diff.local_count = left.count();
                        cmp.diff.same_count += 1;
                        cmp.left_dirty = true;
                        mutated = true;
                    }
                    "deleteLeft" => {
                        let pair = cmp.diff.changed.remove(pos);
                        left.remove_word_by_key(&pair.local.word, &pair.local.code);
                        cmp.diff.only_remote.push(pair.remote);
                        cmp.diff.local_count = left.count();
                        cmp.left_dirty = true;
                        mutated = true;
                    }
                    "deleteRight" => {
                        let pair = cmp.diff.changed.remove(pos);
                        cmp.right_dict.remove_word_by_key(&pair.remote.word, &pair.remote.code);
                        cmp.diff.only_local.push(pair.local);
                        cmp.diff.remote_count = cmp.right_dict.count();
                        cmp.right_dirty = true;
                        mutated = true;
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    if mutated {
        if cmp.left_dirty {
            cmp.left_ever_modified = true;
        }
        cmp.diff.is_identical = cmp.diff.only_local.is_empty()
            && cmp.diff.only_remote.is_empty()
            && cmp.diff.changed.is_empty();
        cmp.rebuild_filtered();
        cmp.revision += 1;
    }
    Ok(cmp.meta(left))
}

#[tauri::command]
pub async fn main_compare_apply_batch(
    state: State<'_, AppState>,
    direction: String,
) -> Result<MainCompareMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<MainCompareMeta, String> {
        let mut guard = inner.lock().unwrap();
        let g = &mut *guard;
        let left = g.main_session.dict.as_mut().ok_or("未载入当前码表")?;
        let cmp = g.main_compare.as_mut().ok_or("当前未处于对比模式")?;

        let include_changed = cmp.filter == "all" || cmp.filter == "changed";
        let include_left = cmp.filter == "all" || cmp.filter == "onlyLeft";
        let include_right = cmp.filter == "all" || cmp.filter == "onlyRight";

        let mut changed_rm: AHashSet<usize> = AHashSet::new();
        let mut left_rm: AHashSet<usize> = AHashSet::new();
        let mut right_rm: AHashSet<usize> = AHashSet::new();
        if let Some(f) = &cmp.filtered {
            for &(tag, idx) in f {
                match tag {
                    0 => { changed_rm.insert(idx); }
                    1 => { left_rm.insert(idx); }
                    _ => { right_rm.insert(idx); }
                }
            }
        }
        let has_query = cmp.filtered.is_some();

        let mut batch: Vec<(String, String, String, String, String)> = Vec::new();
        let mut resolved = 0usize;

        match direction.as_str() {
            "toLeft" => {
                if include_changed {
                    let mut next = Vec::with_capacity(cmp.diff.changed.len());
                    for (i, p) in std::mem::take(&mut cmp.diff.changed).into_iter().enumerate() {
                        if !has_query || changed_rm.contains(&i) {
                            batch.push((
                                p.remote.word,
                                p.remote.code,
                                p.remote.priority,
                                p.remote.note,
                                p.remote.group_name,
                            ));
                            resolved += 1;
                        } else {
                            next.push(p);
                        }
                    }
                    cmp.diff.changed = next;
                }
                if include_right {
                    let mut next = Vec::with_capacity(cmp.diff.only_remote.len());
                    for (i, it) in std::mem::take(&mut cmp.diff.only_remote).into_iter().enumerate() {
                        if !has_query || right_rm.contains(&i) {
                            batch.push((it.word, it.code, it.priority, it.note, it.group_name));
                            resolved += 1;
                        } else {
                            next.push(it);
                        }
                    }
                    cmp.diff.only_remote = next;
                }
                if !batch.is_empty() {
                    left.batch_upsert_words(&batch);
                    cmp.diff.local_count = left.count();
                    cmp.diff.same_count += resolved;
                    cmp.left_dirty = true;
                }
            }
            "toRight" => {
                if include_changed {
                    let mut next = Vec::with_capacity(cmp.diff.changed.len());
                    for (i, p) in std::mem::take(&mut cmp.diff.changed).into_iter().enumerate() {
                        if !has_query || changed_rm.contains(&i) {
                            batch.push((
                                p.local.word,
                                p.local.code,
                                p.local.priority,
                                p.local.note,
                                p.local.group_name,
                            ));
                            resolved += 1;
                        } else {
                            next.push(p);
                        }
                    }
                    cmp.diff.changed = next;
                }
                if include_left {
                    let mut next = Vec::with_capacity(cmp.diff.only_local.len());
                    for (i, it) in std::mem::take(&mut cmp.diff.only_local).into_iter().enumerate() {
                        if !has_query || left_rm.contains(&i) {
                            batch.push((it.word, it.code, it.priority, it.note, it.group_name));
                            resolved += 1;
                        } else {
                            next.push(it);
                        }
                    }
                    cmp.diff.only_local = next;
                }
                if !batch.is_empty() {
                    cmp.right_dict.batch_upsert_words(&batch);
                    cmp.diff.remote_count = cmp.right_dict.count();
                    cmp.diff.same_count += resolved;
                    cmp.right_dirty = true;
                }
            }
            _ => {}
        }

        if resolved > 0 {
            if cmp.left_dirty {
                cmp.left_ever_modified = true;
            }
            cmp.diff.is_identical = cmp.diff.only_local.is_empty()
                && cmp.diff.only_remote.is_empty()
                && cmp.diff.changed.is_empty();
            cmp.rebuild_filtered();
            cmp.revision += 1;
        }
        Ok(cmp.meta(left))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn main_compare_save_right(state: State<'_, AppState>) -> Result<MainCompareMeta, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<MainCompareMeta, String> {
        let (path, content) = {
            let guard = inner.lock().unwrap();
            let cmp = guard.main_compare.as_ref().ok_or("当前未处于对比模式")?;
            let text = if cmp.right_is_yaml {
                cmp.right_dict.serialize_yaml()
            } else {
                let body = cmp.right_dict.export_other(&cmp.right_separator, &cmp.right_format);
                let mut out = String::with_capacity(cmp.right_prefix.len() + body.len() + cmp.right_suffix.len() + 2);
                out.push_str(&cmp.right_prefix);
                out.push_str(&body);
                if !cmp.right_suffix.is_empty() {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str(&cmp.right_suffix);
                }
                out
            };
            (cmp.right_dict.file_path.clone(), text)
        };
        fs::write(&path, content).map_err(|e| format!("保存对比码表失败: {e}"))?;
        let mut guard = inner.lock().unwrap();
        let g = &mut *guard;
        let left = g.main_session.dict.as_ref().ok_or("未载入当前码表")?;
        let cmp = g.main_compare.as_mut().ok_or("当前未处于对比模式")?;
        cmp.right_dirty = false;
        Ok(cmp.meta(left))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn main_compare_close(state: State<'_, AppState>) -> Result<SessionMeta, String> {
    let mut guard = state.inner.lock().unwrap();
    let was_left_modified = guard
        .main_compare
        .as_ref()
        .map(|c| c.left_dirty || c.left_ever_modified)
        .unwrap_or(false);
    guard.main_compare = None;
    if was_left_modified {
        guard.main_session.rebuild_all_view();
    }
    Ok(guard.main_session.meta())
}

// ==================== Tool: Local 2-Dict Diff ====================

#[tauri::command]
pub async fn tool_compare_with_file(
    state: State<'_, AppState>,
    other_path: String,
    separator: String,
    format: String,
) -> Result<DiffSummary, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<DiffSummary, String> {
        let content = read_text_file_auto_encoding(&other_path)?;
        let fname = Path::new(&other_path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| other_path.clone());
        let parsed = parse_compare_dict(
            &content,
            &fname,
            &other_path,
            Some(format.as_str()),
            Some(separator.as_str()),
            true,
        )?;
        let mut guard = inner.lock().unwrap();
        let left = guard.tool_session.dict.as_ref().ok_or("请先载入主对比码表")?;
        let store = compare_dicts_with_options(left, Some(&parsed.dict), false);
        let summary = store.summary();
        guard.tool_diff = Some(store);
        guard.tool_compare_file = Some(other_path);
        Ok(summary)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_diff_slice(
    state: State<'_, AppState>,
    source: String,
    tab: String,
    offset: usize,
    limit: usize,
) -> Value {
    let guard = state.inner.lock().unwrap();
    let store = match source.as_str() {
        "tool" => guard.tool_diff.as_ref(),
        _ => guard.sync_diff.as_ref(),
    };
    let Some(store) = store else {
        return json!([]);
    };
    match tab.as_str() {
        "onlyLocal" => {
            let s = offset.min(store.only_local.len());
            let e = (s + limit).min(store.only_local.len());
            json!(&store.only_local[s..e])
        }
        "onlyRemote" => {
            let s = offset.min(store.only_remote.len());
            let e = (s + limit).min(store.only_remote.len());
            json!(&store.only_remote[s..e])
        }
        "changed" => {
            let s = offset.min(store.changed.len());
            let e = (s + limit).min(store.changed.len());
            json!(&store.changed[s..e])
        }
        _ => json!([]),
    }
}

#[tauri::command]
pub async fn export_diff_tab(
    state: State<'_, AppState>,
    source: String,
    tab: String,
    out_path: String,
) -> Result<usize, String> {
    let inner = state.inner.clone();
    tokio::task::spawn_blocking(move || -> Result<usize, String> {
        let guard = inner.lock().unwrap();
        let store = match source.as_str() {
            "tool" => guard.tool_diff.as_ref(),
            _ => guard.sync_diff.as_ref(),
        }
        .ok_or("没有可导出的比对结果")?;
        let mut out = String::new();
        let count = match tab.as_str() {
            "onlyLocal" => {
                for it in &store.only_local {
                    out.push_str(&format!("{}\t{}\t{}\n", it.word, it.code, it.priority));
                }
                store.only_local.len()
            }
            "onlyRemote" => {
                for it in &store.only_remote {
                    out.push_str(&format!("{}\t{}\t{}\n", it.word, it.code, it.priority));
                }
                store.only_remote.len()
            }
            "changed" => {
                for p in &store.changed {
                    out.push_str(&format!(
                        "{}\t{}\t{}\t(对端:{})\n",
                        p.local.word, p.local.code, p.local.priority, p.remote.priority
                    ));
                }
                store.changed.len()
            }
            _ => return Err("未知分类".to_string()),
        };
        drop(guard);
        fs::write(&out_path, out).map_err(|e| format!("导出失败: {e}"))?;
        Ok(count)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ==================== Sync & Portal API ====================

fn handle_renewed(app: &AppHandle, state: &AppState, resp: &ApiResponse) {
    if let Some(cfg) = resp.renewed_config.as_ref() {
        if let Ok(mut g) = state.inner.lock() {
            g.config = cfg.clone();
        }
        emit_config_updated(app, cfg);
    }
}

fn api_err(e: ApiResponse) -> String {
    serde_json::to_string(&e).unwrap_or(e.message)
}

#[tauri::command]
pub async fn api_login(
    app: AppHandle,
    state: State<'_, AppState>,
    email: String,
    password: String,
    long_lived: bool,
) -> Result<ApiResponse, String> {
    let base_url = state.inner.lock().unwrap().config.base_url.clone();
    match api::login(&state.http, &base_url, &email, &password, long_lived).await {
        Ok(res) => {
            handle_renewed(&app, &state, &res);
            Ok(res)
        }
        Err(e) => {
            handle_renewed(&app, &state, &e);
            Ok(e)
        }
    }
}

#[tauri::command]
pub async fn api_request(
    app: AppHandle,
    state: State<'_, AppState>,
    method: String,
    path: String,
    query: Option<Vec<(String, String)>>,
    body: Option<Value>,
) -> Result<ApiResponse, String> {
    let (base_url, user_info) = {
        let g = state.inner.lock().unwrap();
        (g.config.base_url.clone(), g.config.user_info.clone())
    };
    let m = Method::from_bytes(method.to_uppercase().as_bytes()).unwrap_or(Method::GET);
    match api::request_json(
        &state.http,
        m,
        &base_url,
        &path,
        user_info.as_ref(),
        query.as_deref(),
        body.as_ref(),
    )
    .await
    {
        Ok(res) => {
            handle_renewed(&app, &state, &res);
            Ok(res)
        }
        Err(e) => {
            handle_renewed(&app, &state, &e);
            Err(e.message)
        }
    }
}

#[tauri::command]
pub async fn upload_selected_words(
    app: AppHandle,
    state: State<'_, AppState>,
    category_id: i64,
    delete_after: bool,
) -> Result<Value, String> {
    let (base_url, user_info, selected) = {
        let g = state.inner.lock().unwrap();
        let d = g.main_session.dict.as_ref().ok_or("未载入码表")?;
        (
            g.config.base_url.clone(),
            g.config.user_info.clone(),
            d.get_selected_words(&g.main_session.selection),
        )
    };
    let body = json!({
        "category_id": category_id,
        "words": selected,
    });
    let res = api::request_json(
        &state.http,
        Method::POST,
        &base_url,
        "word/add-batch",
        user_info.as_ref(),
        None,
        Some(&body),
    )
    .await
    .map_err(|e| e.message)?;
    handle_renewed(&app, &state, &res);

    let meta = if delete_after {
        let mut g = state.inner.lock().unwrap();
        let ids = std::mem::take(&mut g.main_session.selection);
        if let Some(d) = g.main_session.dict.as_mut() {
            d.delete_words(&ids);
        }
        g.main_session.rebuild_all_view();
        g.main_session.bump();
        Some(g.main_session.meta())
    } else {
        None
    };

    Ok(json!({
        "message": res.message,
        "data": res.data,
        "meta": meta,
    }))
}

#[derive(Debug, Deserialize)]
struct ExtraWordRow {
    id: u64,
    category_id: u64,
    category_name: String,
    #[serde(default)]
    sort_id: i64,
    code: String,
    word: String,
    #[serde(default)]
    priority: Value,
    #[serde(default)]
    comment: Option<String>,
}

#[tauri::command]
pub async fn update_extra_dict(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SessionMeta, String> {
    let (base_url, user_info) = {
        let g = state.inner.lock().unwrap();
        (g.config.base_url.clone(), g.config.user_info.clone())
    };
    let res = api::request_json(
        &state.http,
        Method::POST,
        &base_url,
        "word/export-extra",
        user_info.as_ref(),
        None,
        None,
    )
    .await
    .map_err(|e| e.message)?;
    handle_renewed(&app, &state, &res);

    let mut rows: Vec<ExtraWordRow> =
        serde_json::from_value(res.data).map_err(|e| format!("解析扩展词库失败: {e}"))?;
    // 按分类排序序号汇总；同一 sort_id 下再按 category_id，避免词条 id 交错拆成零散分组
    rows.sort_by(|a, b| {
        a.sort_id
            .cmp(&b.sort_id)
            .then(a.category_id.cmp(&b.category_id))
            .then(a.id.cmp(&b.id))
    });

    let mut groups: Vec<WordGroup> = Vec::new();
    let mut group_index: AHashMap<u64, usize> = AHashMap::new();
    for r in rows {
        let prio = match &r.priority {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let w = Word {
            id: r.id,
            code: r.code,
            word: r.word,
            priority: prio,
            note: r.comment.unwrap_or_default(),
            indicator: String::new(),
        };
        if let Some(&idx) = group_index.get(&r.category_id) {
            groups[idx].dict.push(w);
            continue;
        }
        group_index.insert(r.category_id, groups.len());
        groups.push(WordGroup {
            id: r.category_id,
            group_name: r.category_name,
            dict: vec![w],
        });
    }

    let (cfg, file_name, yaml, meta) = {
        let mut g = state.inner.lock().unwrap();
        let cfg = g.config.clone();
        let s = &mut g.main_session;
        let d = s.dict.as_mut().ok_or("未载入码表")?;
        if d.file_name != EXTRA_DICT_FILE_NAME {
            return Err("请先打开扩展词库再更新".to_string());
        }
        let mut max_word_id = 0u64;
        let mut max_group_id = 0u64;
        for g in &groups {
            max_group_id = max_group_id.max(g.id);
            for w in &g.dict {
                max_word_id = max_word_id.max(w.id);
            }
        }
        d.is_group_mode = true;
        d.groups = groups;
        d.words.clear();
        let _ = d.coalesce_groups_by_id();
        d.last_index = max_word_id.saturating_add(1);
        d.last_group_index = max_group_id.saturating_add(1);
        d.invalidate_indexes();
        let yaml = d.serialize_yaml();
        let fname = d.file_name.clone();
        s.active_group_index = -1;
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        (cfg, fname, yaml, s.meta())
    };

    fs::write(get_rime_config_dir(&cfg).join(&file_name), yaml)
        .map_err(|e| format!("保存扩展词库失败: {e}"))?;
    if cfg.auto_deploy_on_save {
        let _ = apply_rime(&cfg);
    }
    Ok(meta)
}

fn user_is_admin(user_info: &Option<Value>) -> bool {
    let Some(u) = user_info else {
        return false;
    };
    if u.get("role").and_then(|v| v.as_str()) == Some("admin") {
        return true;
    }
    matches!(u.get("group_id").or_else(|| u.get("groupId")), Some(v) if v.as_i64() == Some(1) || v.as_u64() == Some(1))
}

fn parse_priority_i64(s: &str) -> i64 {
    s.trim().parse::<i64>().unwrap_or(0)
}

/// 管理员：添加扩展词库词条（先写线上，再按返回 id 写入本地并保存）
#[tauri::command]
pub async fn extra_word_add(
    app: AppHandle,
    state: State<'_, AppState>,
    word: String,
    code: String,
    priority: String,
    note: String,
) -> Result<SessionMeta, String> {
    let (base_url, user_info, category_id, group_index) = {
        let g = state.inner.lock().unwrap();
        if !user_is_admin(&g.config.user_info) {
            return Err("需要管理员权限".to_string());
        }
        let s = &g.main_session;
        let d = s.dict.as_ref().ok_or("未载入码表")?;
        if d.file_name != EXTRA_DICT_FILE_NAME {
            return Err("仅扩展词库支持线上添加".to_string());
        }
        if !d.is_group_mode || s.active_group_index < 0 {
            return Err("请先选择分类再添加".to_string());
        }
        let gi = s.active_group_index as usize;
        let group = d.groups.get(gi).ok_or("找不到当前分类")?;
        (
            g.config.base_url.clone(),
            g.config.user_info.clone(),
            group.id,
            s.active_group_index,
        )
    };

    let body = json!({
        "word": word,
        "code": code,
        "priority": parse_priority_i64(&priority),
        "comment": note,
        "category_id": category_id,
        "up": 0,
        "down": 0,
    });
    let res = api::request_json(
        &state.http,
        Method::POST,
        &base_url,
        "word/add",
        user_info.as_ref(),
        None,
        Some(&body),
    )
    .await
    .map_err(|e| e.message)?;
    handle_renewed(&app, &state, &res);
    if !res.success {
        return Err(if res.message.is_empty() {
            "线上添加失败".to_string()
        } else {
            res.message
        });
    }
    let remote_id = res
        .data
        .get("id")
        .and_then(|v| v.as_u64().or_else(|| v.as_i64().map(|n| n as u64)))
        .ok_or_else(|| "线上添加成功但未返回词条 id".to_string())?;

    let (cfg, yaml, meta) = {
        let mut g = state.inner.lock().unwrap();
        let cfg = g.config.clone();
        let s = &mut g.main_session;
        {
            let d = s.dict.as_mut().ok_or("未载入码表")?;
            d.add_new_word_with_id(Some(remote_id), word, code, priority, note, group_index);
        }
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        let yaml = s.dict.as_ref().unwrap().serialize_yaml();
        let meta = s.meta();
        (cfg, yaml, meta)
    };
    fs::write(get_rime_config_dir(&cfg).join(EXTRA_DICT_FILE_NAME), yaml)
        .map_err(|e| format!("保存本地扩展词库失败: {e}"))?;
    if cfg.auto_deploy_on_save || cfg.auto_deploy_on_add {
        let _ = apply_rime(&cfg);
    }
    Ok(meta)
}

/// 管理员：修改扩展词库词条（先改线上，再改本地并保存）
#[tauri::command]
pub async fn extra_word_modify(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    word: String,
    code: String,
    priority: String,
    note: String,
    category_id: Option<u64>,
) -> Result<SessionMeta, String> {
    let (base_url, user_info, cat_id) = {
        let g = state.inner.lock().unwrap();
        if !user_is_admin(&g.config.user_info) {
            return Err("需要管理员权限".to_string());
        }
        let d = g.main_session.dict.as_ref().ok_or("未载入码表")?;
        if d.file_name != EXTRA_DICT_FILE_NAME {
            return Err("仅扩展词库支持线上修改".to_string());
        }
        let resolved_cat = category_id.or_else(|| {
            for g in &d.groups {
                if g.dict.iter().any(|w| w.id == id) {
                    return Some(g.id);
                }
            }
            None
        });
        (
            g.config.base_url.clone(),
            g.config.user_info.clone(),
            resolved_cat.ok_or_else(|| "找不到词条所属分类".to_string())?,
        )
    };

    let body = json!({
        "id": id,
        "word": word,
        "code": code,
        "priority": parse_priority_i64(&priority),
        "comment": note,
        "category_id": cat_id,
        "up": 0,
        "down": 0,
    });
    let res = api::request_json(
        &state.http,
        Method::PUT,
        &base_url,
        "word/modify",
        user_info.as_ref(),
        None,
        Some(&body),
    )
    .await
    .map_err(|e| e.message)?;
    handle_renewed(&app, &state, &res);
    if !res.success {
        return Err(if res.message.is_empty() {
            "线上修改失败".to_string()
        } else {
            res.message
        });
    }

    let (cfg, yaml, meta) = {
        let mut g = state.inner.lock().unwrap();
        let cfg = g.config.clone();
        let s = &mut g.main_session;
        {
            let d = s.dict.as_mut().ok_or("未载入码表")?;
            if !d.update_word(id, word, code, priority, note) {
                return Err("本地未找到该词条".to_string());
            }
            // 若传入了分类且与当前组不同，可在后续扩展挪组；此处保持原组
        }
        s.rebuild_all_view();
        s.bump();
        let yaml = s.dict.as_ref().unwrap().serialize_yaml();
        let meta = s.meta();
        (cfg, yaml, meta)
    };
    fs::write(get_rime_config_dir(&cfg).join(EXTRA_DICT_FILE_NAME), yaml)
        .map_err(|e| format!("保存本地扩展词库失败: {e}"))?;
    if cfg.auto_deploy_on_save || cfg.auto_deploy_on_edit {
        let _ = apply_rime(&cfg);
    }
    Ok(meta)
}

/// 管理员：删除扩展词库词条（先删线上，再删本地并保存）
#[tauri::command]
pub async fn extra_words_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<u64>,
) -> Result<SessionMeta, String> {
    if ids.is_empty() {
        return Err("未选择词条".to_string());
    }
    let (base_url, user_info) = {
        let g = state.inner.lock().unwrap();
        if !user_is_admin(&g.config.user_info) {
            return Err("需要管理员权限".to_string());
        }
        let d = g.main_session.dict.as_ref().ok_or("未载入码表")?;
        if d.file_name != EXTRA_DICT_FILE_NAME {
            return Err("仅扩展词库支持线上删除".to_string());
        }
        (g.config.base_url.clone(), g.config.user_info.clone())
    };

    let body = json!({ "ids": ids });
    let res = api::request_json(
        &state.http,
        Method::DELETE,
        &base_url,
        "word/delete",
        user_info.as_ref(),
        None,
        Some(&body),
    )
    .await
    .map_err(|e| e.message)?;
    handle_renewed(&app, &state, &res);
    if !res.success {
        return Err(if res.message.is_empty() {
            "线上删除失败".to_string()
        } else {
            res.message
        });
    }

    let id_set: AHashSet<u64> = ids.into_iter().collect();
    let (cfg, yaml, meta) = {
        let mut g = state.inner.lock().unwrap();
        let cfg = g.config.clone();
        let s = &mut g.main_session;
        if let Some(d) = s.dict.as_mut() {
            d.delete_words(&id_set);
        }
        s.selection.clear();
        s.rebuild_all_view();
        s.bump();
        let yaml = s.dict.as_ref().unwrap().serialize_yaml();
        let meta = s.meta();
        (cfg, yaml, meta)
    };
    fs::write(get_rime_config_dir(&cfg).join(EXTRA_DICT_FILE_NAME), yaml)
        .map_err(|e| format!("保存本地扩展词库失败: {e}"))?;
    if cfg.auto_deploy_on_save || cfg.auto_deploy_on_delete {
        let _ = apply_rime(&cfg);
    }
    Ok(meta)
}

#[tauri::command]
pub async fn sync_compare_remote(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DiffSummary, String> {
    let (base_url, user_info, file_name) = {
        let g = state.inner.lock().unwrap();
        let d = g.main_session.dict.as_ref().ok_or("请先载入码表文件")?;
        (g.config.base_url.clone(), g.config.user_info.clone(), d.file_name.clone())
    };
    let query = vec![("title".to_string(), file_name.clone())];
    let res = api::request_json(
        &state.http,
        Method::GET,
        &base_url,
        "dict/pull",
        user_info.as_ref(),
        Some(&query),
        None,
    )
    .await
    .map_err(|e| e.message)?;
    handle_renewed(&app, &state, &res);

    let inner = state.inner.clone();
    let data = res.data;
    tokio::task::spawn_blocking(move || -> Result<DiffSummary, String> {
        let is_empty = data.is_null() || data.as_str() == Some("");
        let remote_dict = if is_empty {
            None
        } else {
            let content = data.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or(&file_name);
            Some(Dict::parse_yaml(content, title, "", false)?)
        };
        let mut g = inner.lock().unwrap();
        let local = g.main_session.dict.as_ref().ok_or("未载入码表")?;
        let store = compare_dicts(local, remote_dict.as_ref());
        let summary = store.summary();
        g.sync_remote_dict = remote_dict;
        g.sync_diff = Some(store);
        Ok(summary)
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn push_current_dict_internal(
    app: &AppHandle,
    state: &AppState,
    base_revision: Option<i64>,
) -> Result<Value, String> {
    let (base_url, user_info, file_name, file_path, yaml, word_count) = {
        let g = state.inner.lock().unwrap();
        let d = g.main_session.dict.as_ref().ok_or("未载入码表")?;
        (
            g.config.base_url.clone(),
            g.config.user_info.clone(),
            d.file_name.clone(),
            d.file_path.clone(),
            d.serialize_yaml(),
            d.count(),
        )
    };
    let char_count = yaml.chars().count();
    let max_chars = match api::request_json(
        &state.http,
        Method::GET,
        &base_url,
        "system-config",
        None,
        None,
        None,
    )
    .await
    {
        Ok(res) => res
            .data
            .get("dict_sync_max_chars")
            .and_then(|v| v.as_u64())
            .filter(|&n| n > 0)
            .map(|n| n as usize)
            .unwrap_or(SYNC_MAX_WORD_COUNT),
        Err(_) => SYNC_MAX_WORD_COUNT,
    };
    if char_count >= max_chars {
        return Err(format!("同步内容超过 {max_chars} 字"));
    }

    let mut payload = json!({
        "title": file_name,
        "content": yaml,
        "contentSize": char_count,
        "wordCount": word_count,
    });
    if let Some(rev) = base_revision {
        payload["baseRevision"] = json!(rev);
    }

    match api::request_json(
        &state.http,
        Method::PUT,
        &base_url,
        "dict/push",
        user_info.as_ref(),
        None,
        Some(&payload),
    )
    .await
    {
        Ok(res) => {
            handle_renewed(app, state, &res);
            let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| get_app_config_dir());
            if let Some(rev) = res.data.get("revision").and_then(|v| v.as_i64()) {
                let _ = fs::write(sync_revision_file_path(&app_data_dir, &file_path), rev.to_string());
            }
            let pending = state.inner.lock().unwrap().pending_sync_base_yaml.take();
            if let Some(by) = pending {
                let _ = fs::write(sync_base_file_path(&app_data_dir, &file_path), by);
            } else if file_name == USER_DICT_FILE_NAME {
                let _ = fs::write(sync_base_file_path(&app_data_dir, &file_path), &yaml);
            }
            Ok(res.data)
        }
        Err(e) => {
            handle_renewed(app, state, &e);
            state.inner.lock().unwrap().pending_sync_base_yaml = None;
            if e.conflict {
                Err("__CONFLICT__".to_string())
            } else {
                Err(api_err(e))
            }
        }
    }
}

#[tauri::command]
pub async fn sync_upload(
    app: AppHandle,
    state: State<'_, AppState>,
    base_revision: Option<i64>,
) -> Result<Value, String> {
    push_current_dict_internal(&app, &state, base_revision).await
}

#[tauri::command]
pub async fn sync_download_overwrite(
    app: AppHandle,
    state: State<'_, AppState>,
    use_cached: bool,
) -> Result<Option<SessionMeta>, String> {
    if !use_cached {
        let (base_url, user_info, file_name) = {
            let g = state.inner.lock().unwrap();
            let d = g.main_session.dict.as_ref().ok_or("未载入码表")?;
            (g.config.base_url.clone(), g.config.user_info.clone(), d.file_name.clone())
        };
        let query = vec![("title".to_string(), file_name.clone())];
        let res = api::request_json(
            &state.http,
            Method::GET,
            &base_url,
            "dict/pull",
            user_info.as_ref(),
            Some(&query),
            None,
        )
        .await
        .map_err(|e| e.message)?;
        handle_renewed(&app, &state, &res);
        if res.data.is_null() || res.data.as_str() == Some("") {
            return Ok(None);
        }
        let content = res.data.get("content").and_then(|v| v.as_str()).unwrap_or("");
        let title = res.data.get("title").and_then(|v| v.as_str()).unwrap_or(&file_name);
        let remote = Dict::parse_yaml(content, title, "", false)?;
        state.inner.lock().unwrap().sync_remote_dict = Some(remote);
    }

    let mut g = state.inner.lock().unwrap();
    let Some(mut remote) = g.sync_remote_dict.clone() else {
        return Ok(None);
    };
    if let Some(cur) = g.main_session.dict.as_ref() {
        remote.file_path = cur.file_path.clone();
        if remote.file_name.is_empty() {
            remote.file_name = cur.file_name.clone();
        }
    }
    g.main_session.set_dict(remote, -1);
    Ok(Some(g.main_session.meta()))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncIncreaseResult {
    pub added: usize,
    pub had_remote: bool,
    pub meta: SessionMeta,
}

#[tauri::command]
pub async fn sync_increase(
    app: AppHandle,
    state: State<'_, AppState>,
    use_cached: bool,
) -> Result<SyncIncreaseResult, String> {
    if !use_cached {
        let (base_url, user_info, file_name) = {
            let g = state.inner.lock().unwrap();
            let d = g.main_session.dict.as_ref().ok_or("未载入码表")?;
            (g.config.base_url.clone(), g.config.user_info.clone(), d.file_name.clone())
        };
        let query = vec![("title".to_string(), file_name.clone())];
        let res = api::request_json(
            &state.http,
            Method::GET,
            &base_url,
            "dict/pull",
            user_info.as_ref(),
            Some(&query),
            None,
        )
        .await
        .map_err(|e| e.message)?;
        handle_renewed(&app, &state, &res);
        if res.data.is_null() || res.data.as_str() == Some("") {
            state.inner.lock().unwrap().sync_remote_dict = None;
        } else {
            let content = res.data.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let title = res.data.get("title").and_then(|v| v.as_str()).unwrap_or(&file_name);
            let remote = Dict::parse_yaml(content, title, "", false)?;
            state.inner.lock().unwrap().sync_remote_dict = Some(remote);
        }
    }

    let (added, had_remote, meta) = {
        let mut g = state.inner.lock().unwrap();
        let remote = g.sync_remote_dict.clone();
        let s = &mut g.main_session;
        let d = s.dict.as_mut().ok_or("未载入码表")?;
        if let Some(ref r) = remote {
            let added = incremental_merge(d, r);
            s.selection.clear();
            s.rebuild_all_view();
            s.bump();
            (added, true, s.meta())
        } else {
            (0, false, s.meta())
        }
    };

    let _ = push_current_dict_internal(&app, &state, None).await?;
    Ok(SyncIncreaseResult {
        added,
        had_remote,
        meta,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoSyncResult {
    pub status: String,
    pub local_changed: bool,
    pub meta: Option<SessionMeta>,
}

#[tauri::command]
pub async fn run_auto_sync_user_dict(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AutoSyncResult, String> {
    let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| get_app_config_dir());
    let (cfg, file_name, file_path) = {
        let g = state.inner.lock().unwrap();
        let Some(d) = g.main_session.dict.as_ref() else {
            return Ok(AutoSyncResult { status: String::new(), local_changed: false, meta: None });
        };
        if !g.config.auto_sync_user_dict || d.file_name != USER_DICT_FILE_NAME {
            return Ok(AutoSyncResult { status: String::new(), local_changed: false, meta: None });
        }
        let has_user = g
            .config
            .user_info
            .as_ref()
            .and_then(|u| u.get("uid"))
            .map(|v| !v.is_null())
            .unwrap_or(false);
        if !has_user {
            return Ok(AutoSyncResult { status: String::new(), local_changed: false, meta: None });
        }
        (g.config.clone(), d.file_name.clone(), d.file_path.clone())
    };

    let query = vec![("title".to_string(), file_name.clone())];
    let meta_res = api::request_json(
        &state.http,
        Method::GET,
        &cfg.base_url,
        "dict/meta",
        cfg.user_info.as_ref(),
        Some(&query),
        None,
    )
    .await
    .map_err(|e| e.message)?;
    handle_renewed(&app, &state, &meta_res);

    let meta_empty = meta_res.data.is_null() || meta_res.data.as_str() == Some("");
    if meta_empty {
        match push_current_dict_internal(&app, &state, Some(0)).await {
            Ok(_) => {
                return Ok(AutoSyncResult {
                    status: "自动同步：已上传初始备份".to_string(),
                    local_changed: false,
                    meta: None,
                })
            }
            Err(e) => return Err(e),
        }
    }

    let remote_rev = meta_res
        .data
        .get("revision")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let local_rev: i64 = fs::read_to_string(sync_revision_file_path(&app_data_dir, &file_path))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    let base_yaml = fs::read_to_string(sync_base_file_path(&app_data_dir, &file_path)).ok();

    for attempt in 0..2 {
        let mut pull_rev = remote_rev;
        let remote_dict = if attempt == 0 && remote_rev > 0 && remote_rev == local_rev && base_yaml.is_some() {
            Dict::parse_yaml(base_yaml.as_deref().unwrap(), &file_name, &file_path, false)?
        } else {
            let pull_res = api::request_json(
                &state.http,
                Method::GET,
                &cfg.base_url,
                "dict/pull",
                cfg.user_info.as_ref(),
                Some(&query),
                None,
            )
            .await
            .map_err(|e| e.message)?;
            handle_renewed(&app, &state, &pull_res);
            if pull_res.data.is_null() || pull_res.data.as_str() == Some("") {
                let _ = push_current_dict_internal(&app, &state, None).await?;
                return Ok(AutoSyncResult {
                    status: "自动同步：已上传初始备份".to_string(),
                    local_changed: false,
                    meta: None,
                });
            }
            pull_rev = pull_res
                .data
                .get("revision")
                .and_then(|v| v.as_i64())
                .unwrap_or(remote_rev);
            let content = pull_res.data.get("content").and_then(|v| v.as_str()).unwrap_or("");
            Dict::parse_yaml(content, &file_name, &file_path, false)?
        };

        let base_dict = base_yaml
            .as_deref()
            .and_then(|y| Dict::parse_yaml(y, &file_name, &file_path, false).ok());

        let (local_changed, needs_upload, status_msg, next_base_yaml, updated_yaml, new_meta) = {
            let mut g = state.inner.lock().unwrap();
            let s = &mut g.main_session;
            let (local_changed, needs_upload, status_msg, next_base, updated_yaml) = {
                let d = s.dict.as_mut().ok_or("未载入码表")?;
                let merged = three_way_merge(base_dict.as_ref(), d, &remote_dict, base_dict.is_none());
                if merged.local_changed {
                    apply_chosen(d, &merged.chosen);
                }
                let status_msg = if !merged.conflicts.is_empty() {
                    let names: String = merged.conflicts.iter().take(3).cloned().collect::<Vec<_>>().join("、");
                    let suffix = if merged.conflicts.len() > 3 {
                        format!(" 等 {} 条", merged.conflicts.len())
                    } else {
                        String::new()
                    };
                    format!("自动同步：{names}{suffix} 两边都改过，已保留本地，未上传")
                } else if merged.needs_upload && merged.removed_by_local > 0 {
                    format!("自动同步：已同步删除 {} 条", merged.removed_by_local)
                } else if merged.needs_upload && merged.took_remote > 0 {
                    format!("自动同步：已收下云端 {} 条，并上传本地改动", merged.took_remote)
                } else if merged.needs_upload {
                    "自动同步：已上传本地改动".to_string()
                } else if merged.took_remote > 0 || merged.dropped > 0 {
                    format!("自动同步：已更新本地，收下 {} 条，删除 {} 条", merged.took_remote, merged.dropped)
                } else {
                    "自动同步：本地与云端一致".to_string()
                };

                let next_base = snapshot_dict(d, &merged.next_chosen).serialize_yaml();
                let updated_yaml = if merged.local_changed { Some(d.serialize_yaml()) } else { None };
                (merged.local_changed, merged.needs_upload, status_msg, next_base, updated_yaml)
            };
            let new_meta = if local_changed {
                s.selection.clear();
                s.rebuild_all_view();
                s.bump();
                Some(s.meta())
            } else {
                None
            };
            (local_changed, needs_upload, status_msg, next_base, updated_yaml, new_meta)
        };

        if let Some(yaml) = updated_yaml {
            fs::write(get_rime_config_dir(&cfg).join(&file_name), yaml)
                .map_err(|e| format!("写入本地词库失败: {e}"))?;
            if cfg.auto_deploy_on_save {
                let _ = apply_rime(&cfg);
            }
        }

        if !needs_upload {
            let _ = fs::write(sync_base_file_path(&app_data_dir, &file_path), next_base_yaml);
            if pull_rev > 0 {
                let _ = fs::write(sync_revision_file_path(&app_data_dir, &file_path), pull_rev.to_string());
            }
            return Ok(AutoSyncResult {
                status: status_msg,
                local_changed,
                meta: new_meta,
            });
        }

        state.inner.lock().unwrap().pending_sync_base_yaml = Some(next_base_yaml);
        match push_current_dict_internal(&app, &state, Some(pull_rev)).await {
            Ok(_) => {
                return Ok(AutoSyncResult {
                    status: status_msg,
                    local_changed,
                    meta: new_meta,
                });
            }
            Err(e) if e == "__CONFLICT__" && attempt == 0 => {
                continue;
            }
            Err(e) if e == "__CONFLICT__" => {
                return Ok(AutoSyncResult {
                    status: "自动同步：云端刚被别的设备写过，稍后重试".to_string(),
                    local_changed,
                    meta: new_meta,
                });
            }
            Err(e) => return Err(e),
        }
    }

    Ok(AutoSyncResult {
        status: "自动同步完成".to_string(),
        local_changed: false,
        meta: None,
    })
}

#[tauri::command]
pub fn open_window(app: AppHandle, label: String) -> Result<(), String> {
    crate::open_or_focus_window(&app, &label)
}

/// 手动检查 GitHub Release 是否有新版本（不自动提醒、不自动下载）。
#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::update::UpdateCheckResult, String> {
    let current = app
        .package_info()
        .version
        .to_string();
    crate::update::check_latest_release(&state.http, &current).await
}
