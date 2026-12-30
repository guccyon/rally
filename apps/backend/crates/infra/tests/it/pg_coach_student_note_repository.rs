//! `PgCoachStudentNoteRepository`（`matching.coach_student_notes`）の検証。作る・読む・コーチごとの一覧
//! （ほかのコーチの行は出ない）・直す・消すの往復と、楽観的な排他: 同じ組への 2 つ目の Create・古い版の Update / Delete は
//! `NoteSaveError::Conflict` で行が変わらないこと、同じ前の版で 2 回 apply すると 2 つ目が Conflict になること、
//! Unchanged は何もしないこと。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。

use crate::support;

use application::matching::{CoachStudentNoteRepository, NoteSaveError};
use domain::{
    identity::AccountId,
    matching::{
        CoachStudentNote, CoachStudentNoteBody, CoachStudentNoteChange, CoachStudentNoteRevision,
    },
};
use infra::PgCoachStudentNoteRepository;
use sqlx::PgPool;
use support::at;

fn rev(n: u32) -> CoachStudentNoteRevision {
    CoachStudentNoteRevision::new(n).unwrap()
}

fn note(coach: AccountId, student: AccountId, text: &str, n: u32) -> CoachStudentNote {
    CoachStudentNote::restore(
        coach,
        student,
        CoachStudentNoteBody::parse(text).unwrap().unwrap(),
        rev(n),
        at(1),
        at(1 + u64::from(n)),
    )
}

async fn create(
    notes: &PgCoachStudentNoteRepository,
    coach: AccountId,
    student: AccountId,
    text: &str,
) -> CoachStudentNote {
    let created = note(coach, student, text, 1);
    notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Create(created.clone()),
            None,
        )
        .await
        .unwrap();
    created
}

fn is_conflict(result: Result<(), NoteSaveError>) -> bool {
    matches!(result, Err(NoteSaveError::Conflict))
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn create_then_find_round_trips_every_field(pool: PgPool) {
    let notes = PgCoachStudentNoteRepository::new(pool.clone());
    let (coach, student) = (support::coach(&pool).await, support::student(&pool).await);
    assert_eq!(notes.find(coach, student).await.unwrap(), None);

    let created = create(
        &notes,
        coach,
        student,
        "サーブのトスが乱れる\n次回は足の位置から",
    )
    .await;

    assert_eq!(notes.find(coach, student).await.unwrap(), Some(created));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn list_by_coach_returns_only_that_coachs_notes(pool: PgPool) {
    let notes = PgCoachStudentNoteRepository::new(pool.clone());
    let (coach, other_coach) = (support::coach(&pool).await, support::coach(&pool).await);
    let (first, second) = (support::student(&pool).await, support::student(&pool).await);
    let a = create(&notes, coach, first, "A").await;
    let b = create(&notes, coach, second, "B").await;
    let theirs = create(&notes, other_coach, first, "ほかのコーチのメモ").await;

    let mut mine = notes.list_by_coach(coach).await.unwrap();
    mine.sort_by_key(|n| n.student_id());
    let mut expected = vec![a, b];
    expected.sort_by_key(|n| n.student_id());
    assert_eq!(mine, expected, "ほかのコーチの行は出ない");
    assert_eq!(notes.list_by_coach(other_coach).await.unwrap(), [theirs]);
    assert_eq!(
        notes
            .list_by_coach(support::coach(&pool).await)
            .await
            .unwrap(),
        []
    );
    // 別のコーチからは、同じ生徒のメモは引けない
    assert_eq!(notes.find(other_coach, second).await.unwrap(), None);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn update_and_delete_with_the_current_revision(pool: PgPool) {
    let notes = PgCoachStudentNoteRepository::new(pool.clone());
    let (coach, student) = (support::coach(&pool).await, support::student(&pool).await);
    create(&notes, coach, student, "最初").await;

    let updated = note(coach, student, "直した", 2);
    notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Update(updated.clone()),
            Some(rev(1)),
        )
        .await
        .unwrap();
    assert_eq!(notes.find(coach, student).await.unwrap(), Some(updated));

    notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Delete,
            Some(rev(2)),
        )
        .await
        .unwrap();
    assert_eq!(notes.find(coach, student).await.unwrap(), None);
    assert_eq!(notes.list_by_coach(coach).await.unwrap(), []);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_second_create_for_the_same_pair_conflicts_and_changes_nothing(pool: PgPool) {
    let notes = PgCoachStudentNoteRepository::new(pool.clone());
    let (coach, student) = (support::coach(&pool).await, support::student(&pool).await);
    let first = create(&notes, coach, student, "先に入ったメモ").await;

    let result = notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Create(note(coach, student, "あとから来たメモ", 1)),
            None,
        )
        .await;

    assert!(is_conflict(result));
    assert_eq!(notes.find(coach, student).await.unwrap(), Some(first));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_stale_update_or_delete_conflicts_and_changes_nothing(pool: PgPool) {
    let notes = PgCoachStudentNoteRepository::new(pool.clone());
    let (coach, student) = (support::coach(&pool).await, support::student(&pool).await);
    create(&notes, coach, student, "版 1").await;
    let current = note(coach, student, "版 2", 2);
    notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Update(current.clone()),
            Some(rev(1)),
        )
        .await
        .unwrap();

    // 古い版（1）を前の版にした Update / Delete
    let stale_update = notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Update(note(coach, student, "古い画面から", 2)),
            Some(rev(1)),
        )
        .await;
    let stale_delete = notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Delete,
            Some(rev(1)),
        )
        .await;
    // 先の版や、メモが無いつもりの前の版もだめ
    let future_delete = notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Delete,
            Some(rev(9)),
        )
        .await;
    let no_previous_update = notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Update(note(coach, student, "版なし", 3)),
            None,
        )
        .await;

    assert!(is_conflict(stale_update));
    assert!(is_conflict(stale_delete));
    assert!(is_conflict(future_delete));
    assert!(is_conflict(no_previous_update));
    assert_eq!(notes.find(coach, student).await.unwrap(), Some(current));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn applying_twice_with_the_same_previous_revision_conflicts_the_second(pool: PgPool) {
    let notes = PgCoachStudentNoteRepository::new(pool.clone());
    let (coach, student) = (support::coach(&pool).await, support::student(&pool).await);
    create(&notes, coach, student, "版 1").await;

    let winner = note(coach, student, "先に保存した", 2);
    let loser = note(coach, student, "同時に保存した", 2);
    notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Update(winner.clone()),
            Some(rev(1)),
        )
        .await
        .unwrap();
    let second = notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Update(loser),
            Some(rev(1)),
        )
        .await;

    assert!(is_conflict(second));
    assert_eq!(notes.find(coach, student).await.unwrap(), Some(winner));

    // 同じ前の版の Delete を 2 回: 1 回目が通り、2 回目は行が無いので Conflict
    notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Delete,
            Some(rev(2)),
        )
        .await
        .unwrap();
    let again = notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Delete,
            Some(rev(2)),
        )
        .await;
    assert!(is_conflict(again));
    assert_eq!(notes.find(coach, student).await.unwrap(), None);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn unchanged_does_nothing(pool: PgPool) {
    let notes = PgCoachStudentNoteRepository::new(pool.clone());
    let (coach, student) = (support::coach(&pool).await, support::student(&pool).await);

    // メモが無いとき
    notes
        .apply(coach, student, &CoachStudentNoteChange::Unchanged, None)
        .await
        .unwrap();
    assert_eq!(notes.find(coach, student).await.unwrap(), None);

    // メモがあるとき（前の版が何でも行は変わらない）
    let existing = create(&notes, coach, student, "そのまま").await;
    notes
        .apply(
            coach,
            student,
            &CoachStudentNoteChange::Unchanged,
            Some(rev(1)),
        )
        .await
        .unwrap();
    assert_eq!(notes.find(coach, student).await.unwrap(), Some(existing));
}
