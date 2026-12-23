//! The penalty a masked QR symbol scores; the encoder keeps the mask that scores least
//! (ui-components `qr-penalty.ts`; RC-QR-CODE-1.3).

const RUN_PENALTY: u32 = 3;
const BLOCK_PENALTY: u32 = 3;
const FINDER_PENALTY: u32 = 40;
const BALANCE_PENALTY: u32 = 10;

/// The lengths of the last seven runs along a line, newest first.
type RunHistory = [usize; 7];

/// How many finder-like patterns (dark, light, dark three times as long, light, dark, with four
/// light modules on one side) the newest runs complete.
fn count_finder_patterns(history: &RunHistory) -> u32 {
    let [before, unit, light, centre, light_after, dark_after, after] = *history;
    let core = unit > 0
        && light == unit
        && centre == unit * 3
        && light_after == unit
        && dark_after == unit;
    u32::from(core && before >= unit * 4 && after >= unit)
        + u32::from(core && after >= unit * 4 && before >= unit)
}

/// Records a finished run; the first run of a line counts the light quiet zone before it.
fn push_run(history: &mut RunHistory, length: usize, size: usize) {
    let length = if history[0] == 0 {
        length + size
    } else {
        length
    };
    history.rotate_right(1);
    history[0] = length;
}

/// The run and finder-like penalties of one line of modules.
fn score_line(line: impl ExactSizeIterator<Item = bool>) -> u32 {
    let size = line.len();
    let mut history: RunHistory = [0; 7];
    let mut score = 0;
    let mut color = false;
    let mut run = 0;
    for dark in line {
        if dark == color {
            run += 1;
            score += match run {
                5 => RUN_PENALTY,
                6.. => 1,
                _ => 0,
            };
            continue;
        }
        push_run(&mut history, run, size);
        if !color {
            score += count_finder_patterns(&history) * FINDER_PENALTY;
        }
        color = dark;
        run = 1;
    }
    // The line ends in the light quiet zone after it.
    if color {
        push_run(&mut history, run, size);
        run = 0;
    }
    push_run(&mut history, run + size, size);
    score + count_finder_patterns(&history) * FINDER_PENALTY
}

/// The penalty of 2×2 blocks of one color.
fn score_blocks(modules: &[Vec<bool>]) -> u32 {
    let mut score = 0;
    for [row, next] in modules.array_windows() {
        for (&[a, b], &[c, d]) in row.array_windows().zip(next.array_windows()) {
            if a == b && a == c && a == d {
                score += BLOCK_PENALTY;
            }
        }
    }
    score
}

/// The penalty of a dark share away from one half, in steps of five percent.
/// Exactly half dark scores one step below zero, as in ui-components.
fn score_balance(modules: &[Vec<bool>]) -> i64 {
    let total = modules.len() * modules.len();
    let dark: usize = modules
        .iter()
        .map(|row| row.iter().filter(|&&d| d).count())
        .sum();
    if total == 0 {
        return 0;
    }
    let away = (dark * 20).abs_diff(total * 10);
    let steps = i64::try_from(away.div_ceil(total)).unwrap_or(i64::MAX) - 1;
    steps * i64::from(BALANCE_PENALTY)
}

/// The total penalty of a symbol's modules: runs and finder-like patterns, blocks and balance.
pub(super) fn score_penalty(modules: &[Vec<bool>]) -> i64 {
    let size = modules.len();
    let rows: u32 = modules
        .iter()
        .map(|row| score_line(row.iter().copied()))
        .sum();
    let columns: u32 = (0..size)
        .map(|x| {
            score_line(
                modules
                    .iter()
                    .map(move |row| row.get(x).copied().unwrap_or_default()),
            )
        })
        .sum();
    i64::from(rows + columns + score_blocks(modules)) + score_balance(modules)
}
