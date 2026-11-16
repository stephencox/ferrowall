//! PHP string comparison helpers the model engine shares with the API.

use std::cmp::Ordering;

/// `strnatcasecmp`, as PHP's `strnatcmp_ex` with case folding.
pub fn strnatcasecmp(left: &str, right: &str) -> Ordering {
    let a = left.as_bytes();
    let b = right.as_bytes();
    if a.is_empty() || b.is_empty() {
        return a.len().cmp(&b.len());
    }
    let (mut i, mut j) = (0, 0);
    while i + 1 < a.len() && a[i] == b'0' && a[i + 1].is_ascii_digit() {
        i += 1;
    }
    while j + 1 < b.len() && b[j] == b'0' && b[j + 1].is_ascii_digit() {
        j += 1;
    }
    loop {
        while i < a.len() && a[i].is_ascii_whitespace() {
            i += 1;
        }
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        let ca = a.get(i).copied().unwrap_or(0);
        let cb = b.get(j).copied().unwrap_or(0);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let result = if ca == b'0' || cb == b'0' {
                compare_left(a, &mut i, b, &mut j)
            } else {
                compare_right(a, &mut i, b, &mut j)
            };
            if result != Ordering::Equal {
                return result;
            }
            match (i >= a.len(), j >= b.len()) {
                (true, true) => return Ordering::Equal,
                (true, false) => return Ordering::Less,
                (false, true) => return Ordering::Greater,
                _ => continue,
            }
        }
        match ca.to_ascii_uppercase().cmp(&cb.to_ascii_uppercase()) {
            Ordering::Equal => {}
            other => return other,
        }
        i += 1;
        j += 1;
        match (i >= a.len(), j >= b.len()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
    }
}

fn compare_right(a: &[u8], i: &mut usize, b: &[u8], j: &mut usize) -> Ordering {
    let mut bias = Ordering::Equal;
    loop {
        let da = a.get(*i).is_some_and(u8::is_ascii_digit);
        let db = b.get(*j).is_some_and(u8::is_ascii_digit);
        match (da, db) {
            (false, false) => return bias,
            (false, true) => return Ordering::Less,
            (true, false) => return Ordering::Greater,
            (true, true) => {
                if bias == Ordering::Equal {
                    bias = a[*i].cmp(&b[*j]);
                }
            }
        }
        *i += 1;
        *j += 1;
    }
}

fn compare_left(a: &[u8], i: &mut usize, b: &[u8], j: &mut usize) -> Ordering {
    loop {
        let da = a.get(*i).is_some_and(u8::is_ascii_digit);
        let db = b.get(*j).is_some_and(u8::is_ascii_digit);
        match (da, db) {
            (false, false) => return Ordering::Equal,
            (false, true) => return Ordering::Less,
            (true, false) => return Ordering::Greater,
            (true, true) => match a[*i].cmp(&b[*j]) {
                Ordering::Equal => {}
                other => return other,
            },
        }
        *i += 1;
        *j += 1;
    }
}

/// PHP's `zend_sort()` (Zend/zend_sort.c, PHP 8.5), the hybrid insertion
/// sort / quicksort behind `sort()`, `usort()` and friends. `greater(a, b)`
/// is `cmp(a, b) > 0`. It matters where a comparator never answers "equal"
/// (OPNsense's `usort(fn($a, $b) => $a < $b ? 1 : -1)`): the order of ties
/// then follows this algorithm exactly, not a stable sort.
pub fn zend_sort<T>(items: &mut [T], greater: &dyn Fn(&T, &T) -> bool) {
    let length = items.len();
    sort_range(items, 0, length, greater);
}

fn sort_range<T>(v: &mut [T], mut base: usize, mut count: usize, gt: &dyn Fn(&T, &T) -> bool) {
    loop {
        if count <= 16 {
            insert_sort(v, base, count, gt);
            return;
        }
        let start = base;
        let end = start + count;
        let offset = count >> 1;
        let pivot = start + offset;
        if count >> 10 != 0 {
            let delta = offset >> 1;
            sort5(v, [start, start + delta, pivot, pivot + delta, end - 1], gt);
        } else {
            sort3(v, start, pivot, end - 1, gt);
        }
        v.swap(start + 1, pivot);
        let pivot = start + 1;
        let mut i = pivot + 1;
        let mut j = end - 1;
        'partition: loop {
            while gt(&v[pivot], &v[i]) {
                i += 1;
                if i == j {
                    break 'partition;
                }
            }
            j -= 1;
            if j == i {
                break 'partition;
            }
            while gt(&v[j], &v[pivot]) {
                j -= 1;
                if j == i {
                    break 'partition;
                }
            }
            v.swap(i, j);
            i += 1;
            if i == j {
                break 'partition;
            }
        }
        v.swap(pivot, i - 1);
        if (i - 1) - start < end - i {
            sort_range(v, start, (i - start) - 1, gt);
            base = i;
            count = end - i;
        } else {
            sort_range(v, i, end - i, gt);
            count = (i - start) - 1;
        }
    }
}

fn sort2<T>(v: &mut [T], a: usize, b: usize, gt: &dyn Fn(&T, &T) -> bool) {
    if gt(&v[a], &v[b]) {
        v.swap(a, b);
    }
}

fn sort3<T>(v: &mut [T], a: usize, b: usize, c: usize, gt: &dyn Fn(&T, &T) -> bool) {
    if !gt(&v[a], &v[b]) {
        if !gt(&v[b], &v[c]) {
            return;
        }
        v.swap(b, c);
        if gt(&v[a], &v[b]) {
            v.swap(a, b);
        }
        return;
    }
    if !gt(&v[c], &v[b]) {
        v.swap(a, c);
        return;
    }
    v.swap(a, b);
    if gt(&v[b], &v[c]) {
        v.swap(b, c);
    }
}

fn sort4<T>(v: &mut [T], [a, b, c, d]: [usize; 4], gt: &dyn Fn(&T, &T) -> bool) {
    sort3(v, a, b, c, gt);
    if gt(&v[c], &v[d]) {
        v.swap(c, d);
        if gt(&v[b], &v[c]) {
            v.swap(b, c);
            if gt(&v[a], &v[b]) {
                v.swap(a, b);
            }
        }
    }
}

fn sort5<T>(v: &mut [T], [a, b, c, d, e]: [usize; 5], gt: &dyn Fn(&T, &T) -> bool) {
    sort4(v, [a, b, c, d], gt);
    if gt(&v[d], &v[e]) {
        v.swap(d, e);
        if gt(&v[c], &v[d]) {
            v.swap(c, d);
            if gt(&v[b], &v[c]) {
                v.swap(b, c);
                if gt(&v[a], &v[b]) {
                    v.swap(a, b);
                }
            }
        }
    }
}

fn insert_sort<T>(v: &mut [T], start: usize, count: usize, gt: &dyn Fn(&T, &T) -> bool) {
    match count {
        0 | 1 => {}
        2 => sort2(v, start, start + 1, gt),
        3 => sort3(v, start, start + 1, start + 2, gt),
        4 => sort4(v, [start, start + 1, start + 2, start + 3], gt),
        5 => sort5(v, [start, start + 1, start + 2, start + 3, start + 4], gt),
        _ => {
            let end = start + count;
            let sentry = start + 6;
            for i in start + 1..sentry {
                let mut j = i - 1;
                if !gt(&v[j], &v[i]) {
                    continue;
                }
                while j != start {
                    j -= 1;
                    if !gt(&v[j], &v[i]) {
                        j += 1;
                        break;
                    }
                }
                let mut k = i;
                while k > j {
                    v.swap(k, k - 1);
                    k -= 1;
                }
            }
            for i in sentry..end {
                let mut j = i - 1;
                if !gt(&v[j], &v[i]) {
                    continue;
                }
                loop {
                    j -= 2;
                    if !gt(&v[j], &v[i]) {
                        j += 1;
                        if !gt(&v[j], &v[i]) {
                            j += 1;
                        }
                        break;
                    }
                    if j == start {
                        break;
                    }
                    if j == start + 1 {
                        j -= 1;
                        if gt(&v[i], &v[j]) {
                            j += 1;
                        }
                        break;
                    }
                }
                let mut k = i;
                while k > j {
                    v.swap(k, k - 1);
                    k -= 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zend_sort_orders_ties_exactly_as_php_usort() {
        // PHP 8.5.8 on the 26.7 guest: usort() with BackupController's comparator
        // `($a['time'] < $b['time']) ? 1 : -1`, which never reports equal.
        let cases: serde_json::Value = serde_json::from_str(include_str!("usort-php85.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let times: Vec<f64> = case["times"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().parse().unwrap()).collect();
            let mut items: Vec<(usize, f64)> = times.into_iter().enumerate().collect();
            // cmp(a, b) > 0 exactly when a.time < b.time
            zend_sort(&mut items, &|a, b| a.1 < b.1);
            let order: Vec<u64> = items.iter().map(|(id, _)| *id as u64).collect();
            let expected: Vec<u64> = case["order"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
            assert_eq!(order, expected, "n = {}", case["n"]);
        }
    }
}
