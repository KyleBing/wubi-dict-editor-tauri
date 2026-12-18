use ahash::AHashMap;

#[derive(Debug, Clone, Default)]
pub struct DictMap {
    pub character_map: AHashMap<String, String>,
    pub order: Vec<String>,
}

impl DictMap {
    pub fn load_from_dict_map_file(content: &str) -> Self {
        let mut map = AHashMap::new();
        let mut order = Vec::new();
        for raw_line in content.lines() {
            let line = raw_line.trim_end_matches('\r');
            if let Some((word, rest)) = line.split_once('\t') {
                let code = rest.split('\t').next().unwrap_or("");
                if !word.is_empty() && !code.is_empty() {
                    if !map.contains_key(word) {
                        order.push(word.to_string());
                    }
                    map.insert(word.to_string(), code.to_string());
                }
            }
        }
        Self {
            character_map: map,
            order,
        }
    }

    pub fn build_from_rime_dict(content: &str) -> Self {
        let mut map = AHashMap::new();
        let mut order = Vec::new();
        let body = match content.find("...") {
            Some(idx) => &content[idx + 3..],
            None => content,
        };
        for raw_line in body.lines() {
            let line = raw_line.trim_end_matches('\r');
            if let Some((word, rest)) = line.split_once('\t') {
                let code = rest.split('\t').next().unwrap_or("");
                if word.chars().count() == 1 && !code.is_empty() {
                    if code.len() >= 2 && !map.contains_key(word) {
                        order.push(word.to_string());
                        map.insert(word.to_string(), code.to_string());
                    }
                    let key = format!("{word}-{}", code.len());
                    if !map.contains_key(&key) {
                        order.push(key.clone());
                        map.insert(key, code.to_string());
                    }
                }
            }
        }
        Self {
            character_map: map,
            order,
        }
    }

    pub fn to_export_string(&self) -> String {
        let mut out = String::with_capacity(self.order.len() * 12);
        for k in &self.order {
            if let Some(v) = self.character_map.get(k) {
                out.push_str(k);
                out.push('\t');
                out.push_str(v);
                out.push('\n');
            }
        }
        out
    }

    pub fn decode_word_single(&self, key: &str) -> Option<&str> {
        self.character_map.get(key).map(|s| s.as_str())
    }

    pub fn decode_word(&self, word: &str) -> String {
        let mut chars: Vec<char> = word.chars().collect();
        if chars.len() <= 1 {
            return String::new();
        }
        if chars.len() > 4 {
            let last = *chars.last().unwrap();
            chars.truncate(3);
            chars.push(last);
        }
        let get_code = |ch: char| -> &str {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            self.character_map.get(s).map(|v| v.as_str()).unwrap_or("")
        };
        let take = |s: &str, n: usize| -> String { s.chars().take(n).collect() };
        match chars.len() {
            2 => format!("{}{}", take(get_code(chars[0]), 2), take(get_code(chars[1]), 2)),
            3 => format!(
                "{}{}{}",
                take(get_code(chars[0]), 1),
                take(get_code(chars[1]), 1),
                take(get_code(chars[2]), 2)
            ),
            4 => format!(
                "{}{}{}{}",
                take(get_code(chars[0]), 1),
                take(get_code(chars[1]), 1),
                take(get_code(chars[2]), 1),
                take(get_code(chars[3]), 1)
            ),
            _ => String::new(),
        }
    }
}
