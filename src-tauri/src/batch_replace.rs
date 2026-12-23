//! 指定词条集合的查找替换：编码 / 词条 / 权重 / 备注。正则可开关。

use regex::{NoExpand, RegexBuilder};
use serde::Serialize;

use crate::dict::{Dict, Word};

/// 预览样例条数
const SAMPLE_LIMIT: usize = 8;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReplaceSample {
    pub id: u64,
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReplacePreview {
    pub view_count: usize,
    pub match_count: usize,
    pub samples: Vec<BatchReplaceSample>,
}

#[derive(Debug, Clone)]
pub struct BatchReplaceChange {
    pub id: u64,
    pub word: String,
    pub code: String,
    pub priority: String,
    pub note: String,
}

fn field_label(field: &str) -> &'static str {
    match field {
        "code" => "编码",
        "word" => "词条",
        "priority" => "权重",
        "note" => "备注",
        _ => "字段",
    }
}

fn field_value<'a>(w: &'a Word, field: &str) -> &'a str {
    match field {
        "code" => w.code.as_str(),
        "word" => w.word.as_str(),
        "priority" => w.priority.as_str(),
        "note" => w.note.as_str(),
        _ => "",
    }
}

fn set_field(w: &mut Word, field: &str, value: String) {
    match field {
        "code" => w.code = value,
        "word" => w.word = value,
        "priority" => w.priority = value,
        "note" => w.note = value,
        _ => {}
    }
}

fn target_fields(field: &str) -> Result<Vec<&'static str>, String> {
    match field {
        "code" => Ok(vec!["code"]),
        "word" => Ok(vec!["word"]),
        "priority" => Ok(vec!["priority"]),
        "note" => Ok(vec!["note"]),
        "all" => Ok(vec!["code", "word", "priority", "note"]),
        _ => Err("请选择要处理的字段".to_string()),
    }
}

/// `$&` 按整段匹配处理，与常见替换习惯一致；`$$` 仍表示字面 `$`。
fn normalize_replacement(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            if chars[i + 1] == '$' {
                out.push('$');
                out.push('$');
                i += 2;
                continue;
            }
            if chars[i + 1] == '&' {
                out.push_str("$0");
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn compile_regex(pattern: &str, ignore_case: bool, use_regex: bool) -> Result<regex::Regex, String> {
    if pattern.is_empty() {
        return Err(if use_regex {
            "请填写查找正则".to_string()
        } else {
            "请填写查找内容".to_string()
        });
    }
    // 关闭正则时按字面查找，避免 []() 被当成语法
    let source = if use_regex {
        pattern.to_string()
    } else {
        regex::escape(pattern)
    };
    RegexBuilder::new(&source)
        .case_insensitive(ignore_case)
        .build()
        .map_err(|e| format!("正则无效: {e}"))
}

fn replace_text(
    re: &regex::Regex,
    text: &str,
    replacement: &str,
    replace_all: bool,
    use_regex: bool,
) -> String {
    if use_regex {
        if replace_all {
            re.replace_all(text, replacement).into_owned()
        } else {
            re.replace(text, replacement).into_owned()
        }
    } else if replace_all {
        re.replace_all(text, NoExpand(replacement)).into_owned()
    } else {
        re.replace(text, NoExpand(replacement)).into_owned()
    }
}

/// 计算给定词条中会被改动的项，不写回码表。
pub fn plan_batch_replace(
    dict: &Dict,
    ids: &[u64],
    field: &str,
    pattern: &str,
    replacement: &str,
    ignore_case: bool,
    replace_all: bool,
    use_regex: bool,
) -> Result<(BatchReplacePreview, Vec<BatchReplaceChange>), String> {
    let fields = target_fields(field)?;
    let re = compile_regex(pattern, ignore_case, use_regex)?;
    // 普通替换按字面写入；$1、$& 只在开启正则时生效
    let replacement = if use_regex {
        normalize_replacement(replacement)
    } else {
        replacement.to_string()
    };
    let mut changes = Vec::new();
    let mut samples = Vec::new();

    for &id in ids {
        let Some(src) = dict.get_word(id) else { continue };
        let mut next = src.clone();
        let mut changed = false;
        for f in &fields {
            let before = field_value(src, f);
            if !re.is_match(before) {
                continue;
            }
            let after = replace_text(&re, before, &replacement, replace_all, use_regex);
            if after == before {
                continue;
            }
            set_field(&mut next, f, after.clone());
            changed = true;
            if samples.len() < SAMPLE_LIMIT {
                samples.push(BatchReplaceSample {
                    id,
                    field: field_label(f).to_string(),
                    before: before.to_string(),
                    after,
                });
            }
        }
        if changed {
            changes.push(BatchReplaceChange {
                id,
                word: next.word,
                code: next.code,
                priority: next.priority,
                note: next.note,
            });
        }
    }

    Ok((
        BatchReplacePreview {
            view_count: ids.len(),
            match_count: changes.len(),
            samples,
        },
        changes,
    ))
}

/// 把计划中的改动写回码表。
pub fn apply_batch_changes(dict: &mut Dict, changes: &[BatchReplaceChange]) -> usize {
    let mut n = 0usize;
    for c in changes {
        if dict.update_word(
            c.id,
            c.word.clone(),
            c.code.clone(),
            c.priority.clone(),
            c.note.clone(),
        ) {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::Dict;

    fn sample_dict() -> Dict {
        Dict::parse_yaml(
            "---\nname: t\n...\n中国\tkhlg\t10\t备注A\n人民\twnaa\t20\t\n",
            "t.dict.yaml",
            "",
            false,
        )
        .unwrap()
    }

    #[test]
    fn test_regex_capture_replace_code() {
        let dict = sample_dict();
        let ids: Vec<u64> = dict.words.iter().map(|w| w.id).collect();
        let (preview, changes) =
            plan_batch_replace(&dict, &ids, "code", r"^kh(.*)$", "zz$1", false, true, true).unwrap();
        assert_eq!(preview.view_count, 2);
        assert_eq!(preview.match_count, 1);
        assert_eq!(changes[0].code, "zzlg");
        assert_eq!(preview.samples[0].before, "khlg");
        assert_eq!(preview.samples[0].after, "zzlg");
    }

    #[test]
    fn test_dollar_amp_and_brackets() {
        let dict = sample_dict();
        let ids: Vec<u64> = dict.words.iter().map(|w| w.id).collect();
        let (_, changes) =
            plan_batch_replace(&dict, &ids, "word", r"(中)国", "[$1]", false, true, true).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].word, "[中]");
        let (_, changes2) =
            plan_batch_replace(&dict, &ids, "note", r"备注A", "$&!", false, true, true).unwrap();
        assert_eq!(changes2[0].note, "备注A!");
    }

    #[test]
    fn test_invalid_regex() {
        let dict = sample_dict();
        let ids: Vec<u64> = dict.words.iter().map(|w| w.id).collect();
        let err = plan_batch_replace(&dict, &ids, "code", "(", "x", false, true, true).unwrap_err();
        assert!(err.contains("正则无效"));
    }

    #[test]
    fn test_literal_replace_keeps_regex_chars() {
        let dict = sample_dict();
        let ids: Vec<u64> = dict.words.iter().map(|w| w.id).collect();
        let (_, changes) =
            plan_batch_replace(&dict, &ids, "word", "国", ".$1", false, true, false).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].word, "中.$1");
        let (_, none) =
            plan_batch_replace(&dict, &ids, "word", "(中)", "x", false, true, false).unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn test_replace_only_given_ids() {
        let dict = sample_dict();
        let ids = vec![dict.words[0].id];
        let (preview, changes) =
            plan_batch_replace(&dict, &ids, "note", r"备注A", "已改", false, true, true).unwrap();
        assert_eq!(preview.view_count, 1);
        assert_eq!(preview.match_count, 1);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].id, dict.words[0].id);
        assert_eq!(changes[0].note, "已改");
    }
}
