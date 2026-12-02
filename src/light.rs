use serde::{Deserialize, Serialize};

/// 検索と一覧に使う軽量な索引。元の index-v2.json は 24〜76 MB あり、
/// 全体をメモリに載せると 400 MB を超える。検索に要る項目だけを別に保存する。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub source: String,
    pub package: String,
    pub name: String,
    pub summary: String,
    pub version_name: String,
    pub version_code: i64,
    pub size: u64,
    pub updated_ms: i64,
    pub license: String,
    pub source_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightIndex {
    pub source: String,
    pub fetched_ms: i64,
    pub entries: Vec<Entry>,
}

impl LightIndex {
    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| {
                e.package.to_lowercase().contains(&q)
                    || e.name.to_lowercase().contains(&q)
                    || e.summary.to_lowercase().contains(&q)
            })
            .collect();
        hits.sort_by(|a, b| {
            rank(a, &q)
                .cmp(&rank(b, &q))
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        if limit > 0 && hits.len() > limit {
            hits.truncate(limit);
        }
        hits.into_iter().cloned().collect()
    }

}

fn rank(e: &Entry, q: &str) -> u8 {
    let pkg = e.package.to_lowercase();
    let name = e.name.to_lowercase();
    if pkg == q || name == q {
        0
    } else if pkg.starts_with(q) || name.starts_with(q) {
        1
    } else if pkg.contains(q) {
        2
    } else if name.contains(q) {
        3
    } else {
        4
    }
}
