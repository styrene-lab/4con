use fourcon::domain::{
    COLUMNS, Coordinate, Match, PlacementError, Player, ROWS, Round, RoundResult,
};

fn play(round: &mut Round, columns: &[usize]) {
    for &column in columns {
        round.place(column).unwrap();
    }
}

#[test]
fn new_round_starts_empty_with_red_active() {
    let round = Round::new();

    assert_eq!(round.active_player(), Player::Red);
    assert_eq!(round.result(), RoundResult::InProgress);
    assert_eq!(round.placed_count(), 0);
    for column in 0..COLUMNS {
        for row in 0..ROWS {
            assert_eq!(round.cell(Coordinate { column, row }), None);
        }
    }
}

#[test]
fn pieces_fall_and_legal_moves_alternate_players() {
    let mut round = Round::new();

    let first = round.place(2).unwrap();
    let second = round.place(2).unwrap();

    assert_eq!(first.coordinate, Coordinate { column: 2, row: 0 });
    assert_eq!(first.player, Player::Red);
    assert_eq!(second.coordinate, Coordinate { column: 2, row: 1 });
    assert_eq!(second.player, Player::Yellow);
    assert_eq!(round.active_player(), Player::Red);
}

#[test]
fn invalid_columns_preserve_the_round() {
    let mut round = Round::new();
    let initial = round.clone();

    assert_eq!(round.place(COLUMNS), Err(PlacementError::ColumnOutOfRange));
    assert_eq!(round, initial);

    for _ in 0..ROWS {
        round.place(0).unwrap();
    }
    let full = round.clone();
    assert_eq!(round.place(0), Err(PlacementError::ColumnFull));
    assert_eq!(round, full);
}

#[test]
fn detects_horizontal_win() {
    let mut round = Round::new();
    play(&mut round, &[0, 0, 1, 1, 2, 2]);

    let placement = round.place(3).unwrap();

    assert_eq!(placement.player, Player::Red);
    assert_eq!(
        placement.result,
        RoundResult::Won {
            winner: Player::Red,
            line: [
                Coordinate { column: 0, row: 0 },
                Coordinate { column: 1, row: 0 },
                Coordinate { column: 2, row: 0 },
                Coordinate { column: 3, row: 0 },
            ],
        }
    );
}

#[test]
fn detects_vertical_win() {
    let mut round = Round::new();
    play(&mut round, &[0, 1, 0, 1, 0, 1]);

    assert!(matches!(
        round.place(0).unwrap().result,
        RoundResult::Won {
            winner: Player::Red,
            ..
        }
    ));
}

#[test]
fn detects_rising_diagonal_win() {
    let mut round = Round::new();
    play(&mut round, &[0, 1, 1, 2, 4, 2, 2, 3, 4, 3, 5, 3]);

    assert_eq!(
        round.place(3).unwrap().result,
        RoundResult::Won {
            winner: Player::Red,
            line: [
                Coordinate { column: 0, row: 0 },
                Coordinate { column: 1, row: 1 },
                Coordinate { column: 2, row: 2 },
                Coordinate { column: 3, row: 3 },
            ],
        }
    );
}

#[test]
fn detects_falling_diagonal_win() {
    let mut round = Round::new();
    play(&mut round, &[6, 5, 5, 4, 2, 4, 4, 3, 2, 3, 1, 3]);

    assert!(matches!(
        round.place(3).unwrap().result,
        RoundResult::Won {
            winner: Player::Red,
            ..
        }
    ));
}

#[test]
fn completed_round_rejects_moves_without_mutation() {
    let mut round = Round::new();
    play(&mut round, &[0, 0, 1, 1, 2, 2, 3]);
    let won = round.clone();

    assert_eq!(round.place(4), Err(PlacementError::RoundComplete));
    assert_eq!(round, won);
}

#[test]
fn match_scores_once_and_new_round_preserves_scores() {
    let mut game = Match::new();
    for column in [0, 0, 1, 1, 2, 2, 3] {
        game.place(column).unwrap();
    }

    assert_eq!(game.score(Player::Red), 1);
    assert_eq!(game.score(Player::Yellow), 0);
    assert_eq!(game.place(4), Err(PlacementError::RoundComplete));
    assert_eq!(game.score(Player::Red), 1);

    game.new_round();
    assert_eq!(game.round(), &Round::new());
    assert_eq!(game.score(Player::Red), 1);
}

#[test]
fn match_reset_clears_board_and_scores() {
    let mut game = Match::new();
    for column in [0, 0, 1, 1, 2, 2, 3] {
        game.place(column).unwrap();
    }
    assert!(game.has_progress());

    game.reset();

    assert_eq!(game, Match::new());
    assert!(!game.has_progress());
}
