use std::collections::HashMap;

pub const MAX_ALIGN_CELLS: usize = 1 << 20;

pub const MAX_ALIGN_DISTANCE: usize = 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Equal(u32, u32),
    Delete(u32),
    Insert(u32),
}

#[derive(Clone, Debug, Default)]
pub struct Alignment {
    pub steps: Vec<Step>,
    pub comparisons: u64,
    pub degraded: bool,
}

#[derive(Clone, Copy, Debug)]
enum Task {
    Align { left: (u32, u32), right: (u32, u32) },
    Equal(u32, u32),
}

#[must_use]
pub fn align(left: &[u128], right: &[u128], left_base: u32, right_base: u32) -> Alignment {
    let mut out = Alignment::default();
    let mut stack = vec![Task::Align {
        left: (0, u32::try_from(left.len()).unwrap_or(u32::MAX)),
        right: (0, u32::try_from(right.len()).unwrap_or(u32::MAX)),
    }];
    while let Some(task) = stack.pop() {
        match task {
            Task::Equal(li, ri) => out.steps.push(Step::Equal(left_base + li, right_base + ri)),
            Task::Align {
                left: (ls, le),
                right: (rs, re),
            } => {
                split(
                    left,
                    right,
                    (ls, le),
                    (rs, re),
                    left_base,
                    right_base,
                    &mut out,
                    &mut stack,
                );
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn split(
    left: &[u128],
    right: &[u128],
    (mut ls, mut le): (u32, u32),
    (mut rs, mut re): (u32, u32),
    left_base: u32,
    right_base: u32,
    out: &mut Alignment,
    stack: &mut Vec<Task>,
) {
    while ls < le && rs < re {
        out.comparisons += 1;
        if left[ls as usize] != right[rs as usize] {
            break;
        }
        out.steps.push(Step::Equal(left_base + ls, right_base + rs));
        ls += 1;
        rs += 1;
    }
    let mut suffix = Vec::new();
    while ls < le && rs < re {
        out.comparisons += 1;
        if left[le as usize - 1] != right[re as usize - 1] {
            break;
        }
        le -= 1;
        re -= 1;
        suffix.push(Task::Equal(le, re));
    }

    for task in &suffix {
        stack.push(*task);
    }

    if ls == le && rs == re {
        return;
    }
    if ls == le {
        out.steps
            .extend((rs..re).map(|index| Step::Insert(right_base + index)));
        return;
    }
    if rs == re {
        out.steps
            .extend((ls..le).map(|index| Step::Delete(left_base + index)));
        return;
    }

    let (anchors, common) = unique_anchors(
        &left[ls as usize..le as usize],
        &right[rs as usize..re as usize],
    );
    out.comparisons += u64::from(le - ls) + u64::from(re - rs);
    if common == 0 {
        emit_wholesale(out, (ls, le), (rs, re), left_base, right_base);
        return;
    }
    if !anchors.is_empty() {
        let mut tasks = Vec::with_capacity(anchors.len() * 2 + 1);
        let mut cursor = (ls, rs);
        for (li, ri) in &anchors {
            let (li, ri) = (ls + li, rs + ri);
            tasks.push(Task::Align {
                left: (cursor.0, li),
                right: (cursor.1, ri),
            });
            tasks.push(Task::Equal(li, ri));
            cursor = (li + 1, ri + 1);
        }
        tasks.push(Task::Align {
            left: (cursor.0, le),
            right: (cursor.1, re),
        });
        for task in tasks.into_iter().rev() {
            stack.push(task);
        }
        return;
    }

    let cells = (le - ls) as usize * (re - rs) as usize;
    if cells > MAX_ALIGN_CELLS {
        out.degraded = true;
        emit_wholesale(out, (ls, le), (rs, re), left_base, right_base);
        return;
    }
    match myers(
        &left[ls as usize..le as usize],
        &right[rs as usize..re as usize],
        out,
    ) {
        Some(steps) => {
            for step in steps {
                out.steps.push(match step {
                    Step::Equal(li, ri) => Step::Equal(left_base + ls + li, right_base + rs + ri),
                    Step::Delete(li) => Step::Delete(left_base + ls + li),
                    Step::Insert(ri) => Step::Insert(right_base + rs + ri),
                });
            }
        }
        None => {
            out.degraded = true;
            emit_wholesale(out, (ls, le), (rs, re), left_base, right_base);
        }
    }
}

fn emit_wholesale(
    out: &mut Alignment,
    (ls, le): (u32, u32),
    (rs, re): (u32, u32),
    left_base: u32,
    right_base: u32,
) {
    for index in ls..le {
        out.steps.push(Step::Delete(left_base + index));
    }
    for index in rs..re {
        out.steps.push(Step::Insert(right_base + index));
    }
}

fn unique_anchors(left: &[u128], right: &[u128]) -> (Vec<(u32, u32)>, usize) {
    let mut counts: HashMap<u128, (u32, u32, u32, u32)> = HashMap::new();
    for (index, key) in left.iter().enumerate() {
        let entry = counts.entry(*key).or_insert((0, 0, 0, 0));
        entry.0 += 1;
        entry.1 = u32::try_from(index).unwrap_or(u32::MAX);
    }
    for (index, key) in right.iter().enumerate() {
        let entry = counts.entry(*key).or_insert((0, 0, 0, 0));
        entry.2 += 1;
        entry.3 = u32::try_from(index).unwrap_or(u32::MAX);
    }
    let common = counts
        .values()
        .filter(|(left_count, _, right_count, _)| *left_count > 0 && *right_count > 0)
        .count();
    let mut pairs: Vec<(u32, u32)> = counts
        .values()
        .filter(|(left_count, _, right_count, _)| *left_count == 1 && *right_count == 1)
        .map(|(_, left_index, _, right_index)| (*left_index, *right_index))
        .collect();
    if pairs.is_empty() {
        return (pairs, common);
    }
    pairs.sort_unstable();

    let mut tails: Vec<usize> = Vec::new();
    let mut previous: Vec<Option<usize>> = vec![None; pairs.len()];
    for (position, (_, right_index)) in pairs.iter().enumerate() {
        let slot = tails.partition_point(|candidate| pairs[*candidate].1 < *right_index);
        previous[position] = slot.checked_sub(1).map(|index| tails[index]);
        if slot == tails.len() {
            tails.push(position);
        } else {
            tails[slot] = position;
        }
    }
    let mut chain = Vec::with_capacity(tails.len());
    let mut cursor = tails.last().copied();
    while let Some(position) = cursor {
        chain.push(pairs[position]);
        cursor = previous[position];
    }
    chain.reverse();
    (chain, common)
}

fn myers(left: &[u128], right: &[u128], out: &mut Alignment) -> Option<Vec<Step>> {
    let n = left.len();
    let m = right.len();
    let max = (n + m).min(MAX_ALIGN_DISTANCE);
    let offset = n + m + 1;
    let mut v = vec![0i64; 2 * (n + m) + 3];
    let mut trace: Vec<Vec<i64>> = Vec::new();
    for d in 0..=max {
        trace.push(v.clone());
        let d_i = d as i64;
        let mut k = -d_i;
        while k <= d_i {
            let index = (k + offset as i64) as usize;
            let mut x = if k == -d_i || (k != d_i && v[index - 1] < v[index + 1]) {
                v[index + 1]
            } else {
                v[index - 1] + 1
            };
            let mut y = x - k;
            while (x as usize) < n && (y as usize) < m {
                out.comparisons += 1;
                if left[x as usize] != right[y as usize] {
                    break;
                }
                x += 1;
                y += 1;
            }
            v[index] = x;
            if x as usize >= n && y as usize >= m {
                return Some(backtrack(&trace, left, right, offset));
            }
            k += 2;
        }
    }
    None
}

fn backtrack(trace: &[Vec<i64>], left: &[u128], right: &[u128], offset: usize) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut x = left.len() as i64;
    let mut y = right.len() as i64;
    for d in (0..trace.len()).rev() {
        let v = &trace[d];
        let d_i = d as i64;
        let k = x - y;
        let index = (k + offset as i64) as usize;
        let previous_k = if k == -d_i || (k != d_i && v[index - 1] < v[index + 1]) {
            k + 1
        } else {
            k - 1
        };
        let previous_index = (previous_k + offset as i64) as usize;
        let previous_x = v[previous_index];
        let previous_y = previous_x - previous_k;
        while x > previous_x && y > previous_y {
            x -= 1;
            y -= 1;
            steps.push(Step::Equal(x as u32, y as u32));
        }
        if d == 0 {
            break;
        }
        if x == previous_x {
            y -= 1;
            steps.push(Step::Insert(y as u32));
        } else {
            x -= 1;
            steps.push(Step::Delete(x as u32));
        }
    }
    steps.reverse();
    steps
}
