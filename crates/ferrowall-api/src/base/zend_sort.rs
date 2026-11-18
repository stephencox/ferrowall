//! `Zend/zend_sort.c`: PHP's hybrid sort (insertion sort up to 16 elements, partitioning
//! above), ported comparison for comparison. PHP's array comparisons are not always
//! consistent (two arrays with different keys are each "greater" than the other), so the
//! order PHP produces depends on which comparisons its sort makes; only the same algorithm
//! gives the same order.

use std::cmp::Ordering;

/// `cmp(a, b) > 0`.
fn greater<T>(list: &[T], a: usize, b: usize, cmp: &mut impl FnMut(&T, &T) -> Ordering) -> bool {
    cmp(&list[a], &list[b]) == Ordering::Greater
}

fn sort_2<T>(list: &mut [T], a: usize, b: usize, cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    if greater(list, a, b, cmp) {
        list.swap(a, b);
    }
}

fn sort_3<T>(
    list: &mut [T],
    a: usize,
    b: usize,
    c: usize,
    cmp: &mut impl FnMut(&T, &T) -> Ordering,
) {
    if !greater(list, a, b, cmp) {
        if !greater(list, b, c, cmp) {
            return;
        }
        list.swap(b, c);
        if greater(list, a, b, cmp) {
            list.swap(a, b);
        }
        return;
    }
    if !greater(list, c, b, cmp) {
        list.swap(a, c);
        return;
    }
    list.swap(a, b);
    if greater(list, b, c, cmp) {
        list.swap(b, c);
    }
}

fn sort_4<T>(list: &mut [T], [a, b, c, d]: [usize; 4], cmp: &mut impl FnMut(&T, &T) -> Ordering) {
    sort_3(list, a, b, c, cmp);
    if greater(list, c, d, cmp) {
        list.swap(c, d);
        if greater(list, b, c, cmp) {
            list.swap(b, c);
            if greater(list, a, b, cmp) {
                list.swap(a, b);
            }
        }
    }
}

fn sort_5<T>(
    list: &mut [T],
    [a, b, c, d, e]: [usize; 5],
    cmp: &mut impl FnMut(&T, &T) -> Ordering,
) {
    sort_4(list, [a, b, c, d], cmp);
    if greater(list, d, e, cmp) {
        list.swap(d, e);
        if greater(list, c, d, cmp) {
            list.swap(c, d);
            if greater(list, b, c, cmp) {
                list.swap(b, c);
                if greater(list, a, b, cmp) {
                    list.swap(a, b);
                }
            }
        }
    }
}

/// Moves the element at `from` down to `to`, by swaps as `swp()` does.
fn rotate_down<T>(list: &mut [T], from: usize, to: usize) {
    let mut k = from;
    while k > to {
        list.swap(k, k - 1);
        k -= 1;
    }
}

/// `zend_insert_sort()` over `list[start..start + count]`.
fn insert_sort<T>(
    list: &mut [T],
    start: usize,
    count: usize,
    cmp: &mut impl FnMut(&T, &T) -> Ordering,
) {
    let s = start;
    match count {
        0 | 1 => {}
        2 => sort_2(list, s, s + 1, cmp),
        3 => sort_3(list, s, s + 1, s + 2, cmp),
        4 => sort_4(list, [s, s + 1, s + 2, s + 3], cmp),
        5 => sort_5(list, [s, s + 1, s + 2, s + 3, s + 4], cmp),
        _ => {
            let end = s + count;
            let sentry = s + 6;
            for i in s + 1..sentry {
                let mut j = i - 1;
                if !greater(list, j, i, cmp) {
                    continue;
                }
                while j != s {
                    j -= 1;
                    if !greater(list, j, i, cmp) {
                        j += 1;
                        break;
                    }
                }
                rotate_down(list, i, j);
            }
            for i in sentry..end {
                let mut j = i - 1;
                if !greater(list, j, i, cmp) {
                    continue;
                }
                loop {
                    j -= 2;
                    if !greater(list, j, i, cmp) {
                        j += 1;
                        if !greater(list, j, i, cmp) {
                            j += 1;
                        }
                        break;
                    }
                    if j == s {
                        break;
                    }
                    if j == s + 1 {
                        j -= 1;
                        if greater(list, i, j, cmp) {
                            j += 1;
                        }
                        break;
                    }
                }
                rotate_down(list, i, j);
            }
        }
    }
}

/// `zend_sort()`.
pub fn zend_sort<T>(list: &mut [T], mut cmp: impl FnMut(&T, &T) -> Ordering) {
    let count = list.len();
    sort_range(list, 0, count, &mut cmp);
}

/// `zend_sort()` over `list[base..base + count]`.
fn sort_range<T>(
    list: &mut [T],
    mut base: usize,
    mut count: usize,
    cmp: &mut impl FnMut(&T, &T) -> Ordering,
) {
    loop {
        if count <= 16 {
            insert_sort(list, base, count, cmp);
            return;
        }
        let start = base;
        let end = start + count;
        let offset = count >> 1;
        let pivot = start + offset;
        if count >> 10 != 0 {
            let delta = offset >> 1;
            sort_5(
                list,
                [start, start + delta, pivot, pivot + delta, end - 1],
                cmp,
            );
        } else {
            sort_3(list, start, pivot, end - 1, cmp);
        }
        list.swap(start + 1, pivot);
        let pivot = start + 1;
        let mut i = pivot + 1;
        let mut j = end - 1;
        'partition: loop {
            while greater(list, pivot, i, cmp) {
                i += 1;
                if i == j {
                    break 'partition;
                }
            }
            j -= 1;
            if j == i {
                break;
            }
            while greater(list, j, pivot, cmp) {
                j -= 1;
                if j == i {
                    break 'partition;
                }
            }
            list.swap(i, j);
            i += 1;
            if i == j {
                break;
            }
        }
        list.swap(pivot, i - 1);
        if (i - 1) - start < end - i {
            let left = i - start - 1;
            sort_range(list, start, left, cmp);
            base = i;
            count = end - i;
        } else {
            sort_range(list, i, end - i, cmp);
            count = i - start - 1;
        }
    }
}
