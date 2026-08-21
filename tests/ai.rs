use std::collections::BTreeSet;

use fourcon::ai::{Difficulty, choose_move};
use fourcon::domain::{Player, Round, RoundResult};

#[test]
fn difficulty_is_bounded_and_search_depth_is_monotonic() {
    let mut difficulty = Difficulty::new(0);
    difficulty.decrease();
    assert_eq!(difficulty.value(), 0);

    let depths: Vec<_> = (0..=10)
        .map(|level| Difficulty::new(level).search_depth())
        .collect();
    assert!(depths.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(depths[10] >= 10);

    for _ in 0..20 {
        difficulty.increase();
    }
    assert_eq!(difficulty.value(), 10);
}

#[test]
fn every_level_returns_a_legal_move_without_mutating_the_round() {
    let round = round_after(&[3, 3, 2, 4, 4, 2]);
    let original = round.clone();

    for level in 0..=10 {
        let column = choose_move(&round, Difficulty::new(level), 7).unwrap();
        assert!(
            !round.column_is_full(column),
            "level {level} chose full column"
        );
    }
    assert_eq!(round, original);
}

#[test]
fn beginner_level_varies_across_legal_columns() {
    let round = Round::new();
    let columns: BTreeSet<_> = (0..32)
        .map(|seed| choose_move(&round, Difficulty::new(0), seed).unwrap())
        .collect();

    assert!(columns.len() > 1);
    assert!(columns.iter().all(|column| *column < 7));
}

#[test]
fn tactical_level_takes_an_immediate_win() {
    let round = round_after(&[0, 6, 1, 6, 2, 5]);

    assert_eq!(choose_move(&round, Difficulty::new(2), 0), Some(3));
}

#[test]
fn tactical_level_blocks_the_only_immediate_loss() {
    let round = round_after(&[0, 6, 1, 6, 2]);

    assert_eq!(choose_move(&round, Difficulty::new(3), 0), Some(3));
}

#[test]
fn strongest_level_opens_in_the_center() {
    assert_eq!(choose_move(&Round::new(), Difficulty::new(10), 0), Some(3));
}

#[test]
fn complete_round_has_no_computer_move() {
    let round = round_after(&[0, 0, 1, 1, 2, 2, 3]);
    assert!(matches!(round.result(), RoundResult::Won { .. }));

    assert_eq!(choose_move(&round, Difficulty::new(10), 0), None);
}

#[test]
fn strongest_yellow_does_not_lose_to_beginner_openings() {
    for game_seed in 0..4 {
        let mut round = Round::new();
        while round.result() == RoundResult::InProgress {
            let difficulty = if round.active_player() == Player::Red {
                Difficulty::new(0)
            } else {
                Difficulty::new(10)
            };
            let column = choose_move(
                &round,
                difficulty,
                game_seed * 43 + round.placed_count() as u64,
            )
            .unwrap();
            round.place(column).unwrap();
        }
        assert!(
            !matches!(
                round.result(),
                RoundResult::Won {
                    winner: Player::Red,
                    ..
                }
            ),
            "level 10 lost beginner game {game_seed}"
        );
    }
}

fn round_after(columns: &[usize]) -> Round {
    let mut round = Round::new();
    for column in columns {
        round.place(*column).unwrap();
    }
    round
}
