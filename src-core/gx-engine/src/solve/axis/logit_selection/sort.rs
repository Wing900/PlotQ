//! CPython 3.12 run schedule and galloping comparisons for partially ordered keys.
//! Safe-Rust index implementation with an explicit comparison boundary.
use super::Key;

#[derive(Clone, Copy)]
struct Run {
    start: usize,
    length: usize,
    power: usize,
}

fn seek(
    values: &[usize],
    key: usize,
    hint: usize,
    right: bool,
    less: &impl Fn(usize, usize) -> bool,
) -> usize {
    let before = |v| if right { !less(key, v) } else { less(v, key) };
    let (mut low, mut high);
    let (mut last, mut step) = (0, 1_usize);
    if before(values[hint]) {
        let limit = values.len() - hint;
        while step < limit && before(values[hint + step]) {
            last = step;
            step = step.saturating_mul(2).saturating_add(1);
        }
        low = hint + last + 1;
        high = hint + step.min(limit);
    } else {
        let limit = hint + 1;
        while step < limit && !before(values[hint - step]) {
            last = step;
            step = step.saturating_mul(2).saturating_add(1);
        }
        low = hint + 1 - step.min(limit);
        high = hint - last;
    }
    while low < high {
        let middle = low + (high - low) / 2;
        if before(values[middle]) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

fn forward(
    a: &[usize],
    b: &[usize],
    less: impl Fn(usize, usize) -> bool,
    threshold: &mut usize,
) -> Vec<usize> {
    let mut output = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 1);
    output.push(b[0]);
    let mut gallop = *threshold;
    'merge: while i < a.len() && j < b.len() && a.len() - i > 1 {
        let (mut acount, mut bcount) = (0, 0);
        loop {
            if less(b[j], a[i]) {
                output.push(b[j]);
                j += 1;
                bcount += 1;
                acount = 0;
                if j == b.len() {
                    break 'merge;
                }
                if bcount >= gallop {
                    break;
                }
            } else {
                output.push(a[i]);
                i += 1;
                acount += 1;
                bcount = 0;
                if a.len() - i == 1 {
                    break 'merge;
                }
                if acount >= gallop {
                    break;
                }
            }
        }
        gallop += 1;
        loop {
            gallop = gallop.saturating_sub(1).max(1);
            *threshold = gallop;
            acount = seek(&a[i..], b[j], 0, true, &less);
            output.extend_from_slice(&a[i..i + acount]);
            i += acount;
            if a.len() - i <= 1 {
                break 'merge;
            }
            output.push(b[j]);
            j += 1;
            if j == b.len() {
                break 'merge;
            }
            bcount = seek(&b[j..], a[i], 0, false, &less);
            output.extend_from_slice(&b[j..j + bcount]);
            j += bcount;
            if j == b.len() {
                break 'merge;
            }
            output.push(a[i]);
            i += 1;
            if a.len() - i == 1 {
                break 'merge;
            }
            if acount < 7 && bcount < 7 {
                break;
            }
        }
        gallop += 1;
        *threshold = gallop;
    }
    if a.len() - i == 1 && j < b.len() {
        output.extend_from_slice(&b[j..]);
        output.push(a[i]);
    } else {
        output.extend_from_slice(&a[i..]);
        output.extend_from_slice(&b[j..]);
    }
    output
}

fn backward(
    a: &[usize],
    b: &[usize],
    less: impl Fn(usize, usize) -> bool,
    threshold: &mut usize,
) -> Vec<usize> {
    let mut output = vec![0; a.len() + b.len()];
    let (mut i, mut j, mut end) = (a.len() - 1, b.len(), output.len() - 1);
    output[end] = a[i];
    let mut gallop = *threshold;
    'merge: while i > 0 && j > 1 {
        let (mut acount, mut bcount) = (0, 0);
        loop {
            end -= 1;
            if less(b[j - 1], a[i - 1]) {
                i -= 1;
                output[end] = a[i];
                acount += 1;
                bcount = 0;
                if i == 0 {
                    break 'merge;
                }
                if acount >= gallop {
                    break;
                }
            } else {
                j -= 1;
                output[end] = b[j];
                bcount += 1;
                acount = 0;
                if j == 1 {
                    break 'merge;
                }
                if bcount >= gallop {
                    break;
                }
            }
        }
        gallop += 1;
        loop {
            gallop = gallop.saturating_sub(1).max(1);
            *threshold = gallop;
            acount = i - seek(&a[..i], b[j - 1], i - 1, true, &less);
            output[end - acount..end].copy_from_slice(&a[i - acount..i]);
            i -= acount;
            end -= acount;
            if i == 0 {
                break 'merge;
            }
            j -= 1;
            end -= 1;
            output[end] = b[j];
            if j == 1 {
                break 'merge;
            }
            bcount = j - seek(&b[..j], a[i - 1], j - 1, false, &less);
            output[end - bcount..end].copy_from_slice(&b[j - bcount..j]);
            j -= bcount;
            end -= bcount;
            if j <= 1 {
                break 'merge;
            }
            i -= 1;
            end -= 1;
            output[end] = a[i];
            if i == 0 {
                break 'merge;
            }
            if acount < 7 && bcount < 7 {
                break;
            }
        }
        gallop += 1;
        *threshold = gallop;
    }
    if j == 1 && i > 0 {
        output[1..i + 1].copy_from_slice(&a[..i]);
        output[0] = b[0];
    } else {
        output[..i].copy_from_slice(&a[..i]);
        output[i..i + j].copy_from_slice(&b[..j]);
    }
    output
}

fn merge(
    indices: &mut [usize],
    runs: &mut Vec<Run>,
    at: usize,
    less: &impl Fn(usize, usize) -> bool,
    threshold: &mut usize,
) {
    let first = runs[at];
    let second = runs.remove(at + 1);
    runs[at].length += second.length;
    let skip = seek(
        &indices[first.start..first.start + first.length],
        indices[second.start],
        0,
        true,
        &less,
    );
    let start = first.start + skip;
    let a_length = first.length - skip;
    if a_length == 0 {
        return;
    }
    let b_length = seek(
        &indices[second.start..second.start + second.length],
        indices[start + a_length - 1],
        second.length - 1,
        false,
        &less,
    );
    if b_length == 0 {
        return;
    }
    let result = if a_length <= b_length {
        forward(
            &indices[start..start + a_length],
            &indices[second.start..second.start + b_length],
            less,
            threshold,
        )
    } else {
        backward(
            &indices[start..start + a_length],
            &indices[second.start..second.start + b_length],
            less,
            threshold,
        )
    };
    indices[start..second.start + b_length].copy_from_slice(&result);
}

fn power(start: usize, left: usize, right: usize, total: usize) -> usize {
    let n = total as u128;
    let mut a = 2 * start as u128 + left as u128;
    let mut b = a + left as u128 + right as u128;
    let mut depth = 0;
    loop {
        depth += 1;
        if a >= n {
            a -= n;
            b -= n;
        } else if b >= n {
            return depth;
        }
        a *= 2;
        b *= 2;
    }
}

pub(super) fn sort(keys: &[Key]) -> Vec<usize> {
    sort_by(keys.len(), |a, b| keys[a].less(keys[b]))
}

pub(super) fn sort_by(count: usize, less: impl Fn(usize, usize) -> bool) -> Vec<usize> {
    let mut indices: Vec<_> = (0..count).collect();
    let mut minimum = count;
    let mut round = 0;
    while minimum >= 64 {
        round |= minimum & 1;
        minimum >>= 1;
    }
    minimum += round;
    let mut runs: Vec<Run> = Vec::new();
    let mut start = 0;
    let mut threshold = 7;
    while start < indices.len() {
        let mut length = 1;
        if start + 1 < indices.len() {
            let descending = less(indices[start + 1], indices[start]);
            length = 2;
            while start + length < indices.len()
                && less(indices[start + length], indices[start + length - 1]) == descending
            {
                length += 1;
            }
            if descending {
                indices[start..start + length].reverse();
            }
        }
        let target = minimum.min(indices.len() - start).max(length);
        for position in start + length..start + target {
            let pivot = indices[position];
            let (mut low, mut high) = (start, position);
            while low < high {
                let middle = low + (high - low) / 2;
                if less(pivot, indices[middle]) {
                    high = middle;
                } else {
                    low = middle + 1;
                }
            }
            indices[low..=position].rotate_right(1);
        }
        if let Some(last) = runs.last().copied() {
            let next_power = power(last.start, last.length, target, indices.len());
            while runs.len() > 1 && runs[runs.len() - 2].power > next_power {
                let at = runs.len() - 2;
                merge(&mut indices, &mut runs, at, &less, &mut threshold);
            }
            if let Some(last) = runs.last_mut() {
                last.power = next_power;
            }
        }
        runs.push(Run {
            start,
            length: target,
            power: 0,
        });
        start += target;
    }
    while runs.len() > 1 {
        let mut at = runs.len() - 2;
        if at > 0 && runs[at - 1].length < runs[at + 1].length {
            at -= 1;
        }
        merge(&mut indices, &mut runs, at, &less, &mut threshold);
    }
    indices
}
