use ahash::{AHashMap, AHashSet};
use chrono::Local;
use memchr::{memchr, memmem};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::config::FileNamePair;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub id: u64,
    pub code: String,
    pub word: String,
    #[serde(default)]
    pub priority: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub indicator: String,
}

impl Word {
    pub fn to_yaml_line(&self, out: &mut String) {
        self.to_yaml_line_opts(out, false);
    }

    /// `persist_id`：扩展词库把远程 id 写在第 5 列。第 4 列始终是备注，即使备注为空也留出这一列。
    pub fn to_yaml_line_opts(&self, out: &mut String, persist_id: bool) {
        out.push_str(&self.word);
        out.push('\t');
        out.push_str(&self.code);
        if persist_id || !self.note.is_empty() || !self.priority.is_empty() {
            out.push('\t');
            out.push_str(&self.priority);
            out.push('\t');
            out.push_str(&self.note);
            if persist_id {
                out.push('\t');
                out.push_str(&self.id.to_string());
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordGroup {
    pub id: u64,
    pub group_name: String,
    pub dict: Vec<Word>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMeta {
    pub id: u64,
    pub index: usize,
    pub group_name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Dict {
    pub header: String,
    pub is_group_mode: bool,
    pub file_name: String,
    pub file_path: String,
    pub words: Vec<Word>,
    pub groups: Vec<WordGroup>,
    pub last_index: u64,
    pub last_group_index: u64,
    pub code_index: Option<AHashMap<String, Vec<usize>>>,
    pub word_set: Option<AHashSet<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SameCodeHit {
    pub id: String,
    pub word: String,
    pub code: String,
    pub priority: String,
    pub note: String,
    pub origin: String,
    pub file_name: String,
}

#[inline]
fn split_word_line(line: &str, t1: usize, fallback_id: u64) -> Word {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let word = line[..t1].to_string();
    let mut id = fallback_id;
    let (code, priority, note) = match memchr(b'\t', &bytes[t1 + 1..]) {
        None => (line[t1 + 1..].to_string(), String::new(), String::new()),
        Some(rel2) => {
            let t2 = t1 + 1 + rel2;
            let code = line[t1 + 1..t2].to_string();
            match memchr(b'\t', &bytes[t2 + 1..]) {
                None => (code, line[t2 + 1..].to_string(), String::new()),
                Some(rel3) => {
                    let t3 = t2 + 1 + rel3;
                    let priority = line[t2 + 1..t3].to_string();
                    match memchr(b'\t', &bytes[t3 + 1..]) {
                        None => (code, priority, line[t3 + 1..len].to_string()),
                        Some(rel4) => {
                            let t4 = t3 + 1 + rel4;
                            let note = line[t3 + 1..t4].to_string();
                            // 第 5 列：远程/持久化 id（扩展词库）
                            let id_str = line[t4 + 1..len].trim();
                            if let Ok(parsed) = id_str.parse::<u64>() {
                                id = parsed;
                            }
                            (code, priority, note)
                        }
                    }
                }
            }
        }
    };
    Word {
        id,
        code,
        word,
        priority,
        note,
        indicator: String::new(),
    }
}

/// 解析分组标题：`## 名称` 或 `## {categoryId}\t名称`（扩展词库持久化分类 id）
fn parse_group_title(title_raw: &str, fallback_id: u64) -> (u64, String) {
    let trimmed = title_raw.trim();
    if let Some((id_s, name)) = trimmed.split_once('\t') {
        if let Ok(id) = id_s.trim().parse::<u64>() {
            return (id, name.trim().to_string());
        }
    }
    (fallback_id, trimmed.to_string())
}

impl Dict {
    pub fn parse_yaml(
        content: &str,
        file_name: &str,
        file_path: &str,
        force_ungroup: bool,
    ) -> Result<Self, String> {
        let Some(idx) = content.find("...") else {
            return Err("文件格式错误，没有 ... 这一行".to_string());
        };
        let header_end = idx + 3;
        let header = content[..header_end].to_string();
        let is_group_mode = !force_ungroup && header.contains("dict_grouped: true");
        let body = &content[header_end..];
        let bytes = body.as_bytes();
        let len = bytes.len();

        let mut dict = Dict {
            header,
            is_group_mode,
            file_name: file_name.to_string(),
            file_path: file_path.to_string(),
            ..Default::default()
        };

        if !is_group_mode {
            dict.words.reserve(len / 20);
            let mut pos = 0usize;
            let mut line_count = 0u64;
            let mut valid_index = 0u64;
            while pos <= len {
                let end = match memchr(b'\n', &bytes[pos..]) {
                    Some(rel) => pos + rel,
                    None => len,
                };
                line_count += 1;
                let line_end = if end > pos && bytes[end - 1] == b'\r' {
                    end - 1
                } else {
                    end
                };
                let line_bytes = &bytes[pos..line_end];
                if let Some(t1) = memchr(b'\t', line_bytes) {
                    let line = &body[pos..line_end];
                    dict.words.push(split_word_line(line, t1, valid_index));
                    valid_index += 1;
                }
                if end == len {
                    break;
                }
                pos = end + 1;
            }
            dict.last_index = line_count;
            dict.last_group_index = 0;
        } else {
            let mut pos = 0usize;
            let mut line_index = 0u64;
            let mut last_group_index = 0u64;
            let mut temp: Option<WordGroup> = None;
            let mut last_item_is_empty = false;

            while pos <= len {
                let end = match memchr(b'\n', &bytes[pos..]) {
                    Some(rel) => pos + rel,
                    None => len,
                };
                let line_end = if end > pos && bytes[end - 1] == b'\r' {
                    end - 1
                } else {
                    end
                };
                let line_bytes = &bytes[pos..line_end];
                if line_bytes.len() >= 2 && line_bytes[0] == b'#' && line_bytes[1] == b'#' {
                    if let Some(g) = temp.take() {
                        if !g.group_name.is_empty() {
                            dict.groups.push(g);
                        }
                    }
                    let title_start = if line_bytes.len() >= 3 { pos + 3 } else { pos + 2 };
                    let title_raw = body[title_start..line_end].trim();
                    let (gid, title) = parse_group_title(title_raw, last_group_index);
                    if gid >= last_group_index {
                        last_group_index = gid + 1;
                    } else {
                        last_group_index += 1;
                    }
                    temp = Some(WordGroup {
                        id: gid,
                        group_name: title,
                        dict: Vec::new(),
                    });
                    last_item_is_empty = false;
                } else if let Some(t1) = memchr(b'\t', line_bytes) {
                    let group = temp.get_or_insert_with(|| {
                        let g = WordGroup {
                            id: last_group_index,
                            group_name: String::new(),
                            dict: Vec::new(),
                        };
                        last_group_index += 1;
                        g
                    });
                    let line = &body[pos..line_end];
                    group.dict.push(split_word_line(line, t1, line_index));
                    last_item_is_empty = false;
                } else if !line_bytes.is_empty() && line_bytes[0] == b'#' {
                    last_item_is_empty = false;
                } else {
                    if !last_item_is_empty {
                        if let Some(mut g) = temp.take() {
                            if g.group_name.is_empty() {
                                g.group_name = "未命名".to_string();
                            }
                            dict.groups.push(g);
                            temp = Some(WordGroup {
                                id: last_group_index,
                                group_name: String::new(),
                                dict: Vec::new(),
                            });
                            last_group_index += 1;
                        }
                    }
                    last_item_is_empty = true;
                }
                line_index += 1;
                if end == len {
                    break;
                }
                pos = end + 1;
            }
            if let Some(g) = temp {
                if !g.dict.is_empty() {
                    dict.groups.push(g);
                }
            }
            let mut max_word_id = 0u64;
            for g in &dict.groups {
                for w in &g.dict {
                    max_word_id = max_word_id.max(w.id);
                }
            }
            dict.last_index = max_word_id.max(line_index) + 1;
            dict.last_group_index = last_group_index;
        }

        Ok(dict)
    }

    pub fn parse_other(
        content: &str,
        file_name: &str,
        file_path: &str,
        separator: &str,
        format: &str,
    ) -> Self {
        let sep_byte = separator.as_bytes().first().copied().unwrap_or(b'\t');
        let is_pure_word = format == "w";
        let bytes = content.as_bytes();
        let len = bytes.len();
        let mut words = Vec::with_capacity(len / 20);
        let mut pos = 0usize;
        let mut line_count = 0u64;
        let mut next_id = 0u64;

        while pos <= len {
            let end = match memchr(b'\n', &bytes[pos..]) {
                Some(rel) => pos + rel,
                None => len,
            };
            line_count += 1;
            let line_end = if end > pos && bytes[end - 1] == b'\r' {
                end - 1
            } else {
                end
            };
            let line_bytes = &bytes[pos..line_end];
            let has_sep = is_pure_word || memchr(sep_byte, line_bytes).is_some();
            if has_sep && !(is_pure_word && line_bytes.is_empty()) {
                let line = &content[pos..line_end];
                match format {
                    "cww" => {
                        let mut parts = line.split(separator);
                        let code = parts.next().unwrap_or("").to_string();
                        for w in parts {
                            if !w.is_empty() {
                                words.push(Word {
                                    id: next_id,
                                    code: code.clone(),
                                    word: w.to_string(),
                                    priority: String::new(),
                                    note: String::new(),
                                    indicator: String::new(),
                                });
                                next_id += 1;
                            }
                        }
                    }
                    "cw" => {
                        let mut parts = line.split(separator);
                        let code = parts.next().unwrap_or("").to_string();
                        let word = parts.next().unwrap_or("").to_string();
                        words.push(Word {
                            id: next_id,
                            code,
                            word,
                            priority: String::new(),
                            note: String::new(),
                            indicator: String::new(),
                        });
                        next_id += 1;
                    }
                    "wc" => {
                        let mut parts = line.split(separator);
                        let word = parts.next().unwrap_or("").to_string();
                        let code = parts.next().unwrap_or("").to_string();
                        words.push(Word {
                            id: next_id,
                            code,
                            word,
                            priority: String::new(),
                            note: String::new(),
                            indicator: String::new(),
                        });
                        next_id += 1;
                    }
                    "w" => {
                        words.push(Word {
                            id: next_id,
                            code: String::new(),
                            word: line.to_string(),
                            priority: String::new(),
                            note: String::new(),
                            indicator: String::new(),
                        });
                        next_id += 1;
                    }
                    "rime_auto" => {
                        let mut parts = line.split(separator);
                        let word = parts.next().unwrap_or("").to_string();
                        let code = parts.next().unwrap_or("").to_string();
                        let priority = parts.next().unwrap_or("").to_string();
                        words.push(Word {
                            id: next_id,
                            code,
                            word,
                            priority,
                            note: String::new(),
                            indicator: String::new(),
                        });
                        next_id += 1;
                    }
                    _ => {}
                }
            }
            if end == len {
                break;
            }
            pos = end + 1;
        }

        Dict {
            header: String::new(),
            is_group_mode: false,
            file_name: file_name.to_string(),
            file_path: file_path.to_string(),
            words,
            groups: Vec::new(),
            last_index: line_count.max(next_id) + 1,
            last_group_index: 0,
            code_index: None,
            word_set: None,
        }
    }

    /// 按分组 id（无 id 时按名称）合并碎片分组，保留首次出现顺序。
    /// 用于扩展词库：历史导出曾因 sort_id 重复导致同分类被拆成多段。
    pub fn coalesce_groups_by_id(&mut self) -> bool {
        if !self.is_group_mode || self.groups.len() <= 1 {
            return false;
        }
        let before = self.groups.len();
        let mut order: Vec<u64> = Vec::new();
        let mut by_id: AHashMap<u64, WordGroup> = AHashMap::new();
        let mut name_to_id: AHashMap<String, u64> = AHashMap::new();
        let mut next_synth = self
            .groups
            .iter()
            .map(|g| g.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);

        for g in std::mem::take(&mut self.groups) {
            let key = if g.id > 0 {
                g.id
            } else if let Some(&existing) = name_to_id.get(&g.group_name) {
                existing
            } else {
                let id = next_synth;
                next_synth = next_synth.saturating_add(1);
                if !g.group_name.is_empty() {
                    name_to_id.insert(g.group_name.clone(), id);
                }
                id
            };
            if !g.group_name.is_empty() {
                name_to_id.entry(g.group_name.clone()).or_insert(key);
            }
            match by_id.get_mut(&key) {
                Some(dst) => {
                    if dst.group_name.is_empty() && !g.group_name.is_empty() {
                        dst.group_name = g.group_name;
                    }
                    dst.dict.extend(g.dict);
                }
                None => {
                    order.push(key);
                    by_id.insert(
                        key,
                        WordGroup {
                            id: key,
                            group_name: g.group_name,
                            dict: g.dict,
                        },
                    );
                }
            }
        }

        let mut merged = Vec::with_capacity(order.len());
        for id in order {
            if let Some(g) = by_id.remove(&id) {
                merged.push(g);
            }
        }
        let changed = merged.len() != before;
        self.groups = merged;
        changed
    }

    pub fn serialize_yaml(&self) -> String {
        let persist_ids = self.file_name == crate::config::EXTRA_DICT_FILE_NAME;
        let total = self.count();
        let mut out = String::with_capacity(self.header.len() + total * 28 + 64);
        if !self.header.is_empty() {
            out.push_str(&self.header);
            out.push('\n');
        }
        if self.is_group_mode {
            for (gi, g) in self.groups.iter().enumerate() {
                if gi > 0 {
                    out.push_str("\n\n");
                }
                out.push_str("## ");
                if persist_ids {
                    out.push_str(&g.id.to_string());
                    out.push('\t');
                }
                out.push_str(&g.group_name);
                for w in &g.dict {
                    out.push('\n');
                    w.to_yaml_line_opts(&mut out, persist_ids);
                }
            }
        } else {
            for (i, w) in self.words.iter().enumerate() {
                if i > 0 {
                    out.push('\n');
                }
                w.to_yaml_line_opts(&mut out, persist_ids);
            }
        }
        out
    }

    pub fn export_other(&self, separator: &str, format: &str) -> String {
        let total = self.words.len();
        let mut out = String::with_capacity(total * 24 + 32);
        match format {
            "cww" => {
                let mut order: Vec<&str> = Vec::new();
                let mut map: AHashMap<&str, Vec<&str>> = AHashMap::new();
                for w in &self.words {
                    let entry = map.entry(w.code.as_str()).or_insert_with(|| {
                        order.push(w.code.as_str());
                        Vec::new()
                    });
                    entry.push(w.word.as_str());
                }
                for code in order {
                    out.push_str(code);
                    if let Some(ws) = map.get(code) {
                        for w in ws {
                            out.push_str(separator);
                            out.push_str(w);
                        }
                    }
                    out.push('\n');
                }
            }
            "cw" => {
                for w in &self.words {
                    out.push_str(&w.code);
                    out.push_str(separator);
                    out.push_str(&w.word);
                    out.push_str(separator);
                    out.push_str(&w.priority);
                    out.push('\n');
                }
            }
            "wc" | "rime_auto" => {
                for w in &self.words {
                    out.push_str(&w.word);
                    out.push_str(separator);
                    out.push_str(&w.code);
                    out.push_str(separator);
                    out.push_str(&w.priority);
                    out.push('\n');
                }
            }
            "w" => {
                for w in &self.words {
                    out.push_str(&w.word);
                    out.push('\n');
                }
            }
            _ => {}
        }
        out
    }

    pub fn count(&self) -> usize {
        if self.is_group_mode {
            self.groups.iter().map(|g| g.dict.len()).sum()
        } else {
            self.words.len()
        }
    }

    pub fn group_metas(&self) -> Vec<GroupMeta> {
        self.groups
            .iter()
            .enumerate()
            .map(|(index, g)| GroupMeta {
                id: g.id,
                index,
                group_name: g.group_name.clone(),
                count: g.dict.len(),
            })
            .collect()
    }

    pub fn invalidate_indexes(&mut self) {
        self.code_index = None;
        self.word_set = None;
    }

    pub fn get_word_set(&mut self) -> &AHashSet<String> {
        if self.word_set.is_none() {
            let mut set = AHashSet::with_capacity(self.count());
            if self.is_group_mode {
                for g in &self.groups {
                    for w in &g.dict {
                        set.insert(w.word.clone());
                    }
                }
            } else {
                for w in &self.words {
                    set.insert(w.word.clone());
                }
            }
            self.word_set = Some(set);
        }
        self.word_set.as_ref().unwrap()
    }

    pub fn get_words_by_code(&mut self, code: &str) -> Vec<Word> {
        if self.is_group_mode {
            let mut res = Vec::new();
            for g in &self.groups {
                for w in &g.dict {
                    if w.code == code {
                        res.push(w.clone());
                    }
                }
            }
            return res;
        }
        if self.code_index.is_none() {
            let mut idx: AHashMap<String, Vec<usize>> = AHashMap::with_capacity(self.words.len() / 2);
            for (i, w) in self.words.iter().enumerate() {
                idx.entry(w.code.clone()).or_default().push(i);
            }
            self.code_index = Some(idx);
        }
        let Some(indices) = self.code_index.as_ref().and_then(|m| m.get(code)) else {
            return Vec::new();
        };
        indices.iter().map(|&i| self.words[i].clone()).collect()
    }

    pub fn sort(&mut self, group_index: i64) {
        if self.is_group_mode {
            if group_index >= 0 {
                if let Some(g) = self.groups.get_mut(group_index as usize) {
                    g.dict.sort_by(|a, b| a.code.cmp(&b.code));
                }
            } else {
                for g in &mut self.groups {
                    g.dict.sort_by(|a, b| a.code.cmp(&b.code));
                }
            }
        } else {
            self.words.sort_by(|a, b| a.code.cmp(&b.code));
        }
        self.invalidate_indexes();
    }

    pub fn shuffle(&mut self) {
        if !self.is_group_mode {
            let mut rng = rand::rng();
            self.words.shuffle(&mut rng);
            self.invalidate_indexes();
        }
    }

    pub fn add_common_priority(&mut self) {
        self.sort(-1);
        const GAP: usize = 10;
        if !self.is_group_mode {
            let len = self.words.len();
            let mut start = 0;
            while start < len {
                let code = self.words[start].code.clone();
                let mut end = start + 1;
                while end < len && self.words[end].code == code {
                    end += 1;
                }
                let count = end - start;
                for i in 0..count {
                    self.words[start + i].priority = (GAP * (count - i)).to_string();
                }
                start = end;
            }
        }
    }

    pub fn add_new_word(&mut self, word: String, code: String, priority: String, note: String, group_index: i64) {
        self.add_new_word_with_id(None, word, code, priority, note, group_index);
    }

    /// `forced_id`：扩展词库管理员添加时写入线上返回的词条 id。
    pub fn add_new_word_with_id(
        &mut self,
        forced_id: Option<u64>,
        word: String,
        code: String,
        priority: String,
        note: String,
        group_index: i64,
    ) {
        let id = if let Some(fid) = forced_id {
            if fid >= self.last_index {
                self.last_index = fid.saturating_add(1);
            }
            fid
        } else {
            let id = self.last_index;
            self.last_index += 1;
            id
        };
        let w = Word {
            id,
            code,
            word,
            priority,
            note,
            indicator: String::new(),
        };
        if self.is_group_mode {
            if group_index >= 0 && (group_index as usize) < self.groups.len() {
                self.groups[group_index as usize].dict.push(w);
            } else {
                let gid = self.last_group_index;
                self.last_group_index += 1;
                self.groups.insert(
                    0,
                    WordGroup {
                        id: gid,
                        group_name: "- 未命名 -".to_string(),
                        dict: vec![w],
                    },
                );
            }
        } else {
            let pos = self.words.partition_point(|x| x.code <= w.code);
            self.words.insert(pos, w);
        }
        self.invalidate_indexes();
    }

    pub fn add_words_in_order(&mut self, incoming: &[Word], group_index: i64) {
        if incoming.is_empty() {
            return;
        }
        let mut clones: Vec<Word> = incoming
            .iter()
            .map(|w| {
                let mut c = w.clone();
                c.id = self.last_index;
                self.last_index += 1;
                c
            })
            .collect();

        let target = if self.is_group_mode && group_index >= 0 {
            match self.groups.get_mut(group_index as usize) {
                Some(g) => &mut g.dict,
                None => return,
            }
        } else {
            &mut self.words
        };

        if clones.len() <= 16 {
            for c in clones {
                let pos = target.partition_point(|x| x.code <= c.code);
                target.insert(pos, c);
            }
        } else {
            clones.sort_by(|a, b| a.code.cmp(&b.code));
            let old = std::mem::take(target);
            let mut merged = Vec::with_capacity(old.len() + clones.len());
            let mut it_a = old.into_iter().peekable();
            let mut it_b = clones.into_iter().peekable();
            while let (Some(a), Some(b)) = (it_a.peek(), it_b.peek()) {
                if a.code <= b.code {
                    merged.push(it_a.next().unwrap());
                } else {
                    merged.push(it_b.next().unwrap());
                }
            }
            merged.extend(it_a);
            merged.extend(it_b);
            *target = merged;
        }
        self.invalidate_indexes();
    }

    pub fn update_word(&mut self, id: u64, word: String, code: String, priority: String, note: String) -> bool {
        let mut found = false;
        if self.is_group_mode {
            for g in &mut self.groups {
                if let Some(w) = g.dict.iter_mut().find(|x| x.id == id) {
                    w.word = word;
                    w.code = code;
                    w.priority = priority;
                    w.note = note;
                    found = true;
                    break;
                }
            }
        } else if let Some(w) = self.words.iter_mut().find(|x| x.id == id) {
            w.word = word;
            w.code = code;
            w.priority = priority;
            w.note = note;
            found = true;
        }
        if found {
            self.invalidate_indexes();
        }
        found
    }

    pub fn delete_words(&mut self, ids: &AHashSet<u64>) {
        if ids.is_empty() {
            return;
        }
        if self.is_group_mode {
            for g in &mut self.groups {
                g.dict.retain(|w| !ids.contains(&w.id));
            }
        } else {
            self.words.retain(|w| !ids.contains(&w.id));
        }
        self.invalidate_indexes();
    }

    /// 按 (word, code) 更新或插入词条；返回 true 表示新增，false 表示更新了已有词条。
    pub fn upsert_word_by_key(
        &mut self,
        word: &str,
        code: &str,
        priority: &str,
        note: &str,
        group_name: &str,
    ) -> bool {
        let mut updated = false;
        if self.is_group_mode {
            for g in &mut self.groups {
                for w in &mut g.dict {
                    if w.word == word && w.code == code {
                        w.priority = priority.to_string();
                        w.note = note.to_string();
                        updated = true;
                    }
                }
            }
            if updated {
                self.invalidate_indexes();
                return false;
            }
            let gi = if !group_name.is_empty() {
                if let Some(pos) = self.groups.iter().position(|g| g.group_name == group_name) {
                    pos as i64
                } else {
                    let gid = self.last_group_index;
                    self.last_group_index += 1;
                    self.groups.push(WordGroup {
                        id: gid,
                        group_name: group_name.to_string(),
                        dict: Vec::new(),
                    });
                    (self.groups.len() - 1) as i64
                }
            } else if self.groups.is_empty() {
                -1
            } else {
                0
            };
            self.add_new_word(word.to_string(), code.to_string(), priority.to_string(), note.to_string(), gi);
            true
        } else {
            for w in &mut self.words {
                if w.word == word && w.code == code {
                    w.priority = priority.to_string();
                    w.note = note.to_string();
                    updated = true;
                }
            }
            if updated {
                self.invalidate_indexes();
                return false;
            }
            self.add_new_word(word.to_string(), code.to_string(), priority.to_string(), note.to_string(), -1);
            true
        }
    }

    /// 按 (word, code) 删除匹配词条；返回实际删除数量。
    pub fn remove_word_by_key(&mut self, word: &str, code: &str) -> usize {
        let mut removed = 0usize;
        if self.is_group_mode {
            for g in &mut self.groups {
                let before = g.dict.len();
                g.dict.retain(|w| !(w.word == word && w.code == code));
                removed += before - g.dict.len();
            }
        } else {
            let before = self.words.len();
            self.words.retain(|w| !(w.word == word && w.code == code));
            removed += before - self.words.len();
        }
        if removed > 0 {
            self.invalidate_indexes();
        }
        removed
    }

    /// 批量按 (word, code) 更新已有词条或新增词条（复用 add_words_in_order 归并）。返回 (added, updated)。
    pub fn batch_upsert_words(
        &mut self,
        items: &[(String, String, String, String, String)],
    ) -> (usize, usize) {
        if items.is_empty() {
            return (0, 0);
        }
        let mut map: AHashMap<(&str, &str), usize> = AHashMap::with_capacity(items.len());
        for (idx, it) in items.iter().enumerate() {
            map.insert((it.0.as_str(), it.1.as_str()), idx);
        }
        let mut matched = vec![false; items.len()];
        let mut updated = 0usize;
        if self.is_group_mode {
            for g in &mut self.groups {
                for w in &mut g.dict {
                    if let Some(&idx) = map.get(&(w.word.as_str(), w.code.as_str())) {
                        w.priority = items[idx].2.clone();
                        w.note = items[idx].3.clone();
                        if !matched[idx] {
                            matched[idx] = true;
                            updated += 1;
                        }
                    }
                }
            }
        } else {
            for w in &mut self.words {
                if let Some(&idx) = map.get(&(w.word.as_str(), w.code.as_str())) {
                    w.priority = items[idx].2.clone();
                    w.note = items[idx].3.clone();
                    if !matched[idx] {
                        matched[idx] = true;
                        updated += 1;
                    }
                }
            }
        }

        let mut added = 0usize;
        let mut to_append_ungrouped: Vec<Word> = Vec::new();
        let mut group_idx_map: AHashMap<String, usize> = if self.is_group_mode {
            self.groups
                .iter()
                .enumerate()
                .map(|(i, g)| (g.group_name.clone(), i))
                .collect()
        } else {
            AHashMap::new()
        };

        for (idx, (word, code, priority, note, group_name)) in items.iter().enumerate() {
            if matched[idx] {
                continue;
            }
            if self.is_group_mode {
                let gi = if !group_name.is_empty() {
                    if let Some(&pos) = group_idx_map.get(group_name) {
                        pos
                    } else {
                        let gid = self.last_group_index;
                        self.last_group_index += 1;
                        let pos = self.groups.len();
                        self.groups.push(WordGroup {
                            id: gid,
                            group_name: group_name.clone(),
                            dict: Vec::new(),
                        });
                        group_idx_map.insert(group_name.clone(), pos);
                        pos
                    }
                } else if self.groups.is_empty() {
                    let gid = self.last_group_index;
                    self.last_group_index += 1;
                    self.groups.push(WordGroup {
                        id: gid,
                        group_name: "- 未命名 -".to_string(),
                        dict: Vec::new(),
                    });
                    0
                } else {
                    0
                };
                let id = self.last_index;
                self.last_index += 1;
                self.groups[gi].dict.push(Word {
                    id,
                    code: code.clone(),
                    word: word.clone(),
                    priority: priority.clone(),
                    note: note.clone(),
                    indicator: String::new(),
                });
            } else {
                to_append_ungrouped.push(Word {
                    id: 0,
                    code: code.clone(),
                    word: word.clone(),
                    priority: priority.clone(),
                    note: note.clone(),
                    indicator: String::new(),
                });
            }
            added += 1;
        }

        if !to_append_ungrouped.is_empty() {
            self.add_words_in_order(&to_append_ungrouped, -1);
        } else if added > 0 || updated > 0 {
            self.invalidate_indexes();
        }
        (added, updated)
    }

    pub fn get_selected_words(&self, ids: &AHashSet<u64>) -> Vec<Word> {
        if ids.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(ids.len());
        if self.is_group_mode {
            for g in &self.groups {
                for w in &g.dict {
                    if ids.contains(&w.id) {
                        out.push(w.clone());
                    }
                }
            }
        } else {
            for w in &self.words {
                if ids.contains(&w.id) {
                    out.push(w.clone());
                }
            }
        }
        out
    }

    pub fn remove_priority_zero(&mut self) -> usize {
        let before = self.count();
        if !self.is_group_mode {
            self.words.retain(|w| w.priority != "0");
            self.invalidate_indexes();
        }
        before - self.count()
    }

    pub fn remove_words_in_set(&mut self, set: &AHashSet<String>) -> usize {
        let before = self.count();
        if !self.is_group_mode {
            self.words.retain(|w| !set.contains(&w.word));
            self.invalidate_indexes();
        }
        before - self.count()
    }

    pub fn generate_sql(&self) -> String {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let mut out = String::with_capacity(self.count() * 120);
        let push_row = |w: &Word, out: &mut String| {
            let prio = if w.priority.is_empty() { "0" } else { &w.priority };
            let word_esc = w.word.replace('\'', "''");
            let code_esc = w.code.replace('\'', "''");
            let note_esc = w.note.replace('\'', "''");
            out.push_str(&format!(
                "INSERT into wubi_words(word, code, priority, date_create, comment, user_init, user_modify, category_id)\n                    VALUES(\n                        '{word_esc}','{code_esc}',{prio},'{now}','{note_esc}', 3, 3, 1);\n"
            ));
        };
        if self.is_group_mode {
            for g in &self.groups {
                for w in &g.dict {
                    push_row(w, &mut out);
                }
            }
        } else {
            for w in &self.words {
                push_row(w, &mut out);
            }
        }
        out
    }

    pub fn get_word(&self, id: u64) -> Option<&Word> {
        if self.is_group_mode {
            for g in &self.groups {
                if let Some(w) = g.dict.iter().find(|w| w.id == id) {
                    return Some(w);
                }
            }
            None
        } else {
            self.words.iter().find(|w| w.id == id)
        }
    }

    pub fn add_group_before(&mut self, group_index: usize) -> u64 {
        let gid = self.last_group_index;
        self.last_group_index += 1;
        let idx = group_index.min(self.groups.len());
        self.groups.insert(
            idx,
            WordGroup {
                id: gid,
                group_name: String::new(),
                dict: Vec::new(),
            },
        );
        self.invalidate_indexes();
        gid
    }

    pub fn delete_group(&mut self, group_id: u64) {
        self.groups.retain(|g| g.id != group_id);
        self.invalidate_indexes();
    }

    pub fn rename_group(&mut self, group_id: u64, name: String) {
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == group_id) {
            g.group_name = name;
        }
    }

    pub fn move_group(&mut self, group_id: u64, direction: &str) -> bool {
        let Some(i) = self.groups.iter().position(|g| g.id == group_id) else {
            return false;
        };
        let ok = match direction {
            "up" if i > 0 => {
                self.groups.swap(i, i - 1);
                true
            }
            "down" if i + 1 < self.groups.len() => {
                self.groups.swap(i, i + 1);
                true
            }
            _ => false,
        };
        if ok {
            self.invalidate_indexes();
        }
        ok
    }

    /// Move group so it ends at `to_index`.
    pub fn reorder_group(&mut self, group_id: u64, to_index: usize) -> bool {
        let Some(from) = self.groups.iter().position(|g| g.id == group_id) else {
            return false;
        };
        if self.groups.is_empty() {
            return false;
        }
        let to = to_index.min(self.groups.len() - 1);
        if from == to {
            return false;
        }
        let item = self.groups.remove(from);
        self.groups.insert(to, item);
        self.invalidate_indexes();
        true
    }
}

pub fn search_same_code_in_all_dicts(
    rime_dir: &Path,
    files: &[FileNamePair],
    code: &str,
) -> Vec<SameCodeHit> {
    if code.is_empty() {
        return Vec::new();
    }
    let needle = format!("\t{code}");
    let finder = memmem::Finder::new(needle.as_bytes());
    let needle_len = needle.len();
    let mut results = Vec::new();

    for file in files {
        let path = rime_dir.join(&file.path);
        let Ok(content) = fs::read(&path) else {
            continue;
        };
        let Some(header_pos) = memmem::find(&content, b"...") else {
            continue;
        };
        let body_start = header_pos + 3;
        let len = content.len();
        let mut search_pos = body_start;

        while search_pos < len {
            let Some(rel) = finder.find(&content[search_pos..]) else {
                break;
            };
            let idx = search_pos + rel;
            let after_code = idx + needle_len;
            let next_byte = content.get(after_code).copied();
            if !matches!(next_byte, None | Some(b'\t') | Some(b'\n') | Some(b'\r')) {
                search_pos = after_code;
                continue;
            }
            let line_start = match memchr::memrchr(b'\n', &content[body_start..idx]) {
                Some(r) => body_start + r + 1,
                None => body_start,
            };
            if memchr(b'\t', &content[line_start..idx]).is_some() {
                search_pos = after_code;
                continue;
            }
            let raw_end = match memchr(b'\n', &content[after_code..]) {
                Some(r) => after_code + r,
                None => len,
            };
            let line_end = if raw_end > line_start && content[raw_end - 1] == b'\r' {
                raw_end - 1
            } else {
                raw_end
            };
            let word = String::from_utf8_lossy(&content[line_start..idx]).to_string();
            let mut priority = String::new();
            let mut note = String::new();
            if next_byte == Some(b'\t') && after_code + 1 <= line_end {
                let rest = &content[after_code + 1..line_end];
                match memchr(b'\t', rest) {
                    None => {
                        priority = String::from_utf8_lossy(rest).to_string();
                    }
                    Some(t3) => {
                        priority = String::from_utf8_lossy(&rest[..t3]).to_string();
                        let rest2 = &rest[t3 + 1..];
                        let n_slice = match memchr(b'\t', rest2) {
                            None => rest2,
                            Some(t4) => &rest2[..t4],
                        };
                        note = String::from_utf8_lossy(n_slice).to_string();
                    }
                }
            }
            results.push(SameCodeHit {
                id: format!("{}:{line_start}", file.path),
                word,
                code: code.to_string(),
                priority,
                note,
                origin: file.name.clone(),
                file_name: file.path.clone(),
            });
            search_pos = raw_end + 1;
        }
    }
    results
}
