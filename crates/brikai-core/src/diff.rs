//! A small line diff, used to show the person exactly what a change does before they allow it.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub added: usize,
    pub removed: usize,
    /// Changed lines with a little context. `+` added, `-` removed, two spaces for context, `…` between hunks.
    pub text: String,
}

const CONTEXT: usize = 2;
const MAX_MIDDLE: usize = 2000;

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Same,
    Del,
    Add,
}

pub fn line_diff(old: &str, new: &str) -> Diff {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();

    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..].iter().rev().zip(b[prefix..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);

    let mut ops: Vec<(Op, &str)> = a[..prefix].iter().map(|l| (Op::Same, *l)).collect();
    if ma.len() > MAX_MIDDLE || mb.len() > MAX_MIDDLE {
        // Too large to align line by line: show the middle as replaced.
        ops.extend(ma.iter().map(|l| (Op::Del, *l)));
        ops.extend(mb.iter().map(|l| (Op::Add, *l)));
    } else {
        let (n, m) = (ma.len(), mb.len());
        let mut t = vec![0u32; (n + 1) * (m + 1)];
        let at = |i: usize, j: usize| i * (m + 1) + j;
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[at(i, j)] = if ma[i] == mb[j] { t[at(i + 1, j + 1)] + 1 } else { t[at(i + 1, j)].max(t[at(i, j + 1)]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && ma[i] == mb[j] {
                ops.push((Op::Same, ma[i]));
                i += 1;
                j += 1;
            } else if j < m && (i == n || t[at(i, j + 1)] >= t[at(i + 1, j)]) {
                ops.push((Op::Add, mb[j]));
                j += 1;
            } else {
                ops.push((Op::Del, ma[i]));
                i += 1;
            }
        }
    }
    ops.extend(a[a.len() - suffix..].iter().map(|l| (Op::Same, *l)));

    let added = ops.iter().filter(|(o, _)| *o == Op::Add).count();
    let removed = ops.iter().filter(|(o, _)| *o == Op::Del).count();

    // Keep changed lines and a little context around them.
    let mut keep = vec![false; ops.len()];
    for (i, (o, _)) in ops.iter().enumerate() {
        if *o != Op::Same {
            for k in i.saturating_sub(CONTEXT)..(i + CONTEXT + 1).min(ops.len()) {
                keep[k] = true;
            }
        }
    }
    let mut out = String::new();
    let mut gap = false;
    for (i, (o, l)) in ops.iter().enumerate() {
        if !keep[i] {
            gap = true;
            continue;
        }
        if gap && !out.is_empty() {
            out.push_str("…\n");
        }
        gap = false;
        out.push(match o {
            Op::Same => ' ',
            Op::Del => '-',
            Op::Add => '+',
        });
        out.push(' ');
        out.push_str(l);
        out.push('\n');
    }
    Diff { added, removed, text: out.trim_end_matches('\n').to_string() }
}

/// Everything in `text` shown as added, for a new script.
pub fn all_added(text: &str) -> Diff {
    line_diff("", text)
}
