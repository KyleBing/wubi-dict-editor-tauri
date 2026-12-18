use ahash::{AHashMap, AHashSet};
use serde::{Deserialize, Serialize};

use crate::dict::{Dict, Word, WordGroup};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffItem {
    pub key: String,
    pub word: String,
    pub code: String,
    pub priority: String,
    pub note: String,
    pub group_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffChangedPair {
    pub local: DiffItem,
    pub remote: DiffItem,
}

#[derive(Debug, Clone, Default)]
pub struct DiffStore {
    pub local_count: usize,
    pub remote_count: usize,
    pub same_count: usize,
    pub has_remote: bool,
    pub is_identical: bool,
    pub elapsed_ms: u128,
    pub only_local: Vec<DiffItem>,
    pub only_remote: Vec<DiffItem>,
    pub changed: Vec<DiffChangedPair>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffSummary {
    pub local_count: usize,
    pub remote_count: usize,
    pub same_count: usize,
    pub only_local_count: usize,
    pub only_remote_count: usize,
    pub changed_count: usize,
    pub has_remote: bool,
    pub is_identical: bool,
    pub elapsed_ms: u128,
}

impl DiffStore {
    pub fn summary(&self) -> DiffSummary {
        DiffSummary {
            local_count: self.local_count,
            remote_count: self.remote_count,
            same_count: self.same_count,
            only_local_count: self.only_local.len(),
            only_remote_count: self.only_remote.len(),
            changed_count: self.changed.len(),
            has_remote: self.has_remote,
            is_identical: self.is_identical,
            elapsed_ms: self.elapsed_ms,
        }
    }
}

fn for_each_word<'a>(dict: &'a Dict, mut f: impl FnMut(&'a str, &'a Word)) {
    if dict.is_group_mode {
        for g in &dict.groups {
            for w in &g.dict {
                f(&g.group_name, w);
            }
        }
    } else {
        for w in &dict.words {
            f("", w);
        }
    }
}

fn to_diff_item(group_name: &str, w: &Word) -> DiffItem {
    DiffItem {
        key: format!("{}\t{}", w.word, w.code),
        word: w.word.clone(),
        code: w.code.clone(),
        priority: w.priority.clone(),
        note: w.note.clone(),
        group_name: group_name.to_string(),
    }
}

/// 单 Map 极速比对两个词库（键：word + '\t' + code，对比 priority + note）
pub fn compare_dicts(local: &Dict, remote: Option<&Dict>) -> DiffStore {
    compare_dicts_with_options(local, remote, true)
}

/// 单 Map 极速比对两个词库；`compare_meta = false` 时仅按 (word, code) 判断是否一致（忽略权重/备注/分组）
pub fn compare_dicts_with_options(
    local: &Dict,
    remote: Option<&Dict>,
    compare_meta: bool,
) -> DiffStore {
    let start = std::time::Instant::now();
    let local_count = local.count();
    let Some(remote) = remote else {
        let mut only_local = Vec::with_capacity(local_count);
        let mut seen = AHashMap::with_capacity(local_count);
        for_each_word(local, |gn, w| {
            let item = to_diff_item(gn, w);
            seen.insert(item.key.clone(), item);
        });
        for_each_word(local, |_, w| {
            let k = format!("{}\t{}", w.word, w.code);
            if let Some(item) = seen.remove(&k) {
                only_local.push(item);
            }
        });
        return DiffStore {
            local_count,
            remote_count: 0,
            same_count: 0,
            has_remote: false,
            is_identical: false,
            elapsed_ms: start.elapsed().as_millis(),
            only_local,
            only_remote: Vec::new(),
            changed: Vec::new(),
        };
    };

    let remote_count = remote.count();
    // (group_name, priority, note) keyed by (word, code)
    let mut local_map: AHashMap<(&str, &str), (usize, &str, &str, &str)> =
        AHashMap::with_capacity(local_count);
    let mut ord = 0usize;
    for_each_word(local, |gn, w| {
        local_map.insert((w.word.as_str(), w.code.as_str()), (ord, gn, w.priority.as_str(), w.note.as_str()));
        ord += 1;
    });

    // Dedup remote keeping last entry
    let mut remote_seen: AHashMap<(&str, &str), (usize, &str, &str, &str)> =
        AHashMap::with_capacity(remote_count);
    let mut r_ord = 0usize;
    for_each_word(remote, |gn, w| {
        remote_seen.insert((w.word.as_str(), w.code.as_str()), (r_ord, gn, w.priority.as_str(), w.note.as_str()));
        r_ord += 1;
    });

    let mut same_count = 0usize;
    let mut only_remote: Vec<(usize, DiffItem)> = Vec::new();
    let mut changed: Vec<(usize, DiffChangedPair)> = Vec::new();

    for ((word, code), (ro, rgn, rp, rn)) in remote_seen {
        if let Some((lo, lgn, lp, ln)) = local_map.remove(&(word, code)) {
            if !compare_meta || (lp == rp && ln == rn) {
                same_count += 1;
            } else {
                changed.push((
                    lo,
                    DiffChangedPair {
                        local: DiffItem {
                            key: format!("{word}\t{code}"),
                            word: word.to_string(),
                            code: code.to_string(),
                            priority: lp.to_string(),
                            note: ln.to_string(),
                            group_name: lgn.to_string(),
                        },
                        remote: DiffItem {
                            key: format!("{word}\t{code}"),
                            word: word.to_string(),
                            code: code.to_string(),
                            priority: rp.to_string(),
                            note: rn.to_string(),
                            group_name: rgn.to_string(),
                        },
                    },
                ));
            }
        } else {
            only_remote.push((
                ro,
                DiffItem {
                    key: format!("{word}\t{code}"),
                    word: word.to_string(),
                    code: code.to_string(),
                    priority: rp.to_string(),
                    note: rn.to_string(),
                    group_name: rgn.to_string(),
                },
            ));
        }
    }

    let mut only_local: Vec<(usize, DiffItem)> = local_map
        .into_iter()
        .map(|((word, code), (lo, lgn, lp, ln))| {
            (
                lo,
                DiffItem {
                    key: format!("{word}\t{code}"),
                    word: word.to_string(),
                    code: code.to_string(),
                    priority: lp.to_string(),
                    note: ln.to_string(),
                    group_name: lgn.to_string(),
                },
            )
        })
        .collect();

    only_local.sort_by_key(|(o, _)| *o);
    only_remote.sort_by_key(|(o, _)| *o);
    changed.sort_by_key(|(o, _)| *o);

    let only_local: Vec<DiffItem> = only_local.into_iter().map(|(_, v)| v).collect();
    let only_remote: Vec<DiffItem> = only_remote.into_iter().map(|(_, v)| v).collect();
    let changed: Vec<DiffChangedPair> = changed.into_iter().map(|(_, v)| v).collect();

    let is_identical = only_local.is_empty() && only_remote.is_empty() && changed.is_empty();

    DiffStore {
        local_count,
        remote_count,
        same_count,
        has_remote: true,
        is_identical,
        elapsed_ms: start.elapsed().as_millis(),
        only_local,
        only_remote,
        changed,
    }
}

#[derive(Debug, Clone)]
pub struct MergeItem {
    pub key: String,
    pub word: String,
    pub code: String,
    pub priority: String,
    pub note: String,
    pub group_name: String,
}

fn entry_key(group_name: &str, word: &str, code: &str) -> String {
    format!("{group_name}\t{word}\t{code}")
}

fn same_content(a: &MergeItem, b: &MergeItem) -> bool {
    a.priority == b.priority && a.note == b.note && a.group_name == b.group_name
}

fn index_dict(dict: Option<&Dict>) -> AHashMap<String, MergeItem> {
    let mut map = AHashMap::new();
    let Some(dict) = dict else { return map };
    for_each_word(dict, |gn, w| {
        let key = entry_key(gn, &w.word, &w.code);
        map.insert(
            key.clone(),
            MergeItem {
                key,
                word: w.word.clone(),
                code: w.code.clone(),
                priority: w.priority.clone(),
                note: w.note.clone(),
                group_name: gn.to_string(),
            },
        );
    });
    map
}

fn maps_equal(a: &AHashMap<String, MergeItem>, b: &AHashMap<String, MergeItem>) -> bool {
    if a.len() != b.len() {
        return false;
    }
    for (k, v) in a {
        match b.get(k) {
            Some(ov) if same_content(v, ov) => {}
            _ => return false,
        }
    }
    true
}

pub struct ThreeWayResult {
    pub chosen: AHashMap<String, MergeItem>,
    pub next_chosen: AHashMap<String, MergeItem>,
    pub conflicts: Vec<String>,
    pub took_remote: usize,
    pub dropped: usize,
    pub removed_by_local: usize,
    pub needs_upload: bool,
    pub local_changed: bool,
}

pub fn three_way_merge(
    base: Option<&Dict>,
    local: &Dict,
    remote: &Dict,
    drop_remote_only_without_base: bool,
) -> ThreeWayResult {
    let base_map = index_dict(base);
    let local_map = index_dict(Some(local));
    let remote_map = index_dict(Some(remote));

    let mut keys: Vec<String> = Vec::with_capacity(base_map.len() + local_map.len() + remote_map.len());
    let mut seen: AHashSet<&str> = AHashSet::new();
    for k in base_map.keys().chain(local_map.keys()).chain(remote_map.keys()) {
        if seen.insert(k.as_str()) {
            keys.push(k.clone());
        }
    }
    keys.sort();

    let mut chosen = AHashMap::new();
    let mut conflict_keys: AHashSet<String> = AHashSet::new();
    let mut conflicts = Vec::new();
    let mut took_remote = 0usize;
    let mut dropped = 0usize;
    let mut removed_by_local = 0usize;

    for key in keys {
        let b = base_map.get(&key);
        let l = local_map.get(&key);
        let r = remote_map.get(&key);

        enum Decision<'a> {
            Use(&'a MergeItem),
            Drop,
            Conflict(&'a MergeItem),
        }

        let decision = match (b, l, r) {
            (_, Some(li), Some(ri)) if same_content(li, ri) => Decision::Use(li),
            (None, Some(li), Some(_)) => Decision::Conflict(li),
            (Some(bi), Some(li), Some(ri)) => {
                let lc = !same_content(li, bi);
                let rc = !same_content(ri, bi);
                if lc && rc {
                    Decision::Conflict(li)
                } else if rc {
                    Decision::Use(ri)
                } else {
                    Decision::Use(li)
                }
            }
            (Some(bi), Some(li), None) => {
                if same_content(li, bi) {
                    Decision::Drop
                } else {
                    Decision::Conflict(li)
                }
            }
            (Some(bi), None, Some(ri)) => {
                if same_content(ri, bi) {
                    Decision::Drop
                } else {
                    Decision::Conflict(ri)
                }
            }
            (_, Some(li), None) => Decision::Use(li),
            (None, None, Some(ri)) => {
                if drop_remote_only_without_base {
                    Decision::Drop
                } else {
                    Decision::Use(ri)
                }
            }
            (None, None, None) | (Some(_), None, None) => Decision::Drop,
        };

        match decision {
            Decision::Use(item) => {
                if let Some(ri) = r {
                    if same_content(item, ri) {
                        if l.map(|li| !same_content(li, ri)).unwrap_or(true) {
                            took_remote += 1;
                        }
                    }
                }
                chosen.insert(key, item.clone());
            }
            Decision::Drop => {
                if l.is_some() {
                    dropped += 1;
                }
                if l.is_none() && r.is_some() {
                    removed_by_local += 1;
                }
            }
            Decision::Conflict(item) => {
                conflicts.push(item.word.clone());
                conflict_keys.insert(key.clone());
                if let Some(li) = l {
                    chosen.insert(key, li.clone());
                }
            }
        }
    }

    let next_chosen = if conflict_keys.is_empty() {
        chosen.clone()
    } else {
        let mut next = AHashMap::new();
        for (k, item) in &remote_map {
            if conflict_keys.contains(k) {
                if let Some(bi) = base_map.get(k) {
                    next.insert(k.clone(), bi.clone());
                }
                continue;
            }
            if let Some(kept) = chosen.get(k) {
                if same_content(kept, item) {
                    next.insert(k.clone(), item.clone());
                }
            }
        }
        for k in &conflict_keys {
            if let Some(bi) = base_map.get(k) {
                next.insert(k.clone(), bi.clone());
            }
        }
        next
    };

    let needs_upload = conflict_keys.is_empty() && !maps_equal(&chosen, &remote_map);
    let local_changed = !maps_equal(&chosen, &local_map);

    ThreeWayResult {
        chosen,
        next_chosen,
        conflicts,
        took_remote,
        dropped,
        removed_by_local,
        needs_upload,
        local_changed,
    }
}

pub fn apply_chosen(dict: &mut Dict, chosen: &AHashMap<String, MergeItem>) {
    let mut used: AHashSet<String> = AHashSet::new();
    if dict.is_group_mode {
        for g in &mut dict.groups {
            let gn = g.group_name.clone();
            let mut kept = Vec::new();
            for mut entry in std::mem::take(&mut g.dict) {
                let key = entry_key(&gn, &entry.word, &entry.code);
                if let Some(item) = chosen.get(&key) {
                    entry.priority = item.priority.clone();
                    entry.note = item.note.clone();
                    kept.push(entry);
                    used.insert(key);
                }
            }
            g.dict = kept;
        }
    } else {
        let mut kept = Vec::new();
        for mut entry in std::mem::take(&mut dict.words) {
            let key = entry_key("", &entry.word, &entry.code);
            if let Some(item) = chosen.get(&key) {
                entry.priority = item.priority.clone();
                entry.note = item.note.clone();
                kept.push(entry);
                used.insert(key);
            }
        }
        dict.words = kept;
    }

    let mut remaining: Vec<&MergeItem> = chosen
        .values()
        .filter(|item| !used.contains(&item.key))
        .collect();
    remaining.sort_by(|a, b| a.key.cmp(&b.key));

    for item in remaining {
        dict.last_index += 1;
        let w = Word {
            id: dict.last_index,
            code: item.code.clone(),
            word: item.word.clone(),
            priority: item.priority.clone(),
            note: item.note.clone(),
            indicator: String::new(),
        };
        if dict.is_group_mode || !item.group_name.is_empty() {
            if let Some(g) = dict.groups.iter_mut().find(|g| g.group_name == item.group_name) {
                g.dict.push(w);
            } else {
                dict.last_group_index += 1;
                dict.groups.push(WordGroup {
                    id: dict.last_group_index,
                    group_name: item.group_name.clone(),
                    dict: vec![w],
                });
                dict.is_group_mode = true;
            }
        } else {
            dict.words.push(w);
        }
    }
    dict.invalidate_indexes();
}

pub fn snapshot_dict(template: &Dict, chosen: &AHashMap<String, MergeItem>) -> Dict {
    let mut dict = Dict {
        header: template.header.clone(),
        is_group_mode: template.is_group_mode,
        file_name: template.file_name.clone(),
        file_path: template.file_path.clone(),
        words: Vec::new(),
        groups: if template.is_group_mode {
            template
                .groups
                .iter()
                .enumerate()
                .map(|(i, g)| WordGroup {
                    id: (i + 1) as u64,
                    group_name: g.group_name.clone(),
                    dict: Vec::new(),
                })
                .collect()
        } else {
            Vec::new()
        },
        last_index: 0,
        last_group_index: if template.is_group_mode {
            template.groups.len() as u64
        } else {
            0
        },
        code_index: None,
        word_set: None,
    };
    apply_chosen(&mut dict, chosen);
    dict
}

pub fn incremental_merge(local: &mut Dict, remote: &Dict) -> usize {
    let before = local.count();
    if local.is_group_mode {
        for rg in &remote.groups {
            if let Some(lg_idx) = local.groups.iter().position(|g| g.group_name == rg.group_name) {
                let existing: AHashSet<(String, String)> = local.groups[lg_idx]
                    .dict
                    .iter()
                    .map(|w| (w.word.clone(), w.code.clone()))
                    .collect();
                for rw in &rg.dict {
                    if !existing.contains(&(rw.word.clone(), rw.code.clone())) {
                        local.last_index += 1;
                        let mut nw = rw.clone();
                        nw.id = local.last_index;
                        local.groups[lg_idx].dict.push(nw);
                    }
                }
            } else {
                local.last_group_index += 1;
                let mut new_words = Vec::with_capacity(rg.dict.len());
                for rw in &rg.dict {
                    local.last_index += 1;
                    let mut nw = rw.clone();
                    nw.id = local.last_index;
                    new_words.push(nw);
                }
                local.groups.push(WordGroup {
                    id: local.last_group_index,
                    group_name: rg.group_name.clone(),
                    dict: new_words,
                });
            }
        }
    } else {
        let existing: AHashSet<(String, String)> = local
            .words
            .iter()
            .map(|w| (w.word.clone(), w.code.clone()))
            .collect();
        for rw in &remote.words {
            if !existing.contains(&(rw.word.clone(), rw.code.clone())) {
                local.last_index += 1;
                let mut nw = rw.clone();
                nw.id = local.last_index;
                local.words.push(nw);
            }
        }
    }
    local.invalidate_indexes();
    local.count() - before
}
