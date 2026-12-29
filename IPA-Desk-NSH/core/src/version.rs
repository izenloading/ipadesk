//! Comparing version numbers by value, so 16.10 is after 16.9.
use std::cmp::Ordering;

fn parts(s: &str) -> Option<Vec<u64>> {
    let mut parts = s.trim().split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u64>>>()?;
    while parts.last() == Some(&0) {
        parts.pop();
    }
    Some(parts)
}

/// `None` when either is not made of numbers and dots.
pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    Some(parts(a)?.cmp(&parts(b)?))
}

pub fn same(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || compare(a, b) == Some(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_not_text() {
        assert_eq!(compare("16.10", "16.9.1"), Some(Ordering::Greater));
        assert_eq!(compare("17", "17.0.0"), Some(Ordering::Equal));
        assert_eq!(compare("17.beta", "17"), None);
        assert!(same("2.3-b", "2.3-b") && !same("2.3-b", "2.3"));
    }
}
