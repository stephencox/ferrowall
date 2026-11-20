//! `/usr/bin/diff -u` as FreeBSD 15.1 runs it: libdiff (contrib/libdiff, from Game of
//! Trees) with `diff_config_myers_then_myers_divide`. The files split into lines (atoms);
//! forward Myers runs while its state fits in 4 MiB (both files together up to 511 lines),
//! otherwise Myers' divide and conquer splits on the middle snake and solves each side the
//! same way. The solved chunks are joined as libdiff joins them (a deletion always before
//! an insertion), and printed with three lines of context.
//!
//! Only the same algorithm gives the same hunks, so this is libdiff's, not a generic diff.

/// `diff_algo_config.permitted_state_size` for forward Myers: `1024 * 1024 * sizeof(int)`.
const PERMITTED_STATE_SIZE: usize = 1024 * 1024 * 4;

/// The lines of context around each change (`diff -u`).
const CONTEXT: usize = 3;

/// A run of atoms, by index into the whole file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    len: usize,
}

/// `struct diff_chunk`: a run of the left file against a run of the right one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Chunk {
    solved: bool,
    left_start: usize,
    left_count: usize,
    right_start: usize,
    right_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Empty,
    Minus,
    Plus,
    Same,
    Error,
}

impl Chunk {
    /// `diff_chunk_type()`.
    fn kind(&self) -> Kind {
        if self.left_count == 0 && self.right_count == 0 {
            Kind::Empty
        } else if !self.solved {
            Kind::Error
        } else if self.right_count == 0 {
            Kind::Minus
        } else if self.left_count == 0 {
            Kind::Plus
        } else if self.left_count == self.right_count {
            Kind::Same
        } else {
            Kind::Error
        }
    }
}

/// The algorithms of `myers_then_myers_divide`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Algo {
    /// `myers_then_myers_divide`: forward Myers, else the divide.
    Myers,
    /// `myers_divide`: the divide, each unsolved side again from the top.
    Divide,
    /// `diff_algo_none`.
    None,
}

impl Algo {
    fn fallback(self) -> Algo {
        match self {
            Algo::Myers => Algo::Divide,
            Algo::Divide | Algo::None => Algo::None,
        }
    }

    fn inner(self) -> Algo {
        match self {
            Algo::Divide => Algo::Myers,
            Algo::Myers | Algo::None => Algo::None,
        }
    }
}

enum Outcome {
    Ok,
    Fallback,
}

/// `struct diff_state`, over a section of the two files.
struct State<'a, 'r> {
    left_atoms: &'a [&'a [u8]],
    right_atoms: &'a [&'a [u8]],
    left: Span,
    right: Span,
    result: &'r mut Vec<Chunk>,
    temp: Vec<Chunk>,
}

impl State<'_, '_> {
    /// `diff_atom_same()` at section offsets.
    fn same(&self, x: usize, y: usize) -> bool {
        self.left_atoms[self.left.start + x] == self.right_atoms[self.right.start + y]
    }

    /// `diff_state_add_chunk()` at section offsets.
    fn add(
        &mut self,
        solved: bool,
        left: usize,
        left_count: usize,
        right: usize,
        right_count: usize,
    ) {
        let chunk = Chunk {
            solved,
            left_start: self.left.start + left,
            left_count,
            right_start: self.right.start + right,
            right_count,
        };
        if !solved || !self.temp.is_empty() {
            self.temp.push(chunk);
        } else {
            add_solved(self.result, chunk);
        }
    }
}

/// `diff_state_add_solved_chunk()`: chunks of a kind join the one before; a deletion after
/// an insertion goes before it (joining a deletion before that).
fn add_solved(result: &mut Vec<Chunk>, chunk: Chunk) {
    let new = chunk.kind();
    if new == Kind::Empty {
        return;
    }
    let last = result.last().map_or(Kind::Empty, Chunk::kind);
    if new == last {
        if let Some(last) = result.last_mut() {
            last.left_count += chunk.left_count;
            last.right_count += chunk.right_count;
        }
    } else if last == Kind::Plus && new == Kind::Minus {
        let len = result.len();
        let before = if len > 1 {
            result[len - 2].kind()
        } else {
            Kind::Empty
        };
        let (left_start, left_count) = if before == Kind::Minus {
            let joined = &mut result[len - 2];
            joined.left_count += chunk.left_count;
            joined.right_count += chunk.right_count;
            (joined.left_start, joined.left_count)
        } else {
            let right_start = result[len - 1].right_start;
            result.insert(
                len - 1,
                Chunk {
                    right_start,
                    ..chunk
                },
            );
            (chunk.left_start, chunk.left_count)
        };
        let plus = result.len() - 1;
        result[plus].left_start = left_start + left_count;
    } else {
        result.push(chunk);
    }
}

/// `diff_run_algo()`.
fn run(algo: Algo, state: &mut State, depth: usize) {
    if algo == Algo::None || depth == 0 || state.left.len == 0 || state.right.len == 0 {
        none(state);
        return;
    }
    state.temp.clear();
    let outcome = match algo {
        Algo::Myers => myers(state),
        Algo::Divide => divide(state),
        Algo::None => Outcome::Ok,
    };
    if matches!(outcome, Outcome::Fallback) {
        run(algo.fallback(), state, depth);
        return;
    }
    let temp = std::mem::take(&mut state.temp);
    for chunk in temp {
        if chunk.solved {
            add_solved(state.result, chunk);
            continue;
        }
        let mut inner = State {
            left_atoms: state.left_atoms,
            right_atoms: state.right_atoms,
            left: Span {
                start: chunk.left_start,
                len: chunk.left_count,
            },
            right: Span {
                start: chunk.right_start,
                len: chunk.right_count,
            },
            result: state.result,
            temp: Vec::new(),
        };
        run(algo.inner(), &mut inner, depth - 1);
    }
}

/// `diff_algo_none()`: the common start and end as equal chunks, the rest of the left as a
/// deletion and of the right as an insertion.
fn none(state: &mut State) {
    let (l_len, r_len) = (state.left.len, state.right.len);
    let mut start = 0;
    while start < l_len && start < r_len && state.same(start, start) {
        start += 1;
    }
    let mut end = 0;
    while end < l_len - start && end < r_len - start && state.same(l_len - 1 - end, r_len - 1 - end)
    {
        end += 1;
    }
    let (mut l, mut r) = (0, 0);
    if start > 0 {
        state.add(true, 0, start, 0, start);
        l += start;
        r += start;
    }
    if start + end < l_len {
        let count = l_len - start - end;
        state.add(true, l, count, r, 0);
        l += count;
    }
    if start + end < r_len {
        let count = r_len - start - end;
        state.add(true, l, 0, r, count);
        r += count;
    }
    if end > 0 {
        state.add(true, l, end, r, end);
    }
}

/// The diagonals' furthest x, indexed from `-reach` up.
struct Diagonals {
    reach: i64,
    x: Vec<i64>,
}

impl Diagonals {
    fn new(reach: i64) -> Diagonals {
        Diagonals {
            reach,
            x: vec![-1; usize::try_from(2 * reach + 1).unwrap_or(0)],
        }
    }

    fn at(&self, k: i64) -> i64 {
        usize::try_from(k + self.reach)
            .ok()
            .and_then(|at| self.x.get(at).copied())
            .unwrap_or(-1)
    }

    fn set(&mut self, k: i64, x: i64) {
        if let Some(slot) = usize::try_from(k + self.reach)
            .ok()
            .and_then(|at| self.x.get_mut(at))
        {
            *slot = x;
        }
    }
}

fn int(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn index(value: i64) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// `diff_algo_myers()`: forward Myers across the whole section, every round kept, then the
/// path backtracked and the chunks recorded along it.
fn myers(state: &mut State) -> Outcome {
    let (l_len, r_len) = (int(state.left.len), int(state.right.len));
    let max = state.left.len + state.right.len;
    let kd_len = 2 * max + 1;
    let fits = kd_len
        .checked_mul(kd_len)
        .and_then(|size| size.checked_mul(4))
        .is_some_and(|size| size <= PERMITTED_STATE_SIZE);
    if !fits {
        return Outcome::Fallback;
    }
    let reach = int(max) + 1;
    let mut columns: Vec<Diagonals> = Vec::new();
    let mut end: Option<(i64, i64)> = None;
    for d in 0..=int(max) {
        let mut column = Diagonals::new(reach);
        let mut k = d;
        while k >= -d {
            if k < -r_len || k > l_len {
                if k < 0 {
                    break;
                }
                k -= 2;
                continue;
            }
            let mut x = if d == 0 {
                0
            } else {
                let prev = &columns[index(d - 1)];
                if k > -d && (k == d || (k > -r_len && prev.at(k - 1) >= prev.at(k + 1))) {
                    prev.at(k - 1) + 1
                } else {
                    prev.at(k + 1)
                }
            };
            while x < l_len && x - k < r_len && state.same(index(x), index(x - k)) {
                x += 1;
            }
            column.set(k, x);
            if x == l_len && x - k == r_len {
                end = Some((d, k));
                break;
            }
            k -= 2;
        }
        columns.push(column);
        if end.is_some() {
            break;
        }
    }
    let Some((last_d, last_k)) = end else {
        return Outcome::Fallback;
    };
    // Backtrack: the position reached in each round, from the end to the start.
    let mut points = vec![(0, 0); index(last_d) + 1];
    let mut k = last_k;
    let mut d = last_d;
    loop {
        let x = columns[index(d)].at(k);
        let y = x - k;
        points[index(d)] = (x, y);
        if d == 0 {
            break;
        }
        let prev = &columns[index(d - 1)];
        if y == 0 || (x > 0 && prev.at(k - 1) >= prev.at(k + 1)) {
            k -= 1;
        } else {
            k += 1;
        }
        d -= 1;
    }
    // Forward again, recording the chunks.
    let (mut x, mut y) = (0, 0);
    for &(next_x, next_y) in &points {
        let (mut left, mut right) = (index(x), index(y));
        let mut left_len = index(next_x - x);
        let mut right_len = index(next_y - y);
        if left_len > 0 && right_len > 0 {
            if left_len == right_len + 1 {
                state.add(true, left, 1, right, 0);
                left += 1;
                left_len -= 1;
            } else if right_len == left_len + 1 {
                state.add(true, left, 0, right, 1);
                right += 1;
                right_len -= 1;
            } else if left_len != right_len {
                return Outcome::Fallback;
            }
            state.add(true, left, left_len, right, right_len);
        } else if left_len > 0 {
            state.add(true, left, left_len, right, 0);
        } else if right_len > 0 {
            state.add(true, left, 0, right, right_len);
        }
        x = next_x;
        y = next_y;
    }
    Outcome::Ok
}

/// The box a middle snake spans, at section offsets.
#[derive(Debug, Clone, Copy, Default)]
struct Snake {
    left_start: i64,
    left_end: i64,
    right_start: i64,
    right_end: i64,
}

/// `diff_divide_myers_forward()`: round `d` from the top left; with an odd delta, a path
/// reaching the backward one of round `d - 1` on its diagonal is the middle.
fn forward(state: &State, fwd: &mut Diagonals, bwd: &Diagonals, d: i64) -> Option<Snake> {
    let (l_len, r_len) = (int(state.left.len), int(state.right.len));
    let delta = r_len - l_len;
    let mut k = d;
    while k >= -d {
        if k < -r_len || k > l_len {
            if k < 0 {
                break;
            }
            k -= 2;
            continue;
        }
        let (prev_x, prev_y, mut x);
        if d == 0 {
            x = 0;
            prev_x = 0;
            prev_y = -k;
        } else if k > -d && (k == d || (k > -r_len && fwd.at(k - 1) >= fwd.at(k + 1))) {
            prev_x = fwd.at(k - 1);
            prev_y = prev_x - (k - 1);
            x = prev_x + 1;
        } else {
            prev_x = fwd.at(k + 1);
            prev_y = prev_x - (k + 1);
            x = prev_x;
        }
        let before_slide = x;
        while x < l_len && x - k < r_len && state.same(index(x), index(x - k)) {
            x += 1;
        }
        fwd.set(k, x);
        if delta & 1 != 0 {
            let c = k + delta;
            if c > -d && c < d && d > 0 {
                let backward_x = bwd.at(c);
                if x >= backward_x {
                    return Some(if before_slide != x {
                        Snake {
                            left_start: before_slide,
                            left_end: x,
                            right_start: before_slide - k,
                            right_end: x - k,
                        }
                    } else {
                        Snake {
                            left_start: prev_x,
                            left_end: x,
                            right_start: prev_y,
                            right_end: x - k,
                        }
                    });
                }
            }
        }
        k -= 2;
    }
    None
}

/// `diff_divide_myers_backward()`: round `d` from the bottom right (diagonal `c` is 0 at
/// the end); with an even delta, a path reaching the forward one of round `d` on its
/// diagonal is the middle.
fn backward(state: &State, fwd: &Diagonals, bwd: &mut Diagonals, d: i64) -> Option<Snake> {
    let (l_len, r_len) = (int(state.left.len), int(state.right.len));
    let delta = r_len - l_len;
    let y_of = |x: i64, c: i64| x - c + delta;
    let mut c = d;
    while c >= -d {
        if c < -l_len || c > r_len {
            if c < 0 {
                break;
            }
            c -= 2;
            continue;
        }
        let (prev_x, prev_y, mut x);
        if d == 0 {
            x = l_len;
            prev_x = x;
            prev_y = y_of(x, c);
        } else if c > -d && (c == d || (c > -l_len && bwd.at(c - 1) <= bwd.at(c + 1))) {
            prev_x = bwd.at(c - 1);
            prev_y = y_of(prev_x, c - 1);
            x = prev_x;
        } else {
            prev_x = bwd.at(c + 1);
            prev_y = y_of(prev_x, c + 1);
            x = prev_x - 1;
        }
        let before_slide = x;
        while x > 0 && y_of(x, c) > 0 && state.same(index(x - 1), index(y_of(x, c) - 1)) {
            x -= 1;
        }
        bwd.set(c, x);
        if delta & 1 == 0 {
            let k = c - delta;
            if k >= -d && k <= d {
                let forward_x = fwd.at(k);
                if forward_x >= x {
                    return Some(if before_slide != x {
                        Snake {
                            left_start: x,
                            left_end: before_slide,
                            right_start: y_of(x, c),
                            right_end: y_of(before_slide, c),
                        }
                    } else {
                        Snake {
                            left_start: x,
                            left_end: prev_x,
                            right_start: y_of(x, c),
                            right_end: prev_y,
                        }
                    });
                }
            }
        }
        c -= 2;
    }
    None
}

/// `diff_algo_myers_divide()`: the middle snake found, the sections before and after it
/// left unsolved (or solved, when one side is empty).
fn divide(state: &mut State) -> Outcome {
    let (l_len, r_len) = (state.left.len, state.right.len);
    let max = int(l_len + r_len);
    let mut fwd = Diagonals::new(max + 2);
    let mut bwd = Diagonals::new(max + 2);
    let mut snake = None;
    for d in 0..=max / 2 {
        snake = forward(state, &mut fwd, &bwd, d);
        if snake.is_some() {
            break;
        }
        snake = backward(state, &fwd, &mut bwd, d);
        if snake.is_some() {
            break;
        }
    }
    let Some(snake) = snake else {
        return Outcome::Fallback;
    };
    let section =
        |state: &mut State, left: usize, left_len: usize, right: usize, right_len: usize| {
            if left_len > 0 && right_len > 0 {
                state.add(false, left, left_len, right, right_len);
            } else if left_len > 0 {
                state.add(true, left, left_len, right, 0);
            } else if right_len > 0 {
                state.add(true, left, 0, right, right_len);
            }
        };
    let (ls, le, rs, re) = (
        index(snake.left_start),
        index(snake.left_end),
        index(snake.right_start),
        index(snake.right_end),
    );
    section(state, 0, ls, 0, rs);
    state.add(true, ls, le - ls, rs, re - rs);
    section(state, le, l_len - le, re, r_len - re);
    Outcome::Ok
}

/// libdiff's atoms: each line with its newline (the last may have none).
fn atomize(text: &[u8]) -> Vec<&[u8]> {
    let mut atoms = Vec::new();
    let mut start = 0;
    for (at, byte) in text.iter().enumerate() {
        if *byte == b'\n' {
            atoms.push(&text[start..=at]);
            start = at + 1;
        }
    }
    if start < text.len() {
        atoms.push(&text[start..]);
    }
    atoms
}

/// The chunks `diff_main()` gives for the two files.
fn chunks<'a>(left: &'a [&'a [u8]], right: &'a [&'a [u8]]) -> Vec<Chunk> {
    let mut result = Vec::new();
    let mut state = State {
        left_atoms: left,
        right_atoms: right,
        left: Span {
            start: 0,
            len: left.len(),
        },
        right: Span {
            start: 0,
            len: right.len(),
        },
        result: &mut result,
        temp: Vec::new(),
    };
    run(Algo::Myers, &mut state, usize::MAX);
    result
}

/// `struct diff_chunk_context`: the chunks a hunk prints and the lines it spans.
#[derive(Debug, Clone, Copy)]
struct Context {
    chunk: (usize, usize),
    left: (usize, usize),
    right: (usize, usize),
}

impl Context {
    /// `diff_chunk_context_get()`.
    fn of(chunks: &[Chunk], at: usize, left_len: usize, right_len: usize) -> Context {
        let chunk = chunks[at];
        Context {
            chunk: (at, at + 1),
            left: (
                chunk.left_start.saturating_sub(CONTEXT),
                left_len.min(chunk.left_start + chunk.left_count + CONTEXT),
            ),
            right: (
                chunk.right_start.saturating_sub(CONTEXT),
                right_len.min(chunk.right_start + chunk.right_count + CONTEXT),
            ),
        }
    }

    /// `diff_chunk_contexts_touch()`.
    fn touches(&self, other: &Context) -> bool {
        let touch = |a: (usize, usize), b: (usize, usize)| a.1 >= b.0 && a.0 <= b.1;
        touch(self.chunk, other.chunk)
            || touch(self.left, other.left)
            || touch(self.right, other.right)
    }

    /// `diff_chunk_contexts_merge()`.
    fn merge(&mut self, other: &Context) {
        let merge = |a: &mut (usize, usize), b: (usize, usize)| {
            a.0 = a.0.min(b.0);
            a.1 = a.1.max(b.1);
        };
        merge(&mut self.chunk, other.chunk);
        merge(&mut self.left, other.left);
        merge(&mut self.right, other.right);
    }
}

/// `diff_output_lines()`: each atom with its prefix, and diff's note after a last line
/// without its newline.
fn lines(out: &mut Vec<String>, prefix: &str, atoms: &[&[u8]]) {
    for atom in atoms {
        let text = String::from_utf8_lossy(atom);
        match text.strip_suffix('\n') {
            Some(line) => out.push(format!("{prefix}{line}")),
            None => {
                out.push(format!("{prefix}{text}"));
                out.push("\\ No newline at end of file".into());
            }
        }
    }
}

/// `output_unified_chunk()`: the hunk's header, the context before, its chunks, the
/// context after.
fn hunk(
    out: &mut Vec<String>,
    chunks: &[Chunk],
    context: &Context,
    left: &[&[u8]],
    right: &[&[u8]],
) {
    let (left_from, left_to) = context.left;
    let (right_from, right_to) = context.right;
    if left_from == left_to && right_from == right_to {
        return;
    }
    let start = |len: usize, from: usize, total: usize| {
        if total == 0 {
            0
        } else if len == 0 && from > 0 {
            from
        } else {
            from + 1
        }
    };
    let (left_len, right_len) = (left_to - left_from, right_to - right_from);
    let (ls, rs) = (
        start(left_len, left_from, left.len()),
        start(right_len, right_from, right.len()),
    );
    out.push(match (left_len, right_len) {
        (1, 1) => format!("@@ -{ls} +{rs} @@"),
        (1, _) => format!("@@ -{ls} +{rs},{right_len} @@"),
        (_, 1) => format!("@@ -{ls},{left_len} +{rs} @@"),
        _ => format!("@@ -{ls},{left_len} +{rs},{right_len} @@"),
    });
    let first = chunks[context.chunk.0].left_start;
    if left_from < first {
        lines(out, " ", &left[left_from..first]);
    }
    for chunk in &chunks[context.chunk.0..context.chunk.1] {
        let (prefix, atoms) = match (chunk.left_count, chunk.right_count) {
            (0, 0) => continue,
            (_, 0) => (
                "-",
                &left[chunk.left_start..chunk.left_start + chunk.left_count],
            ),
            (0, _) => (
                "+",
                &right[chunk.right_start..chunk.right_start + chunk.right_count],
            ),
            _ => (
                " ",
                &left[chunk.left_start..chunk.left_start + chunk.left_count],
            ),
        };
        lines(out, if chunk.solved { prefix } else { "?" }, atoms);
    }
    let last = chunks[context.chunk.1 - 1];
    let end = last.left_start + last.left_count;
    if left_to > end {
        lines(out, " ", &left[end..left_to]);
    }
}

/// `diff -u`'s hunks for `old` against `new`, one string per line without its newline;
/// nothing when they are the same. (The `---`/`+++` header lines are diff's own, from the
/// files' names and times.)
pub fn unified(old: &[u8], new: &[u8]) -> Vec<String> {
    let left = atomize(old);
    let right = atomize(new);
    let chunks = chunks(&left, &right);
    let mut out = Vec::new();
    let mut current: Option<Context> = None;
    for at in 0..chunks.len() {
        if !matches!(chunks[at].kind(), Kind::Minus | Kind::Plus) {
            continue;
        }
        let next = Context::of(&chunks, at, left.len(), right.len());
        match current.as_mut() {
            None => current = Some(next),
            Some(context) if context.touches(&next) => context.merge(&next),
            Some(context) => {
                hunk(&mut out, &chunks, context, &left, &right);
                current = Some(next);
            }
        }
    }
    if let Some(context) = current {
        hunk(&mut out, &chunks, &context, &left, &right);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::unified;
    use std::path::PathBuf;

    /// A recorded pair: its name, the two files, and diff's lines from the first hunk on.
    type Pair = (String, Vec<u8>, Vec<u8>, Vec<String>);

    fn recorded() -> Vec<Pair> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/diff");
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|entry| {
                entry
                    .file_name()
                    .to_str()?
                    .strip_suffix(".diff")
                    .map(str::to_string)
            })
            .collect();
        names.sort();
        names
            .into_iter()
            .map(|name| {
                let read = |ext: &str| std::fs::read(dir.join(format!("{name}.{ext}"))).unwrap();
                let printed = String::from_utf8(read("diff")).unwrap();
                // From the first hunk on: the `---`/`+++` lines carry the names and times.
                let hunks: Vec<String> = printed.lines().skip(2).map(str::to_string).collect();
                let (old, new) = (read("old"), read("new"));
                (name, old, new, hunks)
            })
            .collect()
    }

    #[test]
    fn unified_diff_matches_freebsd_diff_for_every_recorded_pair() {
        let pairs = recorded();
        assert_eq!(pairs.len(), 29);
        let mut failed = Vec::new();
        for (name, old, new, expected) in &pairs {
            let ours = unified(old, new);
            if &ours != expected {
                let first = ours
                    .iter()
                    .zip(expected)
                    .position(|(a, b)| a != b)
                    .unwrap_or(ours.len().min(expected.len()));
                failed.push(format!(
                    "{name}: line {first}: ours {:?} / diff {:?}",
                    ours.get(first),
                    expected.get(first)
                ));
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    #[test]
    fn identical_files_have_no_hunks() {
        assert!(unified(b"a\nb\n", b"a\nb\n").is_empty());
    }
}
