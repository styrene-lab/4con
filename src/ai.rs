use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::domain::{COLUMNS, Coordinate, Player, ROWS, Round, RoundResult};

const CENTER_ORDER: [usize; COLUMNS] = [3, 2, 4, 1, 5, 0, 6];
const WIN_SCORE: i32 = 1_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Difficulty(u8);

impl Difficulty {
    pub const MIN: u8 = 0;
    pub const MAX: u8 = 10;

    pub const fn new(value: u8) -> Self {
        Self(if value > Self::MAX { Self::MAX } else { value })
    }

    pub const fn value(self) -> u8 {
        self.0
    }

    pub fn increase(&mut self) {
        self.0 = self.0.saturating_add(1).min(Self::MAX);
    }

    pub fn decrease(&mut self) {
        self.0 = self.0.saturating_sub(1);
    }

    pub const fn search_depth(self) -> u8 {
        match self.0 {
            0..=3 => 0,
            4 => 2,
            5 => 3,
            6 => 4,
            7 => 5,
            8 => 6,
            9 => 8,
            _ => 10,
        }
    }

    const fn think_budget(self) -> Duration {
        Duration::from_millis(match self.0 {
            0..=3 => 0,
            4 => 10,
            5 => 20,
            6 => 35,
            7 => 60,
            8 => 100,
            9 => 180,
            _ => 300,
        })
    }
}

impl Default for Difficulty {
    fn default() -> Self {
        Self(5)
    }
}

pub fn choose_move(round: &Round, difficulty: Difficulty, variation: u64) -> Option<usize> {
    if round.result() != RoundResult::InProgress {
        return None;
    }
    let legal = legal_columns(round);
    if legal.is_empty() {
        return None;
    }
    if difficulty.value() == 0 {
        return Some(legal[variation_index(round, variation, legal.len())]);
    }
    if round.placed_count() == 0 && difficulty.value() >= 8 {
        return Some(3);
    }

    let player = round.active_player();
    if difficulty.value() >= 2
        && let Some(column) = legal
            .iter()
            .copied()
            .find(|column| is_winning_drop(round, *column, player))
    {
        return Some(column);
    }
    if difficulty.value() >= 3 {
        let opponent = player.other();
        if let Some(column) = legal
            .iter()
            .copied()
            .find(|column| is_winning_drop(round, *column, opponent))
        {
            return Some(column);
        }
    }

    let target_depth = difficulty.search_depth();
    if target_depth == 0 {
        let candidates = &legal[..legal.len().min(4)];
        return Some(candidates[variation_index(round, variation, candidates.len())]);
    }

    let deadline = Instant::now() + difficulty.think_budget();
    let mut table = HashMap::new();
    let mut completed_scores = legal
        .iter()
        .copied()
        .map(|column| (column, evaluate_after_move(round, column, player)))
        .collect::<Vec<_>>();

    for depth in 2..=target_depth {
        let mut scores = Vec::with_capacity(legal.len());
        let mut completed = true;
        for column in &legal {
            let mut child = round.clone();
            child.place(*column).expect("generated move is legal");
            let mut context = SearchContext {
                player,
                deadline,
                nodes: 0,
                table: &mut table,
            };
            match context.search(&child, depth - 1, -WIN_SCORE, WIN_SCORE) {
                Some(score) => scores.push((*column, score)),
                None => {
                    completed = false;
                    break;
                }
            }
        }
        if !completed {
            break;
        }
        completed_scores = scores;
    }

    completed_scores.sort_by(|left, right| {
        right
            .1
            .cmp(&left.1)
            .then_with(|| center_rank(left.0).cmp(&center_rank(right.0)))
    });
    let tolerance = match difficulty.value() {
        0..=5 => 30,
        6..=7 => 12,
        _ => 0,
    };
    let best = completed_scores[0].1;
    let eligible = completed_scores
        .iter()
        .take_while(|(_, score)| best - *score <= tolerance)
        .count();
    let selected = if eligible > 1 {
        variation_index(round, variation, eligible)
    } else {
        0
    };
    Some(completed_scores[selected].0)
}

fn legal_columns(round: &Round) -> Vec<usize> {
    CENTER_ORDER
        .into_iter()
        .filter(|column| !round.column_is_full(*column))
        .collect()
}

fn evaluate_after_move(round: &Round, column: usize, player: Player) -> i32 {
    let mut child = round.clone();
    child.place(column).expect("generated move is legal");
    evaluate(&child, player)
}

struct SearchContext<'a> {
    player: Player,
    deadline: Instant,
    nodes: u32,
    table: &'a mut HashMap<u128, Transposition>,
}

impl SearchContext<'_> {
    fn search(&mut self, round: &Round, depth: u8, mut alpha: i32, mut beta: i32) -> Option<i32> {
        self.nodes = self.nodes.wrapping_add(1);
        if self.nodes & 0x3ff == 0 && Instant::now() >= self.deadline {
            return None;
        }
        match round.result() {
            RoundResult::Won { winner, .. } => {
                return Some(if winner == self.player {
                    WIN_SCORE + i32::from(depth)
                } else {
                    -WIN_SCORE - i32::from(depth)
                });
            }
            RoundResult::Draw => return Some(0),
            RoundResult::InProgress if depth == 0 => return Some(evaluate(round, self.player)),
            RoundResult::InProgress => {}
        }

        let key = board_key(round);
        let original_alpha = alpha;
        let original_beta = beta;
        if let Some(entry) = self
            .table
            .get(&key)
            .copied()
            .filter(|entry| entry.depth >= depth)
        {
            match entry.bound {
                Bound::Exact => return Some(entry.score),
                Bound::Lower => alpha = alpha.max(entry.score),
                Bound::Upper => beta = beta.min(entry.score),
            }
            if alpha >= beta {
                return Some(entry.score);
            }
        }

        let maximizing = round.active_player() == self.player;
        let mut best = if maximizing { -WIN_SCORE } else { WIN_SCORE };
        for column in legal_columns(round) {
            let mut child = round.clone();
            child.place(column).expect("generated move is legal");
            let score = self.search(&child, depth - 1, alpha, beta)?;
            if maximizing {
                best = best.max(score);
                alpha = alpha.max(best);
            } else {
                best = best.min(score);
                beta = beta.min(best);
            }
            if alpha >= beta {
                break;
            }
        }

        let bound = if best <= original_alpha {
            Bound::Upper
        } else if best >= original_beta {
            Bound::Lower
        } else {
            Bound::Exact
        };
        self.table.insert(
            key,
            Transposition {
                depth,
                score: best,
                bound,
            },
        );
        Some(best)
    }
}

#[derive(Clone, Copy)]
struct Transposition {
    depth: u8,
    score: i32,
    bound: Bound,
}

#[derive(Clone, Copy)]
enum Bound {
    Exact,
    Lower,
    Upper,
}

fn evaluate(round: &Round, player: Player) -> i32 {
    let mut score = 0;
    for row in 0..ROWS {
        if round.cell(Coordinate { column: 3, row }) == Some(player) {
            score += 7;
        } else if round.cell(Coordinate { column: 3, row }) == Some(player.other()) {
            score -= 7;
        }
    }
    for column in 0..COLUMNS {
        for row in 0..ROWS {
            for (dc, dr) in [(1_isize, 0_isize), (0, 1), (1, 1), (1, -1)] {
                let end_column = column as isize + dc * 3;
                let end_row = row as isize + dr * 3;
                if !(0..COLUMNS as isize).contains(&end_column)
                    || !(0..ROWS as isize).contains(&end_row)
                {
                    continue;
                }
                let mut own = 0;
                let mut opposing = 0;
                for offset in 0..4 {
                    let coordinate = Coordinate {
                        column: (column as isize + dc * offset) as usize,
                        row: (row as isize + dr * offset) as usize,
                    };
                    match round.cell(coordinate) {
                        Some(cell) if cell == player => own += 1,
                        Some(_) => opposing += 1,
                        None => {}
                    }
                }
                score += window_score(own, opposing);
            }
        }
    }
    score
}

fn window_score(own: usize, opposing: usize) -> i32 {
    if own > 0 && opposing > 0 {
        return 0;
    }
    const WEIGHTS: [i32; 5] = [0, 1, 10, 80, WIN_SCORE];
    if own > 0 {
        WEIGHTS[own]
    } else {
        -WEIGHTS[opposing]
    }
}

fn is_winning_drop(round: &Round, column: usize, player: Player) -> bool {
    let Some(row) = round.next_open_row(column) else {
        return false;
    };
    let origin = Coordinate { column, row };
    [(1_isize, 0_isize), (0, 1), (1, 1), (1, -1)]
        .into_iter()
        .any(|(dc, dr)| {
            1 + count_direction(round, origin, player, dc, dr)
                + count_direction(round, origin, player, -dc, -dr)
                >= 4
        })
}

fn count_direction(
    round: &Round,
    origin: Coordinate,
    player: Player,
    dc: isize,
    dr: isize,
) -> usize {
    let mut count = 0;
    let mut column = origin.column as isize + dc;
    let mut row = origin.row as isize + dr;
    while (0..COLUMNS as isize).contains(&column)
        && (0..ROWS as isize).contains(&row)
        && round.cell(Coordinate {
            column: column as usize,
            row: row as usize,
        }) == Some(player)
    {
        count += 1;
        column += dc;
        row += dr;
    }
    count
}

fn board_key(round: &Round) -> u128 {
    let mut key = 0_u128;
    let mut shift = 0;
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let value = match round.cell(Coordinate { column, row }) {
                None => 0,
                Some(Player::Red) => 1,
                Some(Player::Yellow) => 2,
            };
            key |= value << shift;
            shift += 2;
        }
    }
    if round.active_player() == Player::Yellow {
        key |= 1 << 84;
    }
    key
}

fn variation_index(round: &Round, variation: u64, count: usize) -> usize {
    let mut value = variation ^ (board_key(round) as u64) ^ ((board_key(round) >> 64) as u64);
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^= value >> 31;
    value as usize % count
}

const fn center_rank(column: usize) -> usize {
    column.abs_diff(3)
}
