use ahash::{AHashMap, AHashSet};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

use regex::Regex;

use crate::analyze::same_code_suffix;
use crate::common_chars;
use crate::config::{AppConfig, FileNamePair};
use crate::dict::{Dict, GroupMeta, Word};
use crate::dict_map::DictMap;
use crate::diff::{DiffItem, DiffStore};

#[derive(Debug, Clone)]
pub enum ViewRef {
    Header {
        group_id: u64,
        group_index: i64,
        custom_title: Option<String>,
        count: usize,
        editable: bool,
    },
    Word {
        group_index: i64,
        index_in_group: usize,
        word_id: u64,
        orig_group: Option<usize>,
        orig_index: usize,
        indicator_override: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "rowType", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ViewRowDto {
    Header {
        uid: String,
        group_id: u64,
        group_index: i64,
        group_name: String,
        count: usize,
        editable: bool,
    },
    Word {
        uid: String,
        id: u64,
        group_index: i64,
        index_in_group: usize,
        code: String,
        word: String,
        priority: String,
        note: String,
        indicator: String,
        selected: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMeta {
    pub loaded: bool,
    pub file_name: String,
    pub file_path: String,
    pub is_group_mode: bool,
    pub total_count: usize,
    pub view_word_count: usize,
    pub view_row_count: usize,
    pub selected_count: usize,
    pub single_selected_id: Option<u64>,
    pub active_group_index: i64,
    pub groups: Vec<GroupMeta>,
    pub header_row_indices: Vec<usize>,
    pub revision: u64,
}

#[derive(Debug, Default)]
pub struct DictSession {
    pub dict: Option<Dict>,
    pub view: Vec<ViewRef>,
    pub view_word_count: usize,
    pub selection: AHashSet<u64>,
    pub active_group_index: i64,
    pub revision: u64,
    pub last_view_mode: ViewMode,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub enum ViewMode {
    #[default]
    All,
    Search {
        code: String,
        word: String,
        method: String,
        regex: bool,
    },
    Length(usize),
    Repetition {
        filter_single: bool,
        with_all: bool,
    },
    SameCodeWithSingle,
    ErrorPhrase,
    ErrorSingle,
    /// 可拆分词条分析（由两段已有词条组成）
    CompoundSplit,
}

/// 正则开启且模式非空时编译；空模式表示该字段不限制。
fn compile_search_regex(pattern: &str, use_regex: bool) -> Result<Option<Regex>, String> {
    if !use_regex || pattern.is_empty() {
        return Ok(None);
    }
    Regex::new(pattern)
        .map(Some)
        .map_err(|e| format!("正则无效: {e}"))
}

/// 空关键字视为匹配；开启正则时用已编译模式，否则按包含匹配。
fn search_field_hit(text: &str, pattern: &str, re: Option<&Regex>) -> bool {
    if pattern.is_empty() {
        return true;
    }
    if let Some(re) = re {
        re.is_match(text)
    } else {
        text.contains(pattern)
    }
}

impl DictSession {
    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// 当前视图中的词条 id，顺序与列表一致。
    pub fn view_word_ids(&self) -> Vec<u64> {
        self.view
            .iter()
            .filter_map(|r| match r {
                ViewRef::Word { word_id, .. } => Some(*word_id),
                _ => None,
            })
            .collect()
    }

    /// 替换目标：全部为当前列表；选中为已勾选词条（列表内按显示顺序，其余按 id）。
    pub fn replace_target_ids(&self, selected_only: bool) -> Vec<u64> {
        if !selected_only {
            return self.view_word_ids();
        }
        let mut ids = Vec::new();
        let mut seen = AHashSet::new();
        for id in self.view_word_ids() {
            if self.selection.contains(&id) {
                ids.push(id);
                seen.insert(id);
            }
        }
        let mut rest: Vec<u64> = self
            .selection
            .iter()
            .copied()
            .filter(|id| !seen.contains(id))
            .collect();
        rest.sort_unstable();
        ids.extend(rest);
        ids
    }

    pub fn set_dict(&mut self, dict: Dict, active_group_index: i64) {
        let clamped = if dict.is_group_mode && active_group_index >= 0 {
            if dict.groups.is_empty() {
                -1
            } else {
                active_group_index.min((dict.groups.len() - 1) as i64)
            }
        } else {
            -1
        };
        self.dict = Some(dict);
        self.active_group_index = clamped;
        self.selection.clear();
        self.last_view_mode = ViewMode::All;
        self.rebuild_all_view();
        self.bump();
    }

    pub fn rebuild_all_view(&mut self) {
        self.view.clear();
        self.view_word_count = 0;
        let Some(dict) = self.dict.as_ref() else { return };
        if dict.is_group_mode {
            if self.active_group_index == -1 {
                for (gi, g) in dict.groups.iter().enumerate() {
                    self.view.push(ViewRef::Header {
                        group_id: g.id,
                        group_index: gi as i64,
                        custom_title: None,
                        count: g.dict.len(),
                        editable: true,
                    });
                    for (wi, w) in g.dict.iter().enumerate() {
                        self.view.push(ViewRef::Word {
                            group_index: gi as i64,
                            index_in_group: wi,
                            word_id: w.id,
                            orig_group: Some(gi),
                            orig_index: wi,
                            indicator_override: None,
                        });
                        self.view_word_count += 1;
                    }
                }
            } else {
                let gi = (self.active_group_index as usize).min(dict.groups.len().saturating_sub(1));
                if let Some(g) = dict.groups.get(gi) {
                    self.active_group_index = gi as i64;
                    self.view.push(ViewRef::Header {
                        group_id: g.id,
                        group_index: gi as i64,
                        custom_title: None,
                        count: g.dict.len(),
                        editable: true,
                    });
                    for (wi, w) in g.dict.iter().enumerate() {
                        self.view.push(ViewRef::Word {
                            group_index: gi as i64,
                            index_in_group: wi,
                            word_id: w.id,
                            orig_group: Some(gi),
                            orig_index: wi,
                            indicator_override: None,
                        });
                        self.view_word_count += 1;
                    }
                }
            }
        } else {
            self.view.reserve(dict.words.len());
            for (wi, w) in dict.words.iter().enumerate() {
                self.view.push(ViewRef::Word {
                    group_index: -1,
                    index_in_group: wi,
                    word_id: w.id,
                    orig_group: None,
                    orig_index: wi,
                    indicator_override: None,
                });
            }
            self.view_word_count = dict.words.len();
        }
    }

    pub fn apply_search(
        &mut self,
        code: &str,
        word: &str,
        method: &str,
        use_regex: bool,
    ) -> Result<(), String> {
        // 正则先编译，失败时不改当前列表
        let code_re = compile_search_regex(code, use_regex)?;
        let word_re = compile_search_regex(word, use_regex)?;
        self.selection.clear();
        self.active_group_index = -1;
        if code.is_empty() && word.is_empty() {
            self.last_view_mode = ViewMode::All;
            self.rebuild_all_view();
            self.bump();
            return Ok(());
        }
        self.last_view_mode = ViewMode::Search {
            code: code.to_string(),
            word: word.to_string(),
            method: method.to_string(),
            regex: use_regex,
        };
        self.view.clear();
        self.view_word_count = 0;
        let Some(dict) = self.dict.as_ref() else {
            return Ok(());
        };

        let matches = |w: &Word| -> bool {
            let code_hit = search_field_hit(&w.code, code, code_re.as_ref());
            let word_hit = search_field_hit(&w.word, word, word_re.as_ref());
            match method {
                "code" => code_hit,
                "phrase" => word_hit,
                "both" => code_hit && word_hit,
                _ => code_hit || word_hit,
            }
        };

        if dict.is_group_mode {
            for (gi, g) in dict.groups.iter().enumerate() {
                let mut group_hits = Vec::new();
                for (wi, w) in g.dict.iter().enumerate() {
                    if matches(w) {
                        group_hits.push((wi, w.id));
                    }
                }
                if !group_hits.is_empty() {
                    self.view.push(ViewRef::Header {
                        group_id: g.id,
                        group_index: gi as i64,
                        custom_title: None,
                        count: group_hits.len(),
                        editable: true,
                    });
                    for (idx, (wi, wid)) in group_hits.into_iter().enumerate() {
                        self.view.push(ViewRef::Word {
                            group_index: gi as i64,
                            index_in_group: idx,
                            word_id: wid,
                            orig_group: Some(gi),
                            orig_index: wi,
                            indicator_override: None,
                        });
                        self.view_word_count += 1;
                    }
                }
            }
        } else {
            for (wi, w) in dict.words.iter().enumerate() {
                if matches(w) {
                    let idx = self.view_word_count;
                    self.view.push(ViewRef::Word {
                        group_index: -1,
                        index_in_group: idx,
                        word_id: w.id,
                        orig_group: None,
                        orig_index: wi,
                        indicator_override: None,
                    });
                    self.view_word_count += 1;
                }
            }
        }
        self.bump();
        Ok(())
    }

    pub fn apply_length_filter(&mut self, length: usize) {
        self.selection.clear();
        if length == 0 {
            self.last_view_mode = ViewMode::All;
            self.rebuild_all_view();
            self.bump();
            return;
        }
        self.last_view_mode = ViewMode::Length(length);
        self.view.clear();
        self.view_word_count = 0;
        let Some(dict) = self.dict.as_ref() else { return };
        if !dict.is_group_mode {
            for (wi, w) in dict.words.iter().enumerate() {
                let clen = w.word.chars().count();
                let ok = if length <= 4 { clen == length } else { clen > 4 };
                if ok {
                    let idx = self.view_word_count;
                    self.view.push(ViewRef::Word {
                        group_index: -1,
                        index_in_group: idx,
                        word_id: w.id,
                        orig_group: None,
                        orig_index: wi,
                        indicator_override: None,
                    });
                    self.view_word_count += 1;
                }
            }
        }
        self.bump();
    }

    pub fn apply_repetition(&mut self, filter_single: bool, with_all: bool) {
        self.selection.clear();
        self.active_group_index = -1;
        self.last_view_mode = ViewMode::Repetition {
            filter_single,
            with_all,
        };
        self.view.clear();
        self.view_word_count = 0;
        let Some(dict) = self.dict.as_ref() else { return };

        // word -> (orig_group, orig_index, word_id, indicator)
        let mut word_map: AHashMap<&str, (Option<usize>, usize, u64, String)> =
            AHashMap::with_capacity(dict.count());
        let mut added_origin: AHashSet<u64> = AHashSet::new();
        let mut hits: Vec<(Option<usize>, usize, u64, String)> = Vec::new();

        if dict.is_group_mode {
            for (gi, g) in dict.groups.iter().enumerate() {
                for (wi, w) in g.dict.iter().enumerate() {
                    if let Some(first) = word_map.get(w.word.as_str()).cloned() {
                        let clen = w.word.chars().count();
                        let ok = if filter_single { clen == 1 } else { clen > 1 };
                        if ok {
                            hits.push((Some(gi), wi, w.id, g.group_name.clone()));
                            if with_all && added_origin.insert(first.2) {
                                hits.push(first);
                            }
                        }
                    } else {
                        word_map.insert(w.word.as_str(), (Some(gi), wi, w.id, g.group_name.clone()));
                    }
                }
            }
        } else {
            for (wi, w) in dict.words.iter().enumerate() {
                if let Some(first) = word_map.get(w.word.as_str()).cloned() {
                    let clen = w.word.chars().count();
                    let ok = if filter_single { clen == 1 } else { clen > 1 };
                    if ok {
                        hits.push((None, wi, w.id, String::new()));
                        if with_all && added_origin.insert(first.2) {
                            hits.push(first);
                        }
                    }
                } else {
                    word_map.insert(w.word.as_str(), (None, wi, w.id, String::new()));
                }
            }
        }

        let get_w = |og: Option<usize>, oi: usize| -> &Word {
            match og {
                Some(gi) => &dict.groups[gi].dict[oi],
                None => &dict.words[oi],
            }
        };
        hits.sort_by(|a, b| {
            let wa = get_w(a.0, a.1);
            let wb = get_w(b.0, b.1);
            wa.word
                .cmp(&wb.word)
                .then_with(|| wa.code.cmp(&wb.code))
                .then_with(|| wa.id.cmp(&wb.id))
                .then_with(|| wa.priority.cmp(&wb.priority))
                .then_with(|| wa.note.cmp(&wb.note))
        });
        hits.dedup_by_key(|h| h.2);

        if dict.is_group_mode {
            self.view.push(ViewRef::Header {
                group_id: 999_999,
                group_index: 0,
                custom_title: Some("重复的词条".to_string()),
                count: hits.len(),
                editable: false,
            });
            for (idx, (og, oi, wid, ind)) in hits.into_iter().enumerate() {
                self.view.push(ViewRef::Word {
                    group_index: 0,
                    index_in_group: idx,
                    word_id: wid,
                    orig_group: og,
                    orig_index: oi,
                    indicator_override: Some(ind),
                });
                self.view_word_count += 1;
            }
        } else {
            for (idx, (og, oi, wid, _)) in hits.into_iter().enumerate() {
                self.view.push(ViewRef::Word {
                    group_index: -1,
                    index_in_group: idx,
                    word_id: wid,
                    orig_group: og,
                    orig_index: oi,
                    indicator_override: None,
                });
                self.view_word_count += 1;
            }
        }
        self.bump();
    }

    pub fn apply_same_code_with_single(&mut self, mode: &str) {
        self.apply_same_code_filtered_opts(mode, None, false);
    }

    pub fn apply_same_code_filtered(&mut self, mode: &str, common_tier: Option<&str>) {
        self.apply_same_code_filtered_opts(mode, common_tier, false);
    }

    pub fn apply_same_code_filtered_opts(
        &mut self,
        mode: &str,
        common_tier: Option<&str>,
        only_without_shorter: bool,
    ) {
        self.selection.clear();
        self.active_group_index = -1;
        self.last_view_mode = ViewMode::SameCodeWithSingle;
        self.view.clear();
        self.view_word_count = 0;
        let Some(dict) = self.dict.as_ref() else { return };

        let common_ranks = common_tier
            .filter(|t| !t.is_empty())
            .map(common_chars::rank_map);
        let use_common = common_ranks.is_some();

        let by_weight = dict.header.contains("sort: by_weight");
        let is_phrase_first = mode == "phraseFirst";
        struct Entry {
            orig_group: Option<usize>,
            orig_index: usize,
            word_id: u64,
            single_char: Option<char>,
            common_rank: Option<usize>,
            prio: i64,
            seq: usize,
        }

        let make_entry = |w: &Word, orig_group: Option<usize>, orig_index: usize, seq: usize| {
            let mut chars = w.word.chars();
            let first = chars.next();
            let single_char = if first.is_some() && chars.next().is_none() {
                first
            } else {
                None
            };
            let common_rank = single_char.and_then(|c| {
                common_ranks
                    .as_ref()
                    .and_then(|map| map.get(&c).copied())
            });
            Entry {
                orig_group,
                orig_index,
                word_id: w.id,
                single_char,
                common_rank,
                prio: w.priority.trim().parse::<i64>().unwrap_or(0),
                seq,
            }
        };

        let mut groups: AHashMap<&str, Vec<Entry>> = AHashMap::new();
        let mut seq = 0usize;
        if dict.is_group_mode {
            for (gi, g) in dict.groups.iter().enumerate() {
                for (wi, w) in g.dict.iter().enumerate() {
                    if !w.code.is_empty() {
                        groups
                            .entry(w.code.as_str())
                            .or_default()
                            .push(make_entry(w, Some(gi), wi, seq));
                    }
                    seq += 1;
                }
            }
        } else {
            for (wi, w) in dict.words.iter().enumerate() {
                if !w.code.is_empty() {
                    groups
                        .entry(w.code.as_str())
                        .or_default()
                        .push(make_entry(w, None, wi, seq));
                }
                seq += 1;
            }
        }

        // 在「词在前」模式下，记录每个单字已满足「单字在词条前（或无词条）」的最短编码
        let mut best_single_first: AHashMap<char, (&str, usize)> = AHashMap::new();
        struct MatchedGroup<'a> {
            min_rank: usize,
            code: &'a str,
            list: Vec<Entry>,
            first_phrase_pos: usize,
            last_target_pos: usize,
        }
        let mut matched_groups: Vec<MatchedGroup<'_>> = Vec::new();
        for (code, mut list) in groups {
            if list.len() < 2 {
                if is_phrase_first {
                    if let Some(ch) = list.first().and_then(|e| e.single_char) {
                        let cand = (code.len(), 0usize, code);
                        let replace = best_single_first
                            .get(&ch)
                            .map(|&(bc, bp)| cand < (bc.len(), bp, bc))
                            .unwrap_or(true);
                        if replace {
                            best_single_first.insert(ch, (code, 0));
                        }
                    }
                }
                continue;
            }
            if by_weight {
                list.sort_by(|a, b| b.prio.cmp(&a.prio).then_with(|| a.seq.cmp(&b.seq)));
            }
            let first_phrase = list.iter().position(|e| e.single_char.is_none());
            if is_phrase_first {
                let limit = first_phrase.unwrap_or(list.len());
                for (pos, e) in list.iter().enumerate().take(limit) {
                    if let Some(ch) = e.single_char {
                        let cand = (code.len(), pos, code);
                        let replace = best_single_first
                            .get(&ch)
                            .map(|&(bc, bp)| cand < (bc.len(), bp, bc))
                            .unwrap_or(true);
                        if replace {
                            best_single_first.insert(ch, (code, pos));
                        }
                    }
                }
            }
            let is_target_single = |e: &Entry| {
                if use_common {
                    e.common_rank.is_some()
                } else {
                    e.single_char.is_some()
                }
            };
            let first_target = list.iter().position(is_target_single);
            let last_target = list.iter().rposition(is_target_single);

            let keep = match mode {
                "any" => !use_common || (first_target.is_some() && first_phrase.is_some()),
                "singleFirst" => match (first_phrase, last_target) {
                    (Some(fp), Some(lt)) => lt < fp,
                    _ => false,
                },
                "phraseFirst" => match (first_phrase, last_target) {
                    (Some(fp), Some(lt)) => fp < lt,
                    _ => false,
                },
                _ => first_target.is_some() && first_phrase.is_some(),
            };
            if keep {
                let min_rank = if use_common {
                    list.iter()
                        .filter_map(|e| e.common_rank)
                        .min()
                        .unwrap_or(usize::MAX)
                } else {
                    0
                };
                matched_groups.push(MatchedGroup {
                    min_rank,
                    code,
                    list,
                    first_phrase_pos: first_phrase.unwrap_or(usize::MAX),
                    last_target_pos: last_target.unwrap_or(0),
                });
            }
        }

        if is_phrase_first && only_without_shorter {
            matched_groups.retain(|g| {
                g.list.iter().enumerate().any(|(pos, e)| {
                    if pos <= g.first_phrase_pos {
                        return false;
                    }
                    let Some(ch) = e.single_char else {
                        return false;
                    };
                    if use_common && e.common_rank.is_none() {
                        return false;
                    }
                    !best_single_first
                        .get(&ch)
                        .is_some_and(|&(bc, _)| bc.len() < g.code.len())
                })
            });
        }

        if use_common {
            matched_groups.sort_unstable_by(|a, b| a.min_rank.cmp(&b.min_rank).then_with(|| a.code.cmp(b.code)));
        } else {
            matched_groups.sort_unstable_by(|a, b| a.code.cmp(b.code));
        }

        let mut idx = 0usize;
        for g in matched_groups {
            for (pos, e) in g.list.into_iter().enumerate() {
                let is_single = e.single_char.is_some();
                let mut indicator = if use_common {
                    if let Some(rank) = e.common_rank {
                        format!("#{} 常{}", pos + 1, rank)
                    } else if is_single {
                        format!("#{} 单", pos + 1)
                    } else if pos < g.last_target_pos {
                        format!("#{} 词↑", pos + 1)
                    } else {
                        format!("#{} 词", pos + 1)
                    }
                } else {
                    match mode {
                        "any" => format!("#{}", pos + 1),
                        "phraseFirst" if !is_single && pos < g.last_target_pos => {
                            format!("#{} 词↑", pos + 1)
                        }
                        _ => {
                            if is_single {
                                format!("#{} 单", pos + 1)
                            } else {
                                format!("#{} 词", pos + 1)
                            }
                        }
                    }
                };
                if is_phrase_first && pos > g.first_phrase_pos {
                    if let Some(ch) = e.single_char {
                        match best_single_first
                            .get(&ch)
                            .filter(|&&(bc, _)| bc.len() < g.code.len())
                        {
                            Some(&(bc, _)) => indicator.push_str(&format!(" · 已有 {bc} 在前")),
                            None => indicator.push_str(" · 无更短前置"),
                        }
                    }
                }
                self.view.push(ViewRef::Word {
                    group_index: e.orig_group.map(|g| g as i64).unwrap_or(-1),
                    index_in_group: idx,
                    word_id: e.word_id,
                    orig_group: e.orig_group,
                    orig_index: e.orig_index,
                    indicator_override: Some(indicator),
                });
                idx += 1;
                self.view_word_count += 1;
            }
        }
        self.bump();
    }

    pub fn apply_error_words(&mut self, dict_map: &DictMap, single: bool) {
        self.selection.clear();
        self.active_group_index = -1;
        self.last_view_mode = if single {
            ViewMode::ErrorSingle
        } else {
            ViewMode::ErrorPhrase
        };
        self.view.clear();
        self.view_word_count = 0;
        let Some(dict) = self.dict.as_ref() else { return };

        let mut hits: Vec<(Option<usize>, usize, u64, String)> = Vec::new();
        let check = |w: &Word| -> bool {
            let clen = w.word.chars().count();
            if single {
                if clen == 1 {
                    let key = format!("{}-{}", w.word, w.code.len());
                    return dict_map.decode_word_single(&key) != Some(w.code.as_str());
                }
                false
            } else {
                if clen > 1 && !w.word.chars().any(|c| c.is_ascii_alphanumeric()) {
                    return w.code != dict_map.decode_word(&w.word);
                }
                false
            }
        };

        if dict.is_group_mode {
            for (gi, g) in dict.groups.iter().enumerate() {
                for (wi, w) in g.dict.iter().enumerate() {
                    if check(w) {
                        hits.push((Some(gi), wi, w.id, g.group_name.clone()));
                    }
                }
            }
            self.view.push(ViewRef::Header {
                group_id: 888_888,
                group_index: 0,
                custom_title: Some("编码可能错误的词条".to_string()),
                count: hits.len(),
                editable: false,
            });
            for (idx, (og, oi, wid, ind)) in hits.into_iter().enumerate() {
                self.view.push(ViewRef::Word {
                    group_index: 0,
                    index_in_group: idx,
                    word_id: wid,
                    orig_group: og,
                    orig_index: oi,
                    indicator_override: Some(ind),
                });
                self.view_word_count += 1;
            }
        } else {
            for (wi, w) in dict.words.iter().enumerate() {
                if check(w) {
                    hits.push((None, wi, w.id, String::new()));
                }
            }
            for (idx, (og, oi, wid, _)) in hits.into_iter().enumerate() {
                self.view.push(ViewRef::Word {
                    group_index: -1,
                    index_in_group: idx,
                    word_id: wid,
                    orig_group: og,
                    orig_index: oi,
                    indicator_override: None,
                });
                self.view_word_count += 1;
            }
        }
        self.bump();
    }

    /// 按可拆分分析结果过滤当前码表；`indicators` 键为词面，值为指示文案。
    /// `min_score`：0=全部, 1=至少单侧首位, 2=双侧首位。
    /// `exclude_groups`：这些分组名不列入结果。
    /// `title_kind`：列表分组标题前缀（如「两词」「词+字」「可拆分」）。
    /// `code_candidates`：语料中各编码的候选词面，用于标注本词是否重码及重码是什么。
    /// `same_code_mode`：`any` 不限，`has` 仅有重码，`none` 仅无重码。
    pub fn apply_compound_split(
        &mut self,
        indicators: &AHashMap<String, String>,
        min_score: u8,
        scores: &AHashMap<String, u8>,
        exclude_groups: &AHashSet<String>,
        title_kind: &str,
        code_candidates: &AHashMap<String, Vec<String>>,
        same_code_mode: &str,
    ) {
        self.selection.clear();
        self.active_group_index = -1;
        self.last_view_mode = ViewMode::CompoundSplit;
        self.view.clear();
        self.view_word_count = 0;
        let Some(dict) = self.dict.as_ref() else { return };

        let mut hits: Vec<(Option<usize>, usize, u64, String)> = Vec::new();
        let push_if = |w: &Word, og: Option<usize>, oi: usize, default_ind: &str, hits: &mut Vec<_>| {
            let Some(score) = scores.get(w.word.as_str()).copied() else {
                return;
            };
            if score < min_score {
                return;
            }
            // 用当前行自己的编码判断是否重码，避免同词面不同码时筛错
            let (_, _, others) = crate::analyze::same_code_info(code_candidates, &w.code, &w.word);
            let has_same = !others.is_empty();
            if same_code_mode == "has" && !has_same {
                return;
            }
            if same_code_mode == "none" && has_same {
                return;
            }
            let base = indicators
                .get(w.word.as_str())
                .cloned()
                .unwrap_or_else(|| default_ind.to_string());
            let ind = format!(
                "{base}{}",
                same_code_suffix(code_candidates, &w.code, &w.word)
            );
            hits.push((og, oi, w.id, ind));
        };

        if dict.is_group_mode {
            for (gi, g) in dict.groups.iter().enumerate() {
                if exclude_groups.contains(&g.group_name) {
                    continue;
                }
                for (wi, w) in g.dict.iter().enumerate() {
                    push_if(w, Some(gi), wi, &g.group_name, &mut hits);
                }
            }
            let mut title = match min_score {
                2 => format!("{title_kind} · 双首位"),
                1 => format!("{title_kind} · 含首位"),
                _ => title_kind.to_string(),
            };
            match same_code_mode {
                "has" => title.push_str(" · 有重码"),
                "none" => title.push_str(" · 无重码"),
                _ => {}
            }
            self.view.push(ViewRef::Header {
                group_id: 777_777,
                group_index: 0,
                custom_title: Some(title),
                count: hits.len(),
                editable: false,
            });
            for (idx, (og, oi, wid, ind)) in hits.into_iter().enumerate() {
                self.view.push(ViewRef::Word {
                    group_index: 0,
                    index_in_group: idx,
                    word_id: wid,
                    orig_group: og,
                    orig_index: oi,
                    indicator_override: Some(ind),
                });
                self.view_word_count += 1;
            }
        } else {
            for (wi, w) in dict.words.iter().enumerate() {
                push_if(w, None, wi, "", &mut hits);
            }
            for (idx, (og, oi, wid, ind)) in hits.into_iter().enumerate() {
                self.view.push(ViewRef::Word {
                    group_index: -1,
                    index_in_group: idx,
                    word_id: wid,
                    orig_group: og,
                    orig_index: oi,
                    indicator_override: Some(ind),
                });
                self.view_word_count += 1;
            }
        }
        self.bump();
    }

    pub fn move_word(&mut self, word_id: u64, direction: &str, switch_priority: bool) -> String {
        let Some(dict) = self.dict.as_mut() else {
            return "未载入词库".to_string();
        };
        let Some(pos) = self.view.iter().position(|r| matches!(r, ViewRef::Word { word_id: id, .. } if *id == word_id)) else {
            return String::new();
        };
        let target_pos = match direction {
            "up" => {
                if pos == 0 {
                    return "已到顶".to_string();
                }
                pos - 1
            }
            "down" => {
                if pos + 1 >= self.view.len() {
                    return "已到底".to_string();
                }
                pos + 1
            }
            _ => return String::new(),
        };

        let (a_og, a_oi) = match &self.view[pos] {
            ViewRef::Word { orig_group, orig_index, .. } => (*orig_group, *orig_index),
            _ => return String::new(),
        };
        let (b_og, b_oi) = match &self.view[target_pos] {
            ViewRef::Word { orig_group, orig_index, .. } => (*orig_group, *orig_index),
            ViewRef::Header { .. } => {
                return if direction == "up" { "已到顶" } else { "已到底" }.to_string();
            }
        };

        if a_og != b_og {
            return if direction == "up" { "已到顶" } else { "已到底" }.to_string();
        }

        match a_og {
            Some(gi) => {
                dict.groups[gi].dict.swap(a_oi, b_oi);
                if switch_priority {
                    let pa = dict.groups[gi].dict[a_oi].priority.clone();
                    let pb = dict.groups[gi].dict[b_oi].priority.clone();
                    dict.groups[gi].dict[a_oi].priority = pb;
                    dict.groups[gi].dict[b_oi].priority = pa;
                }
            }
            None => {
                dict.words.swap(a_oi, b_oi);
                if switch_priority {
                    let pa = dict.words[a_oi].priority.clone();
                    let pb = dict.words[b_oi].priority.clone();
                    dict.words[a_oi].priority = pb;
                    dict.words[b_oi].priority = pa;
                }
            }
        }

        // Update word_id in both ViewRef entries since the underlying Word structs swapped slots
        let new_a_id = match a_og {
            Some(gi) => dict.groups[gi].dict[a_oi].id,
            None => dict.words[a_oi].id,
        };
        let new_b_id = match b_og {
            Some(gi) => dict.groups[gi].dict[b_oi].id,
            None => dict.words[b_oi].id,
        };
        if let ViewRef::Word { word_id: ref mut id, .. } = self.view[pos] {
            *id = new_a_id;
        }
        if let ViewRef::Word { word_id: ref mut id, .. } = self.view[target_pos] {
            *id = new_b_id;
        }
        dict.invalidate_indexes();
        self.bump();
        String::new()
    }

    pub fn select_all(&mut self) {
        self.selection.clear();
        for r in &self.view {
            if let ViewRef::Word { word_id, .. } = r {
                self.selection.insert(*word_id);
            }
        }
        self.bump();
    }

    /// 反选当前列表：已选的取消，未选的勾上。不在当前列表里的选中项保持不变。
    pub fn select_invert(&mut self) {
        for r in &self.view {
            if let ViewRef::Word { word_id, .. } = r {
                if !self.selection.remove(word_id) {
                    self.selection.insert(*word_id);
                }
            }
        }
        self.bump();
    }

    pub fn select_group(&mut self, group_index: i64) {
        self.selection.clear();
        let Some(dict) = self.dict.as_ref() else {
            self.bump();
            return;
        };
        if dict.is_group_mode {
            if let Some(g) = dict.groups.get(group_index as usize) {
                for w in &g.dict {
                    self.selection.insert(w.id);
                }
            }
        }
        self.bump();
    }

    pub fn select_range(&mut self, from_row: usize, to_row: usize) {
        let (a, b) = if from_row <= to_row {
            (from_row, to_row)
        } else {
            (to_row, from_row)
        };
        let end = b.min(self.view.len().saturating_sub(1));
        for i in a..=end {
            if let ViewRef::Word { word_id, .. } = &self.view[i] {
                self.selection.insert(*word_id);
            }
        }
        self.bump();
    }

    pub fn get_slice(&self, offset: usize, limit: usize) -> Vec<ViewRowDto> {
        let Some(dict) = self.dict.as_ref() else {
            return Vec::new();
        };
        let start = offset.min(self.view.len());
        let end = (start + limit).min(self.view.len());
        let mut out = Vec::with_capacity(end - start);
        for r in &self.view[start..end] {
            match r {
                ViewRef::Header {
                    group_id,
                    group_index,
                    custom_title,
                    count,
                    editable,
                } => {
                    let group_name = custom_title.clone().unwrap_or_else(|| {
                        dict.groups
                            .get(*group_index as usize)
                            .map(|g| g.group_name.clone())
                            .unwrap_or_default()
                    });
                    out.push(ViewRowDto::Header {
                        uid: format!("h-{group_id}-{group_index}"),
                        group_id: *group_id,
                        group_index: *group_index,
                        group_name,
                        count: *count,
                        editable: *editable,
                    });
                }
                ViewRef::Word {
                    group_index,
                    index_in_group,
                    word_id,
                    orig_group,
                    orig_index,
                    indicator_override,
                } => {
                    let w = match orig_group {
                        Some(gi) => dict.groups.get(*gi).and_then(|g| g.dict.get(*orig_index)),
                        None => dict.words.get(*orig_index),
                    };
                    if let Some(w) = w {
                        out.push(ViewRowDto::Word {
                            uid: format!("w-{word_id}"),
                            id: w.id,
                            group_index: *group_index,
                            index_in_group: *index_in_group,
                            code: w.code.clone(),
                            word: w.word.clone(),
                            priority: w.priority.clone(),
                            note: w.note.clone(),
                            indicator: indicator_override
                                .clone()
                                .unwrap_or_else(|| w.indicator.clone()),
                            selected: self.selection.contains(&w.id),
                        });
                    }
                }
            }
        }
        out
    }

    pub fn meta(&self) -> SessionMeta {
        match self.dict.as_ref() {
            None => SessionMeta {
                loaded: false,
                file_name: String::new(),
                file_path: String::new(),
                is_group_mode: false,
                total_count: 0,
                view_word_count: 0,
                view_row_count: 0,
                selected_count: 0,
                single_selected_id: None,
                active_group_index: -1,
                groups: Vec::new(),
                header_row_indices: Vec::new(),
                revision: self.revision,
            },
            Some(d) => SessionMeta {
                loaded: true,
                file_name: d.file_name.clone(),
                file_path: d.file_path.clone(),
                is_group_mode: d.is_group_mode,
                total_count: d.count(),
                view_word_count: self.view_word_count,
                view_row_count: self.view.len(),
                selected_count: self.selection.len(),
                single_selected_id: if self.selection.len() == 1 {
                    self.selection.iter().next().copied()
                } else {
                    None
                },
                active_group_index: self.active_group_index,
                groups: if d.is_group_mode {
                    d.group_metas()
                } else {
                    Vec::new()
                },
                header_row_indices: if d.is_group_mode && self.view.len() > self.view_word_count {
                    self.view
                        .iter()
                        .enumerate()
                        .filter_map(|(i, r)| matches!(r, ViewRef::Header { .. }).then_some(i))
                        .collect()
                } else {
                    Vec::new()
                },
                revision: self.revision,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareRowDto {
    pub uid: String,
    pub kind: String, // "onlyLeft" | "onlyRight" | "changed"
    pub key: String,  // "word\tcode"
    pub left: Option<DiffItem>,
    pub right: Option<DiffItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MainCompareMeta {
    pub active: bool,
    pub left_name: String,
    pub left_path: String,
    pub right_name: String,
    pub right_path: String,
    pub right_is_yaml: bool,
    pub right_format: String,
    pub right_separator: String,
    pub skipped_header_lines: usize,
    pub left_count: usize,
    pub right_count: usize,
    pub same_count: usize,
    pub only_left_count: usize,
    pub only_right_count: usize,
    pub changed_count: usize,
    pub total_diff_count: usize,
    pub filtered_count: usize,
    pub filter: String, // "all" | "onlyLeft" | "onlyRight" | "changed"
    pub query: String,
    pub left_dirty: bool,
    pub right_dirty: bool,
    pub elapsed_ms: u128,
    pub revision: u64,
}

#[derive(Debug)]
pub struct MainCompareState {
    pub right_dict: Dict,
    pub right_is_yaml: bool,
    pub right_format: String,
    pub right_separator: String,
    pub right_prefix: String,
    pub right_suffix: String,
    pub skipped_header_lines: usize,
    pub diff: DiffStore,
    pub filter: String,
    pub query: String,
    /// 当 query 非空或 filter == "all"（交错排序）时构建；tag: 0 = changed, 1 = only_local, 2 = only_remote
    pub filtered: Option<Vec<(u8, usize)>>,
    pub left_dirty: bool,
    pub left_ever_modified: bool,
    pub right_dirty: bool,
    pub revision: u64,
}

fn diff_item_matches(item: &DiffItem, q: &str) -> bool {
    item.word.to_lowercase().contains(q)
        || item.code.to_lowercase().contains(q)
        || item.note.to_lowercase().contains(q)
        || item.group_name.to_lowercase().contains(q)
}

impl MainCompareState {
    pub fn new(
        right_dict: Dict,
        right_is_yaml: bool,
        right_format: String,
        right_separator: String,
        right_prefix: String,
        right_suffix: String,
        skipped_header_lines: usize,
        diff: DiffStore,
    ) -> Self {
        let mut s = Self {
            right_dict,
            right_is_yaml,
            right_format,
            right_separator,
            right_prefix,
            right_suffix,
            skipped_header_lines,
            diff,
            filter: "all".to_string(),
            query: String::new(),
            filtered: None,
            left_dirty: false,
            left_ever_modified: false,
            right_dirty: false,
            revision: 1,
        };
        s.rebuild_filtered();
        s
    }

    pub fn rebuild_filtered(&mut self) {
        let q = self.query.trim().to_lowercase();
        let is_all = self.filter == "all";
        if q.is_empty() && !is_all {
            self.filtered = None;
            return;
        }
        let has_q = !q.is_empty();
        let mut out = Vec::new();
        let include_changed = is_all || self.filter == "changed";
        let include_left = is_all || self.filter == "onlyLeft";
        let include_right = is_all || self.filter == "onlyRight";
        if include_changed {
            for (i, p) in self.diff.changed.iter().enumerate() {
                if !has_q || diff_item_matches(&p.local, &q) || diff_item_matches(&p.remote, &q) {
                    out.push((0, i));
                }
            }
        }
        if include_left {
            for (i, it) in self.diff.only_local.iter().enumerate() {
                if !has_q || diff_item_matches(it, &q) {
                    out.push((1, i));
                }
            }
        }
        if include_right {
            for (i, it) in self.diff.only_remote.iter().enumerate() {
                if !has_q || diff_item_matches(it, &q) {
                    out.push((2, i));
                }
            }
        }
        if is_all {
            // 全部差异按 (编码, 词条) 交错排序，使左右两侧同码/相近词条相间排列
            let diff = &self.diff;
            let key_of = |tag: u8, idx: usize| -> (&str, &str, u8) {
                match tag {
                    0 => {
                        let p = &diff.changed[idx];
                        (p.local.code.as_str(), p.local.word.as_str(), 0)
                    }
                    1 => {
                        let it = &diff.only_local[idx];
                        (it.code.as_str(), it.word.as_str(), 1)
                    }
                    _ => {
                        let it = &diff.only_remote[idx];
                        (it.code.as_str(), it.word.as_str(), 2)
                    }
                }
            };
            out.sort_unstable_by(|&(t1, i1), &(t2, i2)| key_of(t1, i1).cmp(&key_of(t2, i2)));
        }
        self.filtered = Some(out);
    }

    pub fn filtered_len(&self) -> usize {
        if let Some(f) = &self.filtered {
            return f.len();
        }
        match self.filter.as_str() {
            "changed" => self.diff.changed.len(),
            "onlyLeft" => self.diff.only_local.len(),
            "onlyRight" => self.diff.only_remote.len(),
            _ => self.diff.changed.len() + self.diff.only_local.len() + self.diff.only_remote.len(),
        }
    }

    fn row_from_ref(&self, tag: u8, idx: usize) -> Option<CompareRowDto> {
        match tag {
            0 => self.diff.changed.get(idx).map(|p| CompareRowDto {
                uid: format!("c-{}", p.local.key),
                kind: "changed".to_string(),
                key: p.local.key.clone(),
                left: Some(p.local.clone()),
                right: Some(p.remote.clone()),
            }),
            1 => self.diff.only_local.get(idx).map(|it| CompareRowDto {
                uid: format!("l-{}", it.key),
                kind: "onlyLeft".to_string(),
                key: it.key.clone(),
                left: Some(it.clone()),
                right: None,
            }),
            _ => self.diff.only_remote.get(idx).map(|it| CompareRowDto {
                uid: format!("r-{}", it.key),
                kind: "onlyRight".to_string(),
                key: it.key.clone(),
                left: None,
                right: Some(it.clone()),
            }),
        }
    }

    pub fn get_slice(&self, offset: usize, limit: usize) -> Vec<CompareRowDto> {
        let total = self.filtered_len();
        let start = offset.min(total);
        let end = (start + limit).min(total);
        let mut out = Vec::with_capacity(end - start);
        if let Some(f) = &self.filtered {
            for &(tag, idx) in &f[start..end] {
                if let Some(row) = self.row_from_ref(tag, idx) {
                    out.push(row);
                }
            }
            return out;
        }
        let c_len = self.diff.changed.len();
        let l_len = self.diff.only_local.len();
        for pos in start..end {
            let (tag, idx) = match self.filter.as_str() {
                "changed" => (0, pos),
                "onlyLeft" => (1, pos),
                "onlyRight" => (2, pos),
                _ => {
                    if pos < c_len {
                        (0, pos)
                    } else if pos < c_len + l_len {
                        (1, pos - c_len)
                    } else {
                        (2, pos - c_len - l_len)
                    }
                }
            };
            if let Some(row) = self.row_from_ref(tag, idx) {
                out.push(row);
            }
        }
        out
    }

    pub fn meta(&self, left: &Dict) -> MainCompareMeta {
        let total_diff_count =
            self.diff.changed.len() + self.diff.only_local.len() + self.diff.only_remote.len();
        MainCompareMeta {
            active: true,
            left_name: left.file_name.clone(),
            left_path: left.file_path.clone(),
            right_name: self.right_dict.file_name.clone(),
            right_path: self.right_dict.file_path.clone(),
            right_is_yaml: self.right_is_yaml,
            right_format: self.right_format.clone(),
            right_separator: self.right_separator.clone(),
            skipped_header_lines: self.skipped_header_lines,
            left_count: self.diff.local_count,
            right_count: self.diff.remote_count,
            same_count: self.diff.same_count,
            only_left_count: self.diff.only_local.len(),
            only_right_count: self.diff.only_remote.len(),
            changed_count: self.diff.changed.len(),
            total_diff_count,
            filtered_count: self.filtered_len(),
            filter: self.filter.clone(),
            query: self.query.clone(),
            left_dirty: self.left_dirty,
            right_dirty: self.right_dirty,
            elapsed_ms: self.diff.elapsed_ms,
            revision: self.revision,
        }
    }
}

pub struct InnerState {
    pub config: AppConfig,
    pub file_list: Vec<FileNamePair>,
    pub main_session: DictSession,
    pub tool_session: DictSession,
    pub dict_main: Option<Dict>,
    pub dict_map: DictMap,
    pub target_dict: Option<Dict>,
    pub pinyin_dict: Option<Dict>,
    pub sync_remote_dict: Option<Dict>,
    pub sync_diff: Option<DiffStore>,
    pub main_compare: Option<MainCompareState>,
    pub tool_diff: Option<DiffStore>,
    pub tool_compare_file: Option<String>,
    pub pending_sync_base_yaml: Option<String>,
}

pub struct AppState {
    pub inner: Arc<Mutex<InnerState>>,
    pub http: Client,
}

impl AppState {
    pub fn new(config: AppConfig, file_list: Vec<FileNamePair>, dict_map: DictMap) -> Self {
        let http = Client::builder()
            .user_agent("wubi-dict-editor-tauri/2.0")
            .build()
            .unwrap_or_default();
        Self {
            inner: Arc::new(Mutex::new(InnerState {
                config,
                file_list,
                main_session: DictSession::default(),
                tool_session: DictSession::default(),
                dict_main: None,
                dict_map,
                target_dict: None,
                pinyin_dict: None,
                sync_remote_dict: None,
                sync_diff: None,
                main_compare: None,
                tool_diff: None,
                tool_compare_file: None,
                pending_sync_base_yaml: None,
            })),
            http,
        }
    }

    pub fn session_mut<'a>(inner: &'a mut InnerState, session: &str) -> &'a mut DictSession {
        match session {
            "tool" => &mut inner.tool_session,
            _ => &mut inner.main_session,
        }
    }

    pub fn session_ref<'a>(inner: &'a InnerState, session: &str) -> &'a DictSession {
        match session {
            "tool" => &inner.tool_session,
            _ => &inner.main_session,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::Dict;

    #[test]
    fn select_invert_flips_current_view() {
        let dict = Dict::parse_yaml(
            "---\nname: t\n...\n中国\tkhlg\t10\n人民\twnaa\t20\n",
            "t.dict.yaml",
            "",
            false,
        )
        .unwrap();
        let id0 = dict.words[0].id;
        let id1 = dict.words[1].id;
        let mut s = DictSession::default();
        s.set_dict(dict, -1);
        s.selection.insert(id0);
        s.select_invert();
        assert!(!s.selection.contains(&id0));
        assert!(s.selection.contains(&id1));
        assert_eq!(s.selection.len(), 1);
    }

    #[test]
    fn regex_search_matches_code_and_word() {
        let dict = Dict::parse_yaml(
            "---\nname: t\n...\n中国\tkhlg\t10\n人民\twnaa\t20\n中华\tkdwx\t30\n",
            "t.dict.yaml",
            "",
            false,
        )
        .unwrap();
        let mut s = DictSession::default();
        s.set_dict(dict, -1);
        s.apply_search(r"^kh", "", "code", true).unwrap();
        assert_eq!(s.view_word_count, 1);
        s.apply_search("", r"^中.", "phrase", true).unwrap();
        assert_eq!(s.view_word_count, 2);
        let err = s.apply_search("(", "", "code", true).unwrap_err();
        assert!(err.contains("正则无效"));
        assert_eq!(s.view_word_count, 2);
    }
}
