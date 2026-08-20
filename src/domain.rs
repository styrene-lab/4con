use std::fmt;

pub const COLUMNS: usize = 7;
pub const ROWS: usize = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Player {
    Red,
    Yellow,
}

impl Player {
    pub const fn other(self) -> Self {
        match self {
            Self::Red => Self::Yellow,
            Self::Yellow => Self::Red,
        }
    }

    const fn score_index(self) -> usize {
        match self {
            Self::Red => 0,
            Self::Yellow => 1,
        }
    }
}

impl fmt::Display for Player {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Red => formatter.write_str("Red"),
            Self::Yellow => formatter.write_str("Yellow"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Coordinate {
    pub column: usize,
    pub row: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoundResult {
    InProgress,
    Won {
        winner: Player,
        line: [Coordinate; 4],
    },
    Draw,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlacementError {
    ColumnOutOfRange,
    ColumnFull,
    RoundComplete,
}

impl fmt::Display for PlacementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ColumnOutOfRange => formatter.write_str("That column is outside the board"),
            Self::ColumnFull => formatter.write_str("That column is full"),
            Self::RoundComplete => formatter.write_str("The round is already complete"),
        }
    }
}

impl std::error::Error for PlacementError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Placement {
    pub player: Player,
    pub coordinate: Coordinate,
    pub result: RoundResult,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Round {
    board: [[Option<Player>; ROWS]; COLUMNS],
    active_player: Player,
    result: RoundResult,
    placed_count: usize,
}

impl Default for Round {
    fn default() -> Self {
        Self::new()
    }
}

impl Round {
    pub const fn new() -> Self {
        Self {
            board: [[None; ROWS]; COLUMNS],
            active_player: Player::Red,
            result: RoundResult::InProgress,
            placed_count: 0,
        }
    }

    pub const fn active_player(&self) -> Player {
        self.active_player
    }

    pub const fn result(&self) -> RoundResult {
        self.result
    }

    pub const fn placed_count(&self) -> usize {
        self.placed_count
    }

    pub fn cell(&self, coordinate: Coordinate) -> Option<Player> {
        self.board
            .get(coordinate.column)
            .and_then(|column| column.get(coordinate.row))
            .copied()
            .flatten()
    }

    pub fn column_is_full(&self, column: usize) -> bool {
        self.board
            .get(column)
            .is_none_or(|cells| cells[ROWS - 1].is_some())
    }

    pub fn next_open_row(&self, column: usize) -> Option<usize> {
        self.board.get(column)?.iter().position(Option::is_none)
    }

    pub fn place(&mut self, column: usize) -> Result<Placement, PlacementError> {
        if self.result != RoundResult::InProgress {
            return Err(PlacementError::RoundComplete);
        }

        let cells = self
            .board
            .get_mut(column)
            .ok_or(PlacementError::ColumnOutOfRange)?;
        let row = cells
            .iter()
            .position(Option::is_none)
            .ok_or(PlacementError::ColumnFull)?;
        let player = self.active_player;
        cells[row] = Some(player);
        self.placed_count += 1;

        let coordinate = Coordinate { column, row };
        self.result = if let Some(line) = self.winning_line(coordinate, player) {
            RoundResult::Won {
                winner: player,
                line,
            }
        } else if self.placed_count == COLUMNS * ROWS {
            RoundResult::Draw
        } else {
            self.active_player = player.other();
            RoundResult::InProgress
        };

        Ok(Placement {
            player,
            coordinate,
            result: self.result,
        })
    }

    fn winning_line(&self, origin: Coordinate, player: Player) -> Option<[Coordinate; 4]> {
        const AXES: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];

        for (column_step, row_step) in AXES {
            let mut line = Vec::with_capacity(7);
            self.collect_direction(origin, player, -column_step, -row_step, &mut line);
            line.reverse();
            let origin_index = line.len();
            line.push(origin);
            self.collect_direction(origin, player, column_step, row_step, &mut line);

            if line.len() >= 4 {
                let start = origin_index.saturating_sub(3).min(line.len() - 4);
                return line[start..start + 4].try_into().ok();
            }
        }

        None
    }

    fn collect_direction(
        &self,
        origin: Coordinate,
        player: Player,
        column_step: isize,
        row_step: isize,
        output: &mut Vec<Coordinate>,
    ) {
        let mut column = origin.column as isize + column_step;
        let mut row = origin.row as isize + row_step;

        while column >= 0
            && column < COLUMNS as isize
            && row >= 0
            && row < ROWS as isize
            && self.board[column as usize][row as usize] == Some(player)
        {
            output.push(Coordinate {
                column: column as usize,
                row: row as usize,
            });
            column += column_step;
            row += row_step;
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Match {
    round: Round,
    scores: [u32; 2],
}

impl Match {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn round(&self) -> &Round {
        &self.round
    }

    pub const fn score(&self, player: Player) -> u32 {
        self.scores[player.score_index()]
    }

    pub fn has_progress(&self) -> bool {
        self.round.placed_count() > 0 || self.scores != [0, 0]
    }

    pub fn place(&mut self, column: usize) -> Result<Placement, PlacementError> {
        let placement = self.round.place(column)?;
        if let RoundResult::Won { winner, .. } = placement.result {
            self.scores[winner.score_index()] += 1;
        }
        Ok(placement)
    }

    pub fn new_round(&mut self) {
        self.round = Round::new();
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_non_winning_board_is_a_draw() {
        // Each column has alternating pairs, offset by column, so no axis has four.
        let board = [
            [
                Player::Red,
                Player::Red,
                Player::Yellow,
                Player::Yellow,
                Player::Red,
                Player::Red,
            ],
            [
                Player::Yellow,
                Player::Yellow,
                Player::Red,
                Player::Red,
                Player::Yellow,
                Player::Yellow,
            ],
            [
                Player::Red,
                Player::Red,
                Player::Yellow,
                Player::Yellow,
                Player::Red,
                Player::Red,
            ],
            [
                Player::Yellow,
                Player::Yellow,
                Player::Red,
                Player::Red,
                Player::Yellow,
                Player::Yellow,
            ],
            [
                Player::Red,
                Player::Red,
                Player::Yellow,
                Player::Yellow,
                Player::Red,
                Player::Red,
            ],
            [
                Player::Yellow,
                Player::Yellow,
                Player::Red,
                Player::Red,
                Player::Yellow,
                Player::Yellow,
            ],
            [
                Player::Red,
                Player::Red,
                Player::Yellow,
                Player::Yellow,
                Player::Red,
                Player::Red,
            ],
        ];
        let mut round = Round {
            board: [[None; ROWS]; COLUMNS],
            active_player: Player::Yellow,
            result: RoundResult::InProgress,
            placed_count: COLUMNS * ROWS - 1,
        };
        for (column, players) in board.into_iter().enumerate() {
            for (row, player) in players.into_iter().enumerate() {
                if !(column == COLUMNS - 1 && row == ROWS - 1) {
                    round.board[column][row] = Some(player);
                }
            }
        }

        assert_eq!(round.place(COLUMNS - 1).unwrap().result, RoundResult::Draw);
    }
}
