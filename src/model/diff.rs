//! Line diff statistics and unified hunks.
//!
//! The tool card only needs `+added / −removed` and the first changed line, but
//! the same LCS drives a compact unified diff for the inspect view.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffOp {
    Context,
    Add,
    Delete,
}

#[derive(Debug, Clone)]
pub struct DiffLine {
    pub op: DiffOp,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffStats {
    pub added: u32,
    pub removed: u32,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

pub fn diff_lines(before: &str, after: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = if before.is_empty() {
        Vec::new()
    } else {
        before.split('\n').collect()
    };
    let b: Vec<&str> = if after.is_empty() {
        Vec::new()
    } else {
        after.split('\n').collect()
    };

    let mut start = 0;
    while start < a.len() && start < b.len() && a[start] == b[start] {
        start += 1;
    }
    let mut end_a = a.len();
    let mut end_b = b.len();
    while end_a > start && end_b > start && a[end_a - 1] == b[end_b - 1] {
        end_a -= 1;
        end_b -= 1;
    }
    let x = &a[start..end_a];
    let y = &b[start..end_b];
    let mut ops: Vec<DiffLine> = a[..start]
        .iter()
        .map(|text| DiffLine {
            op: DiffOp::Context,
            text: (*text).to_string(),
        })
        .collect();

    if x.len() * y.len() > 2_000_000 {
        for text in x {
            ops.push(DiffLine {
                op: DiffOp::Delete,
                text: (*text).to_string(),
            });
        }
        for text in y {
            ops.push(DiffLine {
                op: DiffOp::Add,
                text: (*text).to_string(),
            });
        }
    } else {
        let width = y.len() + 1;
        let mut table = vec![0u32; (x.len() + 1) * width];
        for i in (0..x.len()).rev() {
            for j in (0..y.len()).rev() {
                table[i * width + j] = if x[i] == y[j] {
                    table[(i + 1) * width + j + 1] + 1
                } else {
                    table[(i + 1) * width + j].max(table[i * width + j + 1])
                };
            }
        }
        let mut i = 0;
        let mut j = 0;
        while i < x.len() && j < y.len() {
            if x[i] == y[j] {
                ops.push(DiffLine {
                    op: DiffOp::Context,
                    text: x[i].to_string(),
                });
                i += 1;
                j += 1;
            } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
                ops.push(DiffLine {
                    op: DiffOp::Delete,
                    text: x[i].to_string(),
                });
                i += 1;
            } else {
                ops.push(DiffLine {
                    op: DiffOp::Add,
                    text: y[j].to_string(),
                });
                j += 1;
            }
        }
        while i < x.len() {
            ops.push(DiffLine {
                op: DiffOp::Delete,
                text: x[i].to_string(),
            });
            i += 1;
        }
        while j < y.len() {
            ops.push(DiffLine {
                op: DiffOp::Add,
                text: y[j].to_string(),
            });
            j += 1;
        }
    }
    for text in &a[end_a..] {
        ops.push(DiffLine {
            op: DiffOp::Context,
            text: (*text).to_string(),
        });
    }
    ops
}

pub fn diff_stats(ops: &[DiffLine]) -> DiffStats {
    let mut stats = DiffStats::default();
    let mut line = 0u32;
    for op in ops {
        match op.op {
            DiffOp::Add => {
                stats.added += 1;
                if stats.line.is_none() {
                    stats.line = Some(line + 1);
                }
            }
            DiffOp::Delete => {
                stats.removed += 1;
                if stats.line.is_none() {
                    stats.line = Some(line + 1);
                }
            }
            DiffOp::Context => line += 1,
        }
    }
    stats
}

/// Compute stats directly from the before/after pair.
pub fn stats_for(before: &str, after: &str) -> DiffStats {
    diff_stats(&diff_lines(before, after))
}

/// Render a compact unified diff, trimming long unchanged runs to `context`
/// lines around each change.
pub fn unified(before: &str, after: &str, context: usize) -> String {
    let ops = diff_lines(before, after);
    let mut keep = vec![false; ops.len()];
    for (index, op) in ops.iter().enumerate() {
        if op.op != DiffOp::Context {
            let from = index.saturating_sub(context);
            let to = (index + context + 1).min(ops.len());
            for slot in keep.iter_mut().take(to).skip(from) {
                *slot = true;
            }
        }
    }

    let mut out = String::new();
    let mut old_line = 1usize;
    let mut new_line = 1usize;
    let mut in_hunk = false;
    let mut index = 0;
    while index < ops.len() {
        if !keep[index] {
            match ops[index].op {
                DiffOp::Context => {
                    old_line += 1;
                    new_line += 1;
                }
                DiffOp::Delete => old_line += 1,
                DiffOp::Add => new_line += 1,
            }
            index += 1;
            continue;
        }
        if !in_hunk {
            let mut old_count = 0;
            let mut new_count = 0;
            let mut cursor = index;
            while cursor < ops.len() && keep[cursor] {
                match ops[cursor].op {
                    DiffOp::Context => {
                        old_count += 1;
                        new_count += 1;
                    }
                    DiffOp::Delete => old_count += 1,
                    DiffOp::Add => new_count += 1,
                }
                cursor += 1;
            }
            out.push_str(&format!(
                "@@ -{old_line},{old_count} +{new_line},{new_count} @@\n"
            ));
            in_hunk = true;
        }
        let op = &ops[index];
        match op.op {
            DiffOp::Context => {
                out.push(' ');
                out.push_str(&op.text);
                out.push('\n');
                old_line += 1;
                new_line += 1;
            }
            DiffOp::Delete => {
                out.push('-');
                out.push_str(&op.text);
                out.push('\n');
                old_line += 1;
            }
            DiffOp::Add => {
                out.push('+');
                out.push_str(&op.text);
                out.push('\n');
                new_line += 1;
            }
        }
        index += 1;
        if index < ops.len() && !keep[index] {
            in_hunk = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_added_and_removed() {
        let stats = stats_for("a\nb\nc", "a\nB\nc\nd");
        assert_eq!(stats.added, 2);
        assert_eq!(stats.removed, 1);
        assert_eq!(stats.line, Some(2));
    }

    #[test]
    fn identical_files_are_empty() {
        let stats = stats_for("same\ntext", "same\ntext");
        assert_eq!(stats, DiffStats::default());
        assert!(unified("same\ntext", "same\ntext", 3).is_empty());
    }

    #[test]
    fn unified_has_hunk_header() {
        let text = unified("one\ntwo\nthree", "one\nTWO\nthree", 1);
        assert!(text.contains("@@ -1,3 +1,3 @@"));
        assert!(text.contains("-two"));
        assert!(text.contains("+TWO"));
    }
}
