//! 词条可拆分分析：词条是否可由另外两个已存在词条组成，并检查拆分词是否为其编码首位。

use ahash::{AHashMap, AHashSet};
use serde::Serialize;
use std::fs;
use std::path::Path;

use crate::config::get_label_name_from_file_name;
use crate::dict::Dict;

/// 可扫描最短词长（词+字至少 3 字）
const MIN_SCAN_LEN: usize = 3;
const MIN_WORD_PART: usize = 2;

/// `twoWords` = 两段均 ≥2 字；`wordChar` = 一词（≥2）+ 一字
pub const SPLIT_KIND_TWO_WORDS: &str = "twoWords";
pub const SPLIT_KIND_WORD_CHAR: &str = "wordChar";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SplitKind {
    TwoWords,
    WordChar,
}

impl SplitKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::TwoWords => SPLIT_KIND_TWO_WORDS,
            Self::WordChar => SPLIT_KIND_WORD_CHAR,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompoundPart {
    pub word: String,
    pub code: String,
    /// 该词在其编码候选中是否排第一
    pub is_first: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompoundHit {
    pub word: String,
    pub code: String,
    pub file_name: String,
    pub origin: String,
    pub left: CompoundPart,
    pub right: CompoundPart,
    /// 0=无首位, 1=单侧首位, 2=双侧首位
    pub first_rank_score: u8,
    /// `twoWords` | `wordChar`
    pub split_kind: String,
    /// 本词在该编码候选中的名次（从 1 起；不在候选中为 0）
    pub same_code_rank: usize,
    /// 该编码候选总数（按词面去重）
    pub same_code_total: usize,
    /// 与本词同码的其它词面，按候选顺序
    pub same_code_words: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CompoundAnalysisReport {
    /// 参与分析的词库（主表 + import_tables，五笔）
    pub dict_files: Vec<String>,
    pub dict_labels: Vec<String>,
    /// 语料词条总数（去重前，含单字）
    pub corpus_entry_count: usize,
    /// 语料中不重复词面数
    pub corpus_word_count: usize,
    /// 被扫描的词条数（≥3 字）
    pub scanned_phrase_count: usize,
    /// 可拆分命中条数（同一词面可同时有两词 / 词+字两条）
    pub hit_count: usize,
    pub two_words_count: usize,
    pub word_char_count: usize,
    pub both_first_count: usize,
    pub one_first_count: usize,
    pub none_first_count: usize,
    /// 当前打开码表中的命中词面数（任一拆分方式）
    pub current_hit_count: usize,
    /// 当前打开码表命中里，编码存在其它词面的条数
    pub current_same_code_count: usize,
    /// 本次排除的分组名
    pub excluded_groups: Vec<String>,
    pub hits: Vec<CompoundHit>,
    /// 编码 → 候选词面（候选顺序，按词面去重）；仅分析过程使用
    #[serde(skip)]
    pub code_candidates: AHashMap<String, Vec<String>>,
}

struct CorpusEntry {
    word: String,
    code: String,
    priority: i64,
    seq: usize,
    file_name: String,
    group_name: String,
}

struct WordCodeInfo {
    code: String,
    is_first: bool,
    /// 优先选「是首位」的编码；同级取较短编码
    score: (i8, usize),
}

/// 从主词库 YAML 头解析 `import_tables` 列表（不含 `.dict.yaml` 后缀亦可）。
pub fn parse_import_tables(header: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    for raw in header.lines() {
        let line = raw.split('#').next().unwrap_or("").trim_end();
        let trimmed = line.trim();
        if !in_block {
            if trimmed.starts_with("import_tables:") {
                in_block = true;
                // 同行内联列表极少见，忽略
            }
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        // 下一项顶格非 `-` 的键结束块
        if !trimmed.starts_with('-') && trimmed.contains(':') && !line.starts_with(|c: char| c == ' ' || c == '\t')
        {
            break;
        }
        if !line.starts_with(|c: char| c == ' ' || c == '\t' || c == '-') {
            // 非缩进且非列表项 → 结束
            if trimmed.contains(':') {
                break;
            }
        }
        let Some(rest) = trimmed.strip_prefix('-') else {
            if trimmed.contains(':') {
                break;
            }
            continue;
        };
        let name = rest.trim().trim_matches(|c| c == '"' || c == '\'');
        if !name.is_empty() {
            out.push(name.to_string());
        }
    }
    out
}

fn to_dict_file_name(name: &str) -> String {
    let t = name.trim();
    if t.ends_with(".dict.yaml") {
        t.to_string()
    } else {
        format!("{t}.dict.yaml")
    }
}

/// 是否视为五笔词库（排除拼音 / 英文等）
pub fn is_wubi_dict_file(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    if !lower.contains(".dict.yaml") && !lower.contains("wubi") {
        // import 名可能无后缀
        let with = to_dict_file_name(file_name).to_ascii_lowercase();
        return is_wubi_dict_file(&with);
    }
    let base = lower.strip_suffix(".dict.yaml").unwrap_or(&lower);
    if base.contains("pinyin") || base.contains("english") || base.contains("emoji") {
        return false;
    }
    // 五笔方案词库通常带 wubi；也允许用户自定义名（已挂在主表 import_tables）
    true
}

fn collect_entries(dict: &Dict, file_name: &str, seq_base: &mut usize, out: &mut Vec<CorpusEntry>) {
    let push = |w: &crate::dict::Word, group_name: &str, seq: &mut usize, out: &mut Vec<CorpusEntry>| {
        if w.word.is_empty() || w.code.is_empty() {
            return;
        }
        out.push(CorpusEntry {
            word: w.word.clone(),
            code: w.code.clone(),
            priority: w.priority.trim().parse::<i64>().unwrap_or(0),
            seq: *seq,
            file_name: file_name.to_string(),
            group_name: group_name.to_string(),
        });
        *seq += 1;
    };
    if dict.is_group_mode {
        for g in &dict.groups {
            for w in &g.dict {
                push(w, &g.group_name, seq_base, out);
            }
        }
    } else {
        for w in &dict.words {
            push(w, "", seq_base, out);
        }
    }
}

/// 按 Rime 候选顺序排出每个编码的词面（同词面只保留最先出现的一条）。
fn build_code_candidates(
    entries: &[CorpusEntry],
    by_weight: bool,
) -> AHashMap<String, Vec<String>> {
    let mut by_code: AHashMap<&str, Vec<usize>> = AHashMap::new();
    for (i, e) in entries.iter().enumerate() {
        by_code.entry(e.code.as_str()).or_default().push(i);
    }
    let mut out: AHashMap<String, Vec<String>> = AHashMap::with_capacity(by_code.len());
    for (code, mut idxs) in by_code {
        if by_weight {
            idxs.sort_by(|&a, &b| {
                entries[b]
                    .priority
                    .cmp(&entries[a].priority)
                    .then_with(|| entries[a].seq.cmp(&entries[b].seq))
            });
        } else {
            idxs.sort_by(|&a, &b| entries[a].seq.cmp(&entries[b].seq));
        }
        let mut words = Vec::new();
        let mut seen = AHashSet::new();
        for i in idxs {
            if seen.insert(entries[i].word.as_str()) {
                words.push(entries[i].word.clone());
            }
        }
        out.insert(code.to_string(), words);
    }
    out
}

fn first_rank_from_candidates(
    candidates: &AHashMap<String, Vec<String>>,
) -> AHashMap<String, String> {
    let mut first_of_code = AHashMap::with_capacity(candidates.len());
    for (code, words) in candidates {
        if let Some(w) = words.first() {
            first_of_code.insert(code.clone(), w.clone());
        }
    }
    first_of_code
}

/// 查出 `word` 在 `code` 下的名次、候选总数，以及其它同码词面。
pub fn same_code_info(
    candidates: &AHashMap<String, Vec<String>>,
    code: &str,
    word: &str,
) -> (usize, usize, Vec<String>) {
    let Some(list) = candidates.get(code) else {
        return (0, 0, Vec::new());
    };
    let total = list.len();
    let rank = list
        .iter()
        .position(|w| w == word)
        .map(|i| i + 1)
        .unwrap_or(0);
    let others = list
        .iter()
        .filter(|w| w.as_str() != word)
        .cloned()
        .collect();
    (rank, total, others)
}

const SAME_CODE_LIST_CAP: usize = 12;

fn join_same_code_words(words: &[String]) -> String {
    if words.len() <= SAME_CODE_LIST_CAP {
        words.join("、")
    } else {
        format!(
            "{} 等{}",
            words[..SAME_CODE_LIST_CAP].join("、"),
            words.len()
        )
    }
}

/// 列表后缀：` · 无重码` 或 ` · #2/3 重码 甲、乙`
pub fn same_code_suffix(
    candidates: &AHashMap<String, Vec<String>>,
    code: &str,
    word: &str,
) -> String {
    let (rank, total, others) = same_code_info(candidates, code, word);
    if others.is_empty() {
        return " · 无重码".to_string();
    }
    let list = join_same_code_words(&others);
    if rank > 0 && total > 0 {
        format!(" · #{rank}/{total} 重码 {list}")
    } else {
        format!(" · 重码 {list}")
    }
}

fn build_word_code_index(
    entries: &[CorpusEntry],
    first_of_code: &AHashMap<String, String>,
) -> AHashMap<String, WordCodeInfo> {
    let mut map: AHashMap<String, WordCodeInfo> = AHashMap::new();
    for e in entries {
        let is_first = first_of_code
            .get(&e.code)
            .map(|w| w == &e.word)
            .unwrap_or(false);
        // 优先：是首位 > 非首位；同级更短编码
        let score = (if is_first { 0i8 } else { 1 }, e.code.len());
        let replace = match map.get(&e.word) {
            None => true,
            Some(prev) => score < prev.score,
        };
        if replace {
            map.insert(
                e.word.clone(),
                WordCodeInfo {
                    code: e.code.clone(),
                    is_first,
                    score,
                },
            );
        }
    }
    map
}

fn classify_split(left_len: usize, right_len: usize) -> Option<SplitKind> {
    if left_len >= MIN_WORD_PART && right_len >= MIN_WORD_PART {
        Some(SplitKind::TwoWords)
    } else if (left_len >= MIN_WORD_PART && right_len == 1)
        || (left_len == 1 && right_len >= MIN_WORD_PART)
    {
        Some(SplitKind::WordChar)
    } else {
        None
    }
}

fn best_split_of_kind(
    word: &str,
    word_index: &AHashMap<String, WordCodeInfo>,
    kind: SplitKind,
) -> Option<(CompoundPart, CompoundPart, u8)> {
    let chars: Vec<char> = word.chars().collect();
    let n = chars.len();
    let min_n = match kind {
        SplitKind::TwoWords => 4,
        SplitKind::WordChar => 3,
    };
    if n < min_n {
        return None;
    }
    let mut best: Option<(CompoundPart, CompoundPart, u8, i32)> = None;
    for i in 1..n {
        let left_len = i;
        let right_len = n - i;
        if classify_split(left_len, right_len) != Some(kind) {
            continue;
        }
        let left_s: String = chars[..i].iter().collect();
        let right_s: String = chars[i..].iter().collect();
        let (Some(li), Some(ri)) = (word_index.get(&left_s), word_index.get(&right_s)) else {
            continue;
        };
        let score = (u8::from(li.is_first)) + (u8::from(ri.is_first));
        // 更均衡的切分优先（差值越小越好）
        let balance = -((left_len as i32) - (right_len as i32)).abs();
        let left = CompoundPart {
            word: left_s,
            code: li.code.clone(),
            is_first: li.is_first,
        };
        let right = CompoundPart {
            word: right_s,
            code: ri.code.clone(),
            is_first: ri.is_first,
        };
        let better = match &best {
            None => true,
            Some((_, _, bs, bb)) => score > *bs || (score == *bs && balance > *bb),
        };
        if better {
            best = Some((left, right, score, balance));
        }
    }
    best.map(|(l, r, s, _)| (l, r, s))
}

/// 加载主词库及其 import_tables（仅五笔），构建语料并分析可拆分词条。
/// `current_dict`：当前打开码表（可含未保存修改），优先用于该文件的词条扫描与语料替换。
/// `main_dict_opt`：已缓存的主词库；`main_file_name`：配置中的主词库文件名。
/// `exclude_group_names`：这些分组内的词条不作为「被拆分对象」扫描（仍计入语料，供拆分部件存在性判断）。
pub fn analyze_compound_splits(
    rime_dir: &Path,
    main_file_name: &str,
    main_dict_opt: Option<&Dict>,
    current_dict: Option<&Dict>,
    exclude_group_names: &[String],
) -> Result<CompoundAnalysisReport, String> {
    let exclude: AHashSet<&str> = exclude_group_names
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let main_name = if main_file_name.is_empty() {
        "wubi86_jidian.dict.yaml"
    } else {
        main_file_name
    };

    // 解析主表头拿 import_tables
    let main_header = if let Some(d) = main_dict_opt.filter(|d| d.file_name == main_name) {
        d.header.clone()
    } else if let Some(d) = current_dict.filter(|d| d.file_name == main_name) {
        d.header.clone()
    } else {
        let path = rime_dir.join(main_name);
        let content = fs::read_to_string(&path).map_err(|e| format!("读取主词库失败: {e}"))?;
        let idx = content
            .find("...")
            .ok_or_else(|| "主词库格式错误，缺少 ...".to_string())?;
        content[..idx + 3].to_string()
    };

    let mut file_names: Vec<String> = Vec::new();
    file_names.push(main_name.to_string());
    for raw in parse_import_tables(&main_header) {
        let fname = to_dict_file_name(&raw);
        if !is_wubi_dict_file(&fname) {
            continue;
        }
        if !file_names.iter().any(|f| f == &fname) {
            file_names.push(fname);
        }
    }

    let mut entries: Vec<CorpusEntry> = Vec::new();
    let mut seq = 0usize;
    let mut by_weight = main_header.contains("sort: by_weight");
    let mut loaded_labels: Vec<String> = Vec::new();
    let mut loaded_files: AHashSet<String> = AHashSet::new();

    for fname in &file_names {
        // 优先用内存中的当前表 / 主表
        let live = current_dict
            .filter(|d| d.file_name == *fname)
            .or_else(|| main_dict_opt.filter(|d| d.file_name == *fname));
        if let Some(d) = live {
            if d.header.contains("sort: by_weight") {
                by_weight = true;
            }
            collect_entries(d, fname, &mut seq, &mut entries);
            loaded_labels.push(get_label_name_from_file_name(fname));
            loaded_files.insert(fname.clone());
            continue;
        }
        let path = rime_dir.join(fname);
        if !path.exists() {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        // 保留分组，以便按分组名排除分析对象
        let Ok(d) = Dict::parse_yaml(&content, fname, &path.to_string_lossy(), false) else {
            continue;
        };
        if d.header.contains("sort: by_weight") {
            by_weight = true;
        }
        collect_entries(&d, fname, &mut seq, &mut entries);
        loaded_labels.push(get_label_name_from_file_name(fname));
        loaded_files.insert(fname.clone());
    }

    let corpus_entry_count = entries.len();
    let mut code_candidates = build_code_candidates(&entries, by_weight);
    let word_index = {
        let first_of_code = first_rank_from_candidates(&code_candidates);
        build_word_code_index(&entries, &first_of_code)
    };
    let corpus_word_count = word_index.len();

    // 扫描语料中所有 ≥3 字词条（按词面去重；排除分组不占 seen，便于同词在其它组仍可被扫到）
    let mut seen_phrase: AHashSet<String> = AHashSet::new();
    let mut hits: Vec<CompoundHit> = Vec::new();
    let mut scanned = 0usize;
    let mut split_by_word: AHashMap<String, u8> = AHashMap::new();

    for e in &entries {
        let clen = e.word.chars().count();
        if clen < MIN_SCAN_LEN {
            continue;
        }
        if !e.group_name.is_empty() && exclude.contains(e.group_name.as_str()) {
            continue;
        }
        if !seen_phrase.insert(e.word.clone()) {
            continue;
        }
        scanned += 1;
        let mut best_any: Option<u8> = None;
        for kind in [SplitKind::TwoWords, SplitKind::WordChar] {
            let Some((left, right, score)) = best_split_of_kind(&e.word, &word_index, kind) else {
                continue;
            };
            best_any = Some(best_any.map_or(score, |b| b.max(score)));
            let (same_code_rank, same_code_total, same_code_words) =
                same_code_info(&code_candidates, &e.code, &e.word);
            hits.push(CompoundHit {
                word: e.word.clone(),
                code: e.code.clone(),
                file_name: e.file_name.clone(),
                origin: get_label_name_from_file_name(&e.file_name),
                left,
                right,
                first_rank_score: score,
                split_kind: kind.as_str().to_string(),
                same_code_rank,
                same_code_total,
                same_code_words,
            });
        }
        if let Some(score) = best_any {
            split_by_word.insert(e.word.clone(), score);
        }
    }

    // 当前表若不在语料词库中，仍并入候选，保证列表上的重码按当前表编码可查
    if let Some(d) = current_dict {
        if !loaded_files.contains(&d.file_name) {
            if d.header.contains("sort: by_weight") {
                by_weight = true;
            }
            collect_entries(d, &d.file_name, &mut seq, &mut entries);
            code_candidates = build_code_candidates(&entries, by_weight);
            for hit in &mut hits {
                let (rank, total, words) = same_code_info(&code_candidates, &hit.code, &hit.word);
                hit.same_code_rank = rank;
                hit.same_code_total = total;
                hit.same_code_words = words;
            }
        }
    }

    hits.sort_by(|a, b| {
        b.first_rank_score
            .cmp(&a.first_rank_score)
            .then_with(|| a.split_kind.cmp(&b.split_kind))
            .then_with(|| a.word.cmp(&b.word))
            .then_with(|| a.code.cmp(&b.code))
    });

    let two_words_count = hits
        .iter()
        .filter(|h| h.split_kind == SPLIT_KIND_TWO_WORDS)
        .count();
    let word_char_count = hits
        .iter()
        .filter(|h| h.split_kind == SPLIT_KIND_WORD_CHAR)
        .count();
    let both_first_count = hits.iter().filter(|h| h.first_rank_score == 2).count();
    let one_first_count = hits.iter().filter(|h| h.first_rank_score == 1).count();
    let none_first_count = hits.iter().filter(|h| h.first_rank_score == 0).count();

    // 当前打开码表中「词面可拆分」的条数，以及其中有重码的条数（跳过排除分组）
    let (current_hit_count, current_same_code_count) = match current_dict {
        None => (0, 0),
        Some(d) => {
            let mut n = 0usize;
            let mut same_n = 0usize;
            let mut seen = AHashSet::new();
            let mut count_word = |w: &crate::dict::Word| {
                if w.word.chars().count() < MIN_SCAN_LEN {
                    return;
                }
                if !seen.insert(w.word.clone()) {
                    return;
                }
                if split_by_word.contains_key(&w.word) {
                    n += 1;
                    let (_, _, others) = same_code_info(&code_candidates, &w.code, &w.word);
                    if !others.is_empty() {
                        same_n += 1;
                    }
                }
            };
            if d.is_group_mode {
                for g in &d.groups {
                    if exclude.contains(g.group_name.as_str()) {
                        continue;
                    }
                    for w in &g.dict {
                        count_word(w);
                    }
                }
            } else {
                for w in &d.words {
                    count_word(w);
                }
            }
            (n, same_n)
        }
    };

    let mut excluded_groups: Vec<String> = exclude.iter().map(|s| (*s).to_string()).collect();
    excluded_groups.sort();

    Ok(CompoundAnalysisReport {
        dict_files: file_names,
        dict_labels: loaded_labels,
        corpus_entry_count,
        corpus_word_count,
        scanned_phrase_count: scanned,
        hit_count: hits.len(),
        two_words_count,
        word_char_count,
        both_first_count,
        one_first_count,
        none_first_count,
        current_hit_count,
        current_same_code_count,
        excluded_groups,
        hits,
        code_candidates,
    })
}

/// 生成列表指示文案：`中国+人民 ★★` / `中国+人 ★`
pub fn compound_indicator(hit: &CompoundHit) -> String {
    let mark = match hit.first_rank_score {
        2 => " ★★",
        1 => " ★",
        _ => "",
    };
    let kind_tag = if hit.split_kind == SPLIT_KIND_WORD_CHAR {
        " ·字"
    } else {
        ""
    };
    format!("{}+{}{}{}", hit.left.word, hit.right.word, kind_tag, mark)
}

/// 按拆分方式筛选 hits；`split_kind` 为 `all` / 空 时不过滤。
pub fn filter_hits_by_kind<'a>(hits: &'a [CompoundHit], split_kind: &str) -> Vec<&'a CompoundHit> {
    let kind = split_kind.trim();
    if kind.is_empty() || kind == "all" {
        return hits.iter().collect();
    }
    hits.iter().filter(|h| h.split_kind == kind).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_import_tables() {
        let header = r#"---
name: wubi86_jidian
sort: by_weight
import_tables: # comment
  - wubi86_jidian_user
  - wubi86_jidian_extra               # 扩展
columns:
  - text
...
"#;
        let tables = parse_import_tables(header);
        assert_eq!(
            tables,
            vec!["wubi86_jidian_user".to_string(), "wubi86_jidian_extra".to_string()]
        );
    }

    #[test]
    fn test_is_wubi_dict_file() {
        assert!(is_wubi_dict_file("wubi86_jidian_user.dict.yaml"));
        assert!(is_wubi_dict_file("wubi86_jidian_extra"));
        assert!(!is_wubi_dict_file("pinyin_simp.dict.yaml"));
        assert!(!is_wubi_dict_file("wubi86_jidian_english.dict.yaml"));
    }

    #[test]
    fn test_best_split_kinds() {
        let mut idx = AHashMap::new();
        idx.insert(
            "中国".into(),
            WordCodeInfo {
                code: "kk".into(),
                is_first: true,
                score: (0, 2),
            },
        );
        idx.insert(
            "人民".into(),
            WordCodeInfo {
                code: "nw".into(),
                is_first: true,
                score: (0, 2),
            },
        );
        idx.insert(
            "人".into(),
            WordCodeInfo {
                code: "w".into(),
                is_first: true,
                score: (0, 1),
            },
        );
        idx.insert(
            "国人".into(),
            WordCodeInfo {
                code: "lw".into(),
                is_first: false,
                score: (1, 2),
            },
        );
        let (l, r, s) = best_split_of_kind("中国人民", &idx, SplitKind::TwoWords).unwrap();
        assert_eq!(l.word, "中国");
        assert_eq!(r.word, "人民");
        assert_eq!(s, 2);

        let (l2, r2, s2) = best_split_of_kind("中国人", &idx, SplitKind::WordChar).unwrap();
        assert_eq!(l2.word, "中国");
        assert_eq!(r2.word, "人");
        assert_eq!(s2, 2);
        assert!(best_split_of_kind("中国人", &idx, SplitKind::TwoWords).is_none());
    }

    #[test]
    fn test_same_code_suffix_caps_long_list() {
        let mut candidates = AHashMap::new();
        let mut words = vec!["主词".to_string()];
        for i in 0..14 {
            words.push(format!("重{i}"));
        }
        candidates.insert("abcd".into(), words);
        let suffix = same_code_suffix(&candidates, "abcd", "主词");
        assert!(suffix.starts_with(" · #1/15 重码 "));
        assert!(suffix.contains("等14"));
        assert!(!suffix.contains("重13"));
    }

    #[test]
    fn test_analyze_compound_with_temp_dicts() {
        let dir = std::env::temp_dir().join(format!(
            "wubi-compound-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let main = "---\nname: main\nsort: by_weight\nimport_tables:\n  - user\n...\n\
中\tk\t100\n\
国\tl\t100\n\
人\tw\t100\n\
民\tn\t100\n\
中国\tkk\t90\n\
人民\tnw\t80\n\
中国人民\tkknw\t50\n\
中华人民\tkknw\t40\n\
无法拆分词\tabcd\t10\n";
        let user = "---\nname: user\n...\n\
共和国\tddd\t20\n\
人民共和国\tnwddd\t10\n";
        fs::write(dir.join("main.dict.yaml"), main).unwrap();
        fs::write(dir.join("user.dict.yaml"), user).unwrap();

        let report = analyze_compound_splits(&dir, "main.dict.yaml", None, None, &[]).unwrap();
        assert!(report.dict_files.iter().any(|f| f == "main.dict.yaml"));
        assert!(report.dict_files.iter().any(|f| f == "user.dict.yaml"));
        assert!(report.hit_count >= 2);
        assert!(report.hits.iter().any(|h| h.word == "中国人民" && h.first_rank_score == 2));
        assert!(report.hits.iter().any(|h| h.word == "人民共和国"));
        assert!(!report.hits.iter().any(|h| h.word == "无法拆分词"));
        let hit = report
            .hits
            .iter()
            .find(|h| h.word == "中国人民")
            .expect("中国人民");
        assert_eq!(hit.same_code_rank, 1);
        assert_eq!(hit.same_code_total, 2);
        assert_eq!(hit.same_code_words, vec!["中华人民".to_string()]);
        assert_eq!(
            same_code_suffix(&report.code_candidates, "kknw", "中国人民"),
            " · #1/2 重码 中华人民"
        );
        assert_eq!(
            same_code_suffix(&report.code_candidates, "nwddd", "人民共和国"),
            " · 无重码"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_exclude_groups_from_scan() {
        let yaml = "---\nname: main\ndict_grouped: true\nsort: by_weight\n...\n\
## 常用\n\
中国\tkk\t90\n\
人民\tnw\t80\n\
中国人民\tkknw\t50\n\
## 成语\n\
一心一意\tggnn\t10\n\
一心\tgg\t20\n\
一意\tgn\t20\n";
        let dict = Dict::parse_yaml(yaml, "main.dict.yaml", "", false).unwrap();
        let dir = std::env::temp_dir().join(format!("wubi-compound-excl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let all = analyze_compound_splits(&dir, "main.dict.yaml", None, Some(&dict), &[]).unwrap();
        assert!(all.hits.iter().any(|h| h.word == "中国人民"));
        assert!(all.hits.iter().any(|h| h.word == "一心一意"));

        let excl = analyze_compound_splits(
            &dir,
            "main.dict.yaml",
            None,
            Some(&dict),
            &["成语".to_string()],
        )
        .unwrap();
        assert!(excl.hits.iter().any(|h| h.word == "中国人民"));
        assert!(!excl.hits.iter().any(|h| h.word == "一心一意"));
        assert_eq!(excl.excluded_groups, vec!["成语".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }
}
