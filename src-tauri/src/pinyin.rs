use ahash::{AHashMap, AHashSet};
use serde::Serialize;

use crate::dict::{Dict, Word};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinyinAddReport {
    pub added_count: usize,
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
}

pub fn add_words_to_pinyin_dict(pinyin_dict: &mut Dict, selected: &[Word]) -> PinyinAddReport {
    let mut char_pinyin: AHashMap<char, String> = AHashMap::new();
    let mut existing_words: AHashSet<String> = AHashSet::new();

    let mut visit = |w: &Word| {
        existing_words.insert(w.word.clone());
        let mut chars = w.word.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            if !w.code.is_empty() && !char_pinyin.contains_key(&ch) {
                char_pinyin.insert(ch, w.code.clone());
            }
        }
    };

    if pinyin_dict.is_group_mode {
        for g in &pinyin_dict.groups {
            for w in &g.dict {
                visit(w);
            }
        }
    } else {
        for w in &pinyin_dict.words {
            visit(w);
        }
    }

    let mut to_add = Vec::new();
    let mut skipped = Vec::new();
    let mut failed = Vec::new();

    for src in selected {
        if existing_words.contains(&src.word) {
            skipped.push(src.word.clone());
            continue;
        }
        let mut codes = Vec::new();
        let mut ok = true;
        for ch in src.word.chars() {
            if let Some(c) = char_pinyin.get(&ch) {
                codes.push(c.as_str());
            } else {
                ok = false;
                break;
            }
        }
        if !ok || codes.is_empty() {
            failed.push(src.word.clone());
            continue;
        }
        let id = pinyin_dict.last_index;
        pinyin_dict.last_index += 1;
        to_add.push(Word {
            id,
            code: codes.join(" "),
            word: src.word.clone(),
            priority: src.priority.clone(),
            note: src.note.clone(),
            indicator: String::new(),
        });
    }

    let added_count = to_add.len();
    if added_count > 0 {
        let target = if pinyin_dict.is_group_mode {
            pinyin_dict.groups.get_mut(0).map(|g| &mut g.dict)
        } else {
            Some(&mut pinyin_dict.words)
        };
        if let Some(list) = target {
            for w in to_add {
                let target_len = w.word.chars().count();
                let target_code = w.code.to_lowercase();
                let pos = list.partition_point(|cur| {
                    let cur_len = cur.word.chars().count();
                    if cur_len != target_len {
                        cur_len < target_len
                    } else {
                        cur.code.to_lowercase() <= target_code
                    }
                });
                list.insert(pos, w);
            }
        }
        pinyin_dict.invalidate_indexes();
    }

    PinyinAddReport {
        added_count,
        skipped,
        failed,
    }
}
