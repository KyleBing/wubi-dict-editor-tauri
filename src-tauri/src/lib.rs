mod analyze;
mod api;
mod batch_replace;
mod commands;
mod common_chars;
mod config;
mod dict;
mod dict_map;
mod diff;
mod pinyin;
mod state;
mod update;

use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::commands::open_path_system;
use crate::config::{get_app_config_dir, get_rime_config_dir, get_rime_exec_dir, list_dict_files, read_config_file};
use crate::state::AppState;

pub fn open_config_window(app: &AppHandle, tab: Option<&str>) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("config") {
        let _ = win.show();
        let _ = win.set_focus();
        if let Some(t) = tab {
            let _ = app.emit_to("config", "config-set-category", t);
        }
        return Ok(());
    }
    let url = match tab {
        Some(t) if !t.is_empty() => format!("config.html?tab={t}"),
        _ => "config.html".to_string(),
    };
    WebviewWindowBuilder::new(app, "config", WebviewUrl::App(url.into()))
        .title("五笔码表助手配置")
        .inner_size(860.0, 640.0)
        .min_inner_size(700.0, 480.0)
        .resizable(true)
        .build()
        .map_err(|e| format!("打开窗口失败: {e}"))?;
    Ok(())
}

pub fn open_or_focus_window(app: &AppHandle, label: &str) -> Result<(), String> {
    if label == "config" {
        return open_config_window(app, None);
    }
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }
    let (url, title, width, height) = match label {
        "tool" => ("tool.html", "码表处理工具", 1080.0, 680.0),
        "config" => ("config.html", "五笔码表助手配置", 860.0, 640.0),
        _ => return Err("未知窗口".to_string()),
    };
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(700.0, 480.0)
        .resizable(true)
        .build()
        .map_err(|e| format!("打开窗口失败: {e}"))?;
    Ok(())
}

fn build_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let config_menu = SubmenuBuilder::new(app, "配置")
        .item(&MenuItemBuilder::with_id("open_config", "配置").accelerator("CmdOrCtrl+,").build(app)?)
        .item(&MenuItemBuilder::with_id("refresh_all", "刷新").build(app)?)
        .item(&MenuItemBuilder::with_id("open_devtools", "打开调试窗口").build(app)?)
        .item(&MenuItemBuilder::with_id("close_devtools", "关闭调试窗口").build(app)?)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "编辑")
        .item(&PredefinedMenuItem::undo(app, Some("撤销"))?)
        .item(&PredefinedMenuItem::redo(app, Some("重做"))?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, Some("剪切"))?)
        .item(&PredefinedMenuItem::copy(app, Some("拷贝"))?)
        .item(&PredefinedMenuItem::paste(app, Some("粘贴"))?)
        .item(&PredefinedMenuItem::select_all(app, Some("全选"))?)
        .build()?;

    let folder_menu = SubmenuBuilder::new(app, "文件夹")
        .item(&MenuItemBuilder::with_id("folder_rime", "打开 Rime 配置文件夹").build(app)?)
        .item(&MenuItemBuilder::with_id("folder_exec", "打开 Rime 程序文件夹").build(app)?)
        .item(&MenuItemBuilder::with_id("folder_config", "打开工具配置文件夹").build(app)?)
        .build()?;

    let tool_menu = SubmenuBuilder::new(app, "码表处理工具")
        .item(&MenuItemBuilder::with_id("open_tool", "码表处理工具").accelerator("CmdOrCtrl+T").build(app)?)
        .build()?;

    let about_menu = SubmenuBuilder::new(app, "关于")
        .item(&PredefinedMenuItem::minimize(app, Some("最小化"))?)
        .item(&MenuItemBuilder::with_id("open_about", "关于五笔码表助手").build(app)?)
        .item(&MenuItemBuilder::with_id("open_update", "检查更新").build(app)?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, Some("退出"))?)
        .build()?;

    MenuBuilder::new(app)
        .item(&config_menu)
        .item(&edit_menu)
        .item(&folder_menu)
        .item(&tool_menu)
        .item(&about_menu)
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config = read_config_file();
    let file_list = list_dict_files(&config);
    let dict_map = commands::load_initial_dict_map(&config);
    let app_state = AppState::new(config, file_list, dict_map);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle();
            if let Ok(menu) = build_menu(handle) {
                let _ = app.set_menu(menu);
            }

            if let Some(main_win) = app.get_webview_window("main") {
                let app_handle = handle.clone();
                main_win.on_window_event(move |event| match event {
                    WindowEvent::Destroyed => {
                        for label in ["tool", "config"] {
                            if let Some(w) = app_handle.get_webview_window(label) {
                                let _ = w.close();
                            }
                        }
                    }
                    WindowEvent::Focused(true) => {
                        let _ = app_handle.emit_to("main", "window-focused", ());
                    }
                    _ => {}
                });
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
                let _ = handle.plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                }).build());
                #[cfg(target_os = "macos")]
                let primary_mod = Modifiers::SUPER;
                #[cfg(not(target_os = "macos"))]
                let primary_mod = Modifiers::CONTROL;
                let s1 = Shortcut::new(Some(primary_mod | Modifiers::SHIFT | Modifiers::ALT), Code::KeyI);
                let _ = handle.global_shortcut().register(s1);
                let s2 = Shortcut::new(None, Code::F9);
                let _ = handle.global_shortcut().register(s2);
            }

            Ok(())
        })
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            match id {
                "open_config" => {
                    let _ = open_config_window(app, None);
                }
                "open_about" => {
                    let _ = open_config_window(app, Some("about"));
                }
                "open_update" => {
                    let _ = open_config_window(app, Some("update"));
                }
                "open_tool" => {
                    let _ = open_or_focus_window(app, "tool");
                }
                "refresh_all" => {
                    for label in ["main", "tool", "config"] {
                        if let Some(w) = app.get_webview_window(label) {
                            let _ = w.eval("window.location.reload()");
                        }
                    }
                }
                "open_devtools" => {
                    for label in ["main", "tool", "config"] {
                        if let Some(w) = app.get_webview_window(label) {
                            if w.is_focused().unwrap_or(false) {
                                w.open_devtools();
                                break;
                            }
                        }
                    }
                }
                "close_devtools" => {
                    for label in ["main", "tool", "config"] {
                        if let Some(w) = app.get_webview_window(label) {
                            if w.is_focused().unwrap_or(false) {
                                w.close_devtools();
                                break;
                            }
                        }
                    }
                }
                "folder_rime" => {
                    let cfg = read_config_file();
                    let _ = open_path_system(&get_rime_config_dir(&cfg));
                }
                "folder_exec" => {
                    let cfg = read_config_file();
                    if let Some(dir) = get_rime_exec_dir(&cfg.rime_exec_dir) {
                        let _ = open_path_system(&dir);
                    }
                }
                "folder_config" => {
                    let dir = get_app_config_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = open_path_system(&dir);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::get_file_list,
            commands::get_shortcut_homes_cmd,
            commands::resolve_rime_exec_dir,
            commands::validate_rime_exec_dir,
            commands::apply_rime_cmd,
            commands::open_folder,
            commands::open_dict_outside,
            commands::reload_dict_map,
            commands::import_dict_map_file,
            commands::decode_word_cmd,
            commands::load_main_dict_file,
            commands::load_tool_dict_file,
            commands::get_session_meta,
            commands::get_view_slice,
            commands::get_word_by_id,
            commands::refresh_view,
            commands::set_active_group,
            commands::search_words,
            commands::filter_by_length,
            commands::select_toggle,
            commands::select_range,
            commands::select_all,
            commands::select_group,
            commands::select_clear,
            commands::select_invert,
            commands::get_selected_word_ids,
            commands::add_word,
            commands::update_word,
            commands::preview_batch_replace,
            commands::apply_batch_replace,
            commands::delete_word,
            commands::delete_selected,
            commands::move_word,
            commands::sort_dict,
            commands::shuffle_dict,
            commands::add_common_priority,
            commands::check_repetition,
            commands::check_same_code_with_single,
            commands::check_error_words,
            commands::analyze_compound_entries,
            commands::correct_selected_words,
            commands::generate_codes_for_all,
            commands::remove_priority_zero,
            commands::remove_words_in_main_dict,
            commands::add_group_before,
            commands::delete_group,
            commands::rename_group,
            commands::move_group,
            commands::reorder_group,
            commands::get_words_redundancy,
            commands::search_same_code_all,
            commands::save_main_dict,
            commands::save_tool_dict,
            commands::generate_sql_file,
            commands::load_target_dict,
            commands::move_selected_to_target,
            commands::add_selection_to_pinyin,
            commands::main_compare_start,
            commands::main_compare_set_filter,
            commands::main_compare_get_slice,
            commands::main_compare_apply,
            commands::main_compare_apply_batch,
            commands::main_compare_save_right,
            commands::main_compare_close,
            commands::tool_compare_with_file,
            commands::get_diff_slice,
            commands::export_diff_tab,
            commands::api_login,
            commands::api_request,
            commands::upload_selected_words,
            commands::update_extra_dict,
            commands::extra_word_add,
            commands::extra_word_modify,
            commands::extra_words_delete,
            commands::sync_compare_remote,
            commands::sync_upload,
            commands::sync_download_overwrite,
            commands::sync_increase,
            commands::run_auto_sync_user_dict,
            commands::open_window,
            commands::check_app_update,
        ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::config::{migrate_base_url, DEFAULT_BASE_URL};
    use super::dict::Dict;
    use super::dict_map::DictMap;
    use super::diff::{apply_chosen, compare_dicts, three_way_merge};
    use super::pinyin::add_words_to_pinyin_dict;

    #[test]
    fn test_parse_and_serialize_yaml_normal() {
        let yaml = "---\nname: test\n...\n工\ta\n工作\taw\t100\n中国\tkhl\t50\t备注\n";
        let d = Dict::parse_yaml(yaml, "test.dict.yaml", "/tmp/test.dict.yaml", false).unwrap();
        assert!(!d.is_group_mode);
        assert_eq!(d.count(), 3);
        assert_eq!(d.words[2].note, "备注");
        let out = d.serialize_yaml();
        assert!(out.contains("中国\tkhl\t50\t备注"));
    }

    #[test]
    fn test_extra_dict_persists_remote_ids() {
        let yaml = "---\nname: wubi86_jidian_extra\ndict_grouped: true\n...\n## 5\t汽车\n朗逸\tyvqk\t\t\t1001\n验车\tcwlg\t20\t备注\t1002\n";
        let d = Dict::parse_yaml(yaml, "wubi86_jidian_extra.dict.yaml", "", false).unwrap();
        assert_eq!(d.groups.len(), 1);
        assert_eq!(d.groups[0].id, 5);
        assert_eq!(d.groups[0].group_name, "汽车");
        assert_eq!(d.groups[0].dict[0].id, 1001);
        assert_eq!(d.groups[0].dict[1].id, 1002);
        assert_eq!(d.groups[0].dict[1].note, "备注");
        let out = d.serialize_yaml();
        assert!(out.contains("## 5\t汽车"));
        assert!(out.contains("朗逸\tyvqk\t\t\t1001"));
        assert!(out.contains("验车\tcwlg\t20\t备注\t1002"));
        assert!(!out.contains("朗逸\tyvqk\t1001"));
        let d2 = Dict::parse_yaml(&out, "wubi86_jidian_extra.dict.yaml", "", false).unwrap();
        assert_eq!(d2.groups[0].dict[0].id, 1001);
        assert_eq!(d2.groups[0].dict[0].note, "");
        assert_eq!(d2.groups[0].dict[1].id, 1002);
        assert_eq!(d2.groups[0].dict[1].note, "备注");
    }

    fn test_parse_and_serialize_yaml_grouped() {
        let yaml = "---\nname: g\ndict_grouped: true\n...\n## 常用\n工作\taw\t10\n\n## 技术\n代码\twd\n";
        let d = Dict::parse_yaml(yaml, "g.dict.yaml", "", false).unwrap();
        assert!(d.is_group_mode);
        assert_eq!(d.groups.len(), 2);
        assert_eq!(d.groups[0].group_name, "常用");
        assert_eq!(d.groups[1].group_name, "技术");
        assert_eq!(d.count(), 2);
    }

    #[test]
    fn test_dict_map_decode() {
        let src = "---\n...\n工\taaaa\n作\twthf\n中\tkhk\n华\twxf\n国\tlgyi\n人\twwww\n民\tnav\n共\tawu\n和\ttkg\n";
        let dm = DictMap::build_from_rime_dict(src);
        assert_eq!(dm.decode_word("工作"), "aawt");
        assert_eq!(dm.decode_word("中国人"), "klww");
        assert_eq!(dm.decode_word("中华人民共和国"), "kwwl");
    }

    #[test]
    fn test_compare_and_three_way_merge() {
        let base = Dict::parse_yaml("---\n...\n甲\taaaa\t10\n乙\tbbbb\t10\n丙\tcccc\t10\n", "u", "", false).unwrap();
        let mut local = Dict::parse_yaml("---\n...\n甲\taaaa\t10\n丙\tcccc\t20\n丁\tdddd\t10\n", "u", "", false).unwrap();
        let remote = Dict::parse_yaml("---\n...\n甲\taaaa\t10\n乙\tbbbb\t10\n丙\tcccc\t10\n戊\teeee\t10\n", "u", "", false).unwrap();

        let diff = compare_dicts(&local, Some(&remote));
        assert_eq!(diff.same_count, 1);
        assert_eq!(diff.only_local.len(), 1);
        assert_eq!(diff.only_remote.len(), 2);
        assert_eq!(diff.changed.len(), 1);

        let merged = three_way_merge(Some(&base), &local, &remote, false);
        assert!(merged.conflicts.is_empty());
        assert_eq!(merged.removed_by_local, 1); // 乙 deleted locally
        assert_eq!(merged.took_remote, 1);      // 戊 added remotely
        assert!(merged.local_changed);
        assert!(merged.needs_upload);
        apply_chosen(&mut local, &merged.chosen);
        assert_eq!(local.count(), 4);
    }

    #[test]
    fn test_pinyin_add() {
        let mut py = Dict::parse_yaml("---\n...\n中\tzhong\n国\tguo\n人\tren\n", "py", "", false).unwrap();
        let src = Dict::parse_yaml("---\n...\n中国\tkhl\n中\tkhk\n未知\tzz\n", "wb", "", false).unwrap();
        let rep = add_words_to_pinyin_dict(&mut py, &src.words);
        assert_eq!(rep.added_count, 1);
        assert_eq!(rep.skipped, vec!["中"]);
        assert_eq!(rep.failed, vec!["未知"]);
        assert_eq!(py.count(), 4);
    }

    #[test]
    fn test_migrate_base_url() {
        assert_eq!(migrate_base_url("https://kylebing.cn/portal/"), DEFAULT_BASE_URL);
        assert_eq!(migrate_base_url("http://kylebing.cn/wubi/portal/"), DEFAULT_BASE_URL);
        assert_eq!(migrate_base_url("https://example.com/api"), "https://example.com/api");
    }

    #[test]
    fn test_word_operations_config_defaults() {
        use super::config::AppConfig;

        let empty: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(empty.word_operations.move_up_down);
        assert!(empty.word_operations.swap_priority);
        assert!(empty.word_operations.edit);
        assert!(empty.word_operations.delete);

        let partial: AppConfig =
            serde_json::from_str(r#"{"wordOperations":{"delete":false}}"#).unwrap();
        assert!(partial.word_operations.move_up_down);
        assert!(partial.word_operations.swap_priority);
        assert!(partial.word_operations.edit);
        assert!(!partial.word_operations.delete);
    }

    #[test]
    fn test_same_code_order_filters() {
        use crate::state::DictSession;

        // 含 sort: by_weight，验证按数值权重（"100" > "20" > "9"）排序
        let yaml = "---\nname: t\nsort: by_weight\n...\n\
            工\ta\t100\n\
            工人\ta\t20\n\
            但是\tb\t20\n\
            了\tb\t9\n\
            一\tg\t50\n\
            一起\tg\t30\n\
            乙\tg\t10\n\
            中国\tk\t10\n\
            中心\tk\t5\n\
            独\td\t1\n";
        let d = Dict::parse_yaml(yaml, "t.dict.yaml", "", false).unwrap();
        let mut s = DictSession::default();
        s.set_dict(d, -1);

        // 全部重码：a(2) + b(2) + g(3) + k(2) = 9
        s.apply_same_code_with_single("any");
        assert_eq!(s.view_word_count, 9);

        // 与单字重码：a(2) + b(2) + g(3) = 7
        s.apply_same_code_with_single("all");
        assert_eq!(s.view_word_count, 7);

        // 单字在前（所有单字在词前）：仅 a(工100, 工人20) = 2
        s.apply_same_code_with_single("singleFirst");
        assert_eq!(s.view_word_count, 2);

        // 词在单字前（存在词在单字前）：b(但是20, 了9) + g(一50, 一起30, 乙10) = 5
        s.apply_same_code_with_single("phraseFirst");
        assert_eq!(s.view_word_count, 5);
    }

    #[test]
    fn test_common_chars_and_same_code_filter() {
        use crate::common_chars::{rank_map, MID_500, TAIL_500, TOP_500};
        use crate::state::{DictSession, ViewRowDto};

        assert_eq!(TOP_500.chars().count(), 500);
        assert_eq!(MID_500.chars().count(), 500);
        assert_eq!(TAIL_500.chars().count(), 500);
        let all = rank_map("all");
        assert_eq!(all.len(), 1500);
        assert_eq!(all.get(&'的'), Some(&1));
        assert_eq!(all.get(&'统'), Some(&500));
        assert_eq!(all.get(&'查'), Some(&501));
        assert_eq!(all.get(&'珠'), Some(&1000));
        assert_eq!(all.get(&'鼓'), Some(&1001));
        assert_eq!(all.get(&'航'), Some(&1500));

        // 构造含 top500(的=1, 一=2)、mid500(查=501)、tail500(鼓=1001) 与生僻单字(𪠽)的词库
        let yaml = "---\nname: c\nsort: by_weight\n...\n\
            但是\tg\t100\n\
            一\tg\t50\n\
            的\tr\t100\n\
            白的\tr\t50\n\
            𪠽\tr\t10\n\
            是\tj\t80\n\
            不\ti\t80\n\
            查找\tsj\t90\n\
            查\tsj\t20\n\
            鼓\tfk\t90\n\
            鼓掌\tfk\t20\n\
            𪠽\tzz\t90\n\
            生僻\tzz\t20\n\
            一\txx\t90\n\
            的\txx\t20\n";
        let d = Dict::parse_yaml(yaml, "c.dict.yaml", "", false).unwrap();
        let mut s = DictSession::default();
        s.set_dict(d, -1);

        let words_in_view = |s: &DictSession| -> Vec<(String, String)> {
            s.get_slice(0, 100)
                .into_iter()
                .filter_map(|r| match r {
                    ViewRowDto::Word { word, indicator, .. } => Some((word, indicator)),
                    _ => None,
                })
                .collect()
        };

        // top500 全部：匹配 r(的=1, 白的, 𪠽) 与 g(但是, 一=2)；xx 仅有单字无词条不匹配；按常用字序号排序 r 在 g 前
        s.apply_same_code_filtered("all", Some("top500"));
        assert_eq!(
            words_in_view(&s),
            vec![
                ("的".into(), "#1 常1".into()),
                ("白的".into(), "#2 词".into()),
                ("𪠽".into(), "#3 单".into()),
                ("但是".into(), "#1 词↑".into()),
                ("一".into(), "#2 常2".into()),
            ]
        );

        // top500 单字在前：r 中常用字「的」在「白的」前（尽管生僻字「𪠽」在后，仍视为常用字在前）
        s.apply_same_code_filtered("singleFirst", Some("top500"));
        assert_eq!(s.view_word_count, 3);
        assert_eq!(words_in_view(&s)[0].0, "的");

        // top500 词在前：仅 g(但是, 一)
        s.apply_same_code_filtered("phraseFirst", Some("top500"));
        assert_eq!(s.view_word_count, 2);
        assert_eq!(words_in_view(&s)[0], ("但是".into(), "#1 词↑".into()));

        // mid500：仅 sj(查找, 查=501)
        s.apply_same_code_filtered("all", Some("mid500"));
        assert_eq!(
            words_in_view(&s),
            vec![("查找".into(), "#1 词↑".into()), ("查".into(), "#2 常501".into())]
        );

        // tail500：仅 fk(鼓=1001, 鼓掌)
        s.apply_same_code_filtered("singleFirst", Some("tail500"));
        assert_eq!(
            words_in_view(&s),
            vec![("鼓".into(), "#1 常1001".into()), ("鼓掌".into(), "#2 词".into())]
        );

        // 全部 1500：r(3) + g(2) + sj(2) + fk(2) = 9（不包含生僻字 zz 与纯单字 xx）
        s.apply_same_code_filtered("all", Some("all"));
        assert_eq!(s.view_word_count, 9);
    }

    #[test]
    fn test_phrase_first_shorter_single_code_hint() {
        use crate::state::{DictSession, ViewRowDto};

        let yaml = "---\nname: h\nsort: by_weight\n...\n\
            的\tr\t100\n\
            的\trq\t100\n\
            但是\trqyy\t100\n\
            的\trqyy\t50\n\
            是\tj\t100\n\
            是否\tj\t50\n\
            什么\tjghu\t100\n\
            是\tjghu\t50\n\
            不来\tg\t100\n\
            不\tg\t50\n\
            不要\tgi\t100\n\
            不\tgi\t50\n\
            工\taa\t100\n\
            工人\taaa\t100\n\
            工\taaa\t50\n\
            一\tgg\t100\n\
            一起\tgg\t80\n\
            乙\tgg\t50\n";
        let d = Dict::parse_yaml(yaml, "h.dict.yaml", "", false).unwrap();
        let mut s = DictSession::default();
        s.set_dict(d, -1);

        let rows = |s: &DictSession| -> Vec<(String, String, String)> {
            s.get_slice(0, 100)
                .into_iter()
                .filter_map(|r| match r {
                    ViewRowDto::Word { code, word, indicator, .. } => Some((code, word, indicator)),
                    _ => None,
                })
                .collect()
        };

        // 普通「词在单字前」模式
        s.apply_same_code_with_single("phraseFirst");
        let list = rows(&s);
        // aaa: 「工」在更短独码 aa 上已在前
        assert!(list.contains(&("aaa".into(), "工".into(), "#2 单 · 已有 aa 在前".into())));
        // g / gi: 「不」在更短码 g 上也被词压在后面，均无更短前置
        assert!(list.contains(&("g".into(), "不".into(), "#2 单 · 无更短前置".into())));
        assert!(list.contains(&("gi".into(), "不".into(), "#2 单 · 无更短前置".into())));
        // gg: 「一」本身已在词前，不追加提示；「乙」在词后且无更短前置
        assert!(list.contains(&("gg".into(), "一".into(), "#1 单".into())));
        assert!(list.contains(&("gg".into(), "乙".into(), "#3 单 · 无更短前置".into())));
        // jghu: 「是」在 j 上排在「是否」前
        assert!(list.contains(&("jghu".into(), "是".into(), "#2 单 · 已有 j 在前".into())));
        // rqyy: 「的」同时有 r 和 rq，取最短的 r
        assert!(list.contains(&("rqyy".into(), "的".into(), "#2 单 · 已有 r 在前".into())));

        // 常用字「词在前」模式同样标注
        s.apply_same_code_filtered("phraseFirst", Some("top500"));
        let clist = rows(&s);
        assert!(clist.contains(&("rqyy".into(), "的".into(), "#2 常1 · 已有 r 在前".into())));
        assert!(clist.contains(&("jghu".into(), "是".into(), "#2 常3 · 已有 j 在前".into())));
        assert!(clist.contains(&("gi".into(), "不".into(), "#2 常5 · 无更短前置".into())));
        // 非词在前模式不追加提示
        s.apply_same_code_filtered("all", Some("top500"));
        assert!(rows(&s).contains(&("rqyy".into(), "的".into(), "#2 常1".into())));

        // 「仅无更短前置」过滤（普通模式）：排除 aaa(工->aa)、jghu(是->j)、rqyy(的->r)，保留 g、gg、gi
        s.apply_same_code_filtered_opts("phraseFirst", None, true);
        let codes: std::collections::BTreeSet<String> =
            rows(&s).into_iter().map(|(c, _, _)| c).collect();
        assert_eq!(codes, ["g", "gg", "gi"].into_iter().map(String::from).collect());

        // 「仅无更短前置」过滤（常用字 top500）：排除 rqyy(的->r)、jghu(是->j)，保留 g、gi（gg 中「一」在词前、「乙」不在 top500）
        s.apply_same_code_filtered_opts("phraseFirst", Some("top500"), true);
        let ccodes: std::collections::BTreeSet<String> =
            rows(&s).into_iter().map(|(c, _, _)| c).collect();
        assert_eq!(ccodes, ["g", "gi"].into_iter().map(String::from).collect());
    }

    #[test]
    fn test_parse_compare_dict_auto_strip_header() {
        use crate::commands::parse_compare_dict;

        // 1. 极点/小小 [Description] ... [Text]
        let jidian = "\u{feff}[Description]\nName=极点五笔\nMaxCodes=4\n[Text]\na 工 戈\naa 式 匿\n";
        let p = parse_compare_dict(jidian, "jidian.txt", "/tmp/jidian.txt", Some("auto"), Some("\t"), false).unwrap();
        assert!(!p.is_yaml);
        assert_eq!(p.format, "cww");
        assert_eq!(p.separator, " ");
        assert_eq!(p.skipped_header_lines, 4);
        assert_eq!(p.dict.count(), 4);
        assert!(p.prefix.contains("[Text]\n"));

        // 2. Rime YAML 无 .yaml 扩展名
        let rime_txt = "# Rime\n---\nname: test\n...\n工\ta\t100\n了\tb\n";
        let p2 = parse_compare_dict(rime_txt, "export.txt", "/tmp/export.txt", Some("auto"), Some("\t"), false).unwrap();
        assert!(p2.is_yaml);
        assert_eq!(p2.skipped_header_lines, 4);
        assert_eq!(p2.dict.count(), 2);

        // 3. 自由文本头部（注释、说明、key=val、表头行）+ cw/Tab
        let custom = "# 导出的词库\nAuthor: test\nName=demo\n\n编码\t词条\na\t工\nb\t了\n";
        let p3 = parse_compare_dict(custom, "custom.txt", "/tmp/custom.txt", Some("auto"), Some("\t"), false).unwrap();
        assert_eq!(p3.format, "cw");
        assert_eq!(p3.separator, "\t");
        assert_eq!(p3.skipped_header_lines, 5);
        assert_eq!(p3.dict.count(), 2);

        // 4. BEGIN_TABLE / END_TABLE
        let tbl = "Version=1\nBEGIN_TABLE\na\t工\nb\t了\nEND_TABLE\n";
        let p4 = parse_compare_dict(tbl, "tbl.txt", "/tmp/tbl.txt", Some("auto"), Some("\t"), false).unwrap();
        assert_eq!(p4.skipped_header_lines, 2);
        assert_eq!(p4.dict.count(), 2);
        assert!(p4.suffix.starts_with("END_TABLE"));
    }

    #[test]
    #[ignore]
    fn bench_800k_compare() {
        let chars: Vec<char> = "一是在不了有和人这中大为上个国我以要他时来用们生到作地于出就分对成会可主发年动同工也能下过子说产种面而方后多定行学法所民得经十三之进着等部度家电力里如水化高自二理起小物现实加量都两体制机当使点从业本去把性好应开它合还因由其些然前外天政四日那社义事平形相全表间样与关各重新线内数正心反你明看原又么利比或但质气第向道命此变条只没结解问意建月公无系军很情者最立代想已通并提直题党程展五果料象员革位入常文总次品式活设及管特件长求老头基资边流路级少图山统接知较将组见计别她手角期根论运农指几九区强放决西被干做必战先回则任取据处队南给色光门即保治北造百规热领七海口东导器压志世金增争济阶油思术极交受联什认六共权收证改清己美再采转更单风切打白教速花带安场身车例真务具万每目至达走积示议声报斗完类八离华名确才科张信马节话米整空元况今集温传土许步群广石记需段研界拉林律叫且究观越织装影算低持音众书布复容儿须际商非验连断深难近矿千周委素技备半办青省列习响约支般史感劳便团往酸历市克何除消构府称太准精值号率族维划选标写存候毛亲快效斯院查江型眼王按格养易置派层片始却专状育厂京识适属圆包火住调满县局照参红细引听该铁价严".chars().collect();
        let letters = b"abcdefghijklmnopqrstuvwxy";
        let make = |mutate: bool| -> String {
            let mut s = String::with_capacity(20_000_000);
            s.push_str("---\nname: b\n...\n");
            let mut x: u32 = 123456789;
            let clen = chars.len();
            for i in 0..800_000usize {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let r1 = (x as usize) % clen;
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let r2 = (x as usize) % clen;
                let c1 = chars[i % clen];
                let c2 = chars[(i / clen) % clen];
                let c3 = chars[r1];
                let c4 = chars[r2];
                let mut prio = (i % 100) * 10;
                if mutate && i % 20 == 0 && (i / 20) % 2 == 1 {
                    s.push(c1); s.push(c2); s.push(c4); s.push(c3); s.push('甲');
                } else {
                    s.push(c1); s.push(c2); s.push(c3); s.push(c4);
                    if mutate && i % 20 == 0 { prio += 1; }
                }
                s.push('\t');
                s.push(letters[i % 25] as char);
                s.push(letters[(i * 7) % 25] as char);
                s.push(letters[(i * 13) % 25] as char);
                s.push(letters[(i * 17) % 25] as char);
                s.push('\t');
                s.push_str(&prio.to_string());
                s.push('\n');
            }
            s
        };
        let a = make(false);
        let b = make(true);
        let t0 = std::time::Instant::now();
        let da = Dict::parse_yaml(&a, "a", "", false).unwrap();
        let db = Dict::parse_yaml(&b, "b", "", false).unwrap();
        let t1 = std::time::Instant::now();
        let diff = compare_dicts(&da, Some(&db));
        let t2 = std::time::Instant::now();
        println!("RUST_BENCH: parse2={}ms compare={}ms total={}ms onlyA={} onlyB={} changed={} same={}",
            (t1 - t0).as_millis(), (t2 - t1).as_millis(), (t2 - t0).as_millis(),
            diff.only_local.len(), diff.only_remote.len(), diff.changed.len(), diff.same_count);
    }

    #[test]
    #[ignore]
    fn bench_core_ops() {
        use std::time::Instant;
        let common: Vec<char> = format!(
            "{}{}{}",
            crate::common_chars::TOP_500,
            crate::common_chars::MID_500,
            crate::common_chars::TAIL_500
        )
        .chars()
        .collect();
        let letters = b"abcdefghijklmnopqrstuvwxy";

        for &n in &[100_000usize, 800_000usize] {
            let mut raw = String::with_capacity(n * 24);
            raw.push_str("---\nname: bench\nsort: by_weight\n...\n");
            // 写入 1500 个常用单字（含部分重码），确保常用字同码场景真实命中
            for (i, &ch) in common.iter().enumerate() {
                raw.push(ch);
                raw.push('\t');
                raw.push(letters[i % 25] as char);
                raw.push(letters[(i / 25) % 25] as char);
                if i % 3 != 0 {
                    raw.push(letters[(i * 7) % 25] as char);
                }
                raw.push('\t');
                raw.push_str(&((1500 - i) * 5).to_string());
                raw.push('\n');
            }
            let mut x: u32 = 987654321;
            let clen = common.len();
            for i in common.len()..n {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let r1 = (x as usize) % clen;
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let r2 = (x as usize) % clen;
                raw.push(common[i % clen]);
                raw.push(common[r1]);
                if i % 2 == 0 {
                    raw.push(common[r2]);
                }
                raw.push('\t');
                raw.push(letters[i % 25] as char);
                raw.push(letters[(i / 25) % 25] as char);
                raw.push(letters[(i * 7) % 25] as char);
                if i % 20 != 0 {
                    raw.push(letters[(i * 13) % 25] as char);
                }
                raw.push('\t');
                raw.push_str(&((i % 500) * 10).to_string());
                raw.push('\n');
            }

            let t0 = Instant::now();
            let dict = Dict::parse_yaml(&raw, "bench.dict.yaml", "", false).unwrap();
            let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let mut session = crate::state::DictSession::default();
            session.set_dict(dict, -1);

            let t0 = Instant::now();
            let _slice = session.get_slice(n / 2, 200);
            let slice_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let t0 = Instant::now();
            session.apply_search("abc", "", "code", false).unwrap();
            let search_code_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let search_code_hits = session.view_word_count;

            let t0 = Instant::now();
            session.apply_search("", "的是", "phrase", false).unwrap();
            let search_word_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let search_word_hits = session.view_word_count;

            let t0 = Instant::now();
            session.apply_repetition(false, true);
            let rep_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let rep_hits = session.view_word_count;

            let t0 = Instant::now();
            session.apply_same_code_filtered_opts("any", None, false);
            let same_any_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let same_any_hits = session.view_word_count;

            let t0 = Instant::now();
            session.apply_same_code_filtered_opts("phraseFirst", Some("all"), true);
            let same_common_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let same_common_hits = session.view_word_count;

            let t0 = Instant::now();
            session.dict.as_mut().unwrap().sort(-1);
            let sort_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let t0 = Instant::now();
            let out = session.dict.as_ref().unwrap().serialize_yaml();
            let ser_ms = t0.elapsed().as_secs_f64() * 1000.0;

            println!(
                "BENCH n={n} bytes={}: parse={parse_ms:.1}ms search_code={search_code_ms:.2}ms({search_code_hits}) search_word={search_word_ms:.2}ms({search_word_hits}) slice200={slice_ms:.3}ms rep={rep_ms:.1}ms({rep_hits}) same_all={same_any_ms:.1}ms({same_any_hits}) same_common1500_no_shorter={same_common_ms:.1}ms({same_common_hits}) sort={sort_ms:.1}ms serialize={ser_ms:.1}ms(out={})",
                raw.len(),
                out.len()
            );
        }
    }
}
