//! 去重键纯函数（冻结口径）。逐字对齐 src/run_all.py:23-24 与 repository.py:15-21：
//! `job_key(company,title) = ((company or "").strip(), re.sub(r"\s+","",title or ""))`。

/// title_norm：移除所有空白字符（等价于 Python `re.sub(r"\s+", "", title)`）。
pub fn title_norm(title: &str) -> String {
    title.chars().filter(|c| !c.is_whitespace()).collect()
}

/// job_key：返回 (strip 后的 company, title_norm)。
/// 注意 Python `.strip()` 去首尾空白；Rust `trim()` 等价。
pub fn job_key(company: &str, title: &str) -> (String, String) {
    (company.trim().to_string(), title_norm(title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_and_norms() {
        assert_eq!(job_key("  Acme  ", "高级 工程师\n实习"), ("Acme".into(), "高级工程师实习".into()));
        assert_eq!(title_norm("a b\tc\nd"), "abcd");
    }
}
