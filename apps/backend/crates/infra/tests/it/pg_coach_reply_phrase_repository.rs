//! `PgCoachReplyPhraseRepository`（`messaging.coach_reply_phrases`）の検証。期待する振る舞いは
//! `application::in_memory` の `coach_reply_phrase_tests` と同じ: 作った行の読み返し・コーチごとの一覧の並び
//! （新しい順、同じなら phrase_id の順）・他人の定型文は find で見えず apply も Conflict で変わらない・
//! 古い版の Update / Delete は Conflict で行が変わらない・29 件のコーチへ同時に 2 件作っても 30 件を超えない。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL` を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。入力はすべてこの中の固定の値。

use crate::support;

use application::messaging::{
    CoachReplyPhraseRepository, NewCoachReplyPhrase, ReplyPhraseCreateError, ReplyPhraseSaveError,
};
use domain::{
    identity::AccountId,
    messaging::{
        CoachReplyPhrase, CoachReplyPhraseBody, CoachReplyPhraseChange, CoachReplyPhraseId,
        CoachReplyPhraseRevision, CoachReplyPhraseTitle, MessagingError,
    },
};
use infra::PgCoachReplyPhraseRepository;
use sqlx::PgPool;
use support::at;

fn rev(n: u32) -> CoachReplyPhraseRevision {
    CoachReplyPhraseRevision::new(n).unwrap()
}

fn pid(n: u128) -> CoachReplyPhraseId {
    CoachReplyPhraseId::from_u128(n)
}

fn draft(id: u128, coach: AccountId, created_hour: u64) -> NewCoachReplyPhrase {
    NewCoachReplyPhrase {
        id: pid(id),
        coach,
        title: CoachReplyPhraseTitle::parse("ありがとう").unwrap(),
        body: CoachReplyPhraseBody::parse(
            "レッスンありがとうございました。\n次回も楽しみにしています。",
        )
        .unwrap(),
        now: at(created_hour),
    }
}

async fn create(
    repo: &PgCoachReplyPhraseRepository,
    id: u128,
    coach: AccountId,
    created_hour: u64,
) -> CoachReplyPhrase {
    repo.create(draft(id, coach, created_hour)).await.unwrap()
}

/// 版 `n` の、題・本文を変えた行（作成時刻は `created_hour`、更新時刻は `updated_hour`）。
fn edited(before: &CoachReplyPhrase, n: u32, updated_hour: u64) -> CoachReplyPhrase {
    CoachReplyPhrase::restore(
        before.id(),
        before.coach_id(),
        CoachReplyPhraseTitle::parse("直した題").unwrap(),
        CoachReplyPhraseBody::parse("直した本文").unwrap(),
        rev(n),
        before.created_at(),
        at(updated_hour),
    )
}

fn is_conflict(result: Result<(), ReplyPhraseSaveError>) -> bool {
    matches!(result, Err(ReplyPhraseSaveError::Conflict))
}

async fn ids(repo: &PgCoachReplyPhraseRepository, coach: AccountId) -> Vec<u128> {
    repo.list_by_coach(coach)
        .await
        .unwrap()
        .iter()
        .map(|p| p.id().as_u128())
        .collect()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn create_then_find_and_list_round_trip_every_field(pool: PgPool) {
    let repo = PgCoachReplyPhraseRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    assert_eq!(repo.find(coach, pid(1)).await.unwrap(), None);

    let created = create(&repo, 1, coach, 5).await;

    assert_eq!(created.id(), pid(1));
    assert_eq!(created.coach_id(), coach);
    assert_eq!(created.revision(), rev(1));
    assert_eq!(created.created_at(), at(5));
    assert_eq!(created.updated_at(), at(5));
    assert_eq!(created.title().as_str(), "ありがとう");
    assert_eq!(
        created.body().as_str(),
        "レッスンありがとうございました。\n次回も楽しみにしています。"
    );
    assert_eq!(
        repo.find(coach, pid(1)).await.unwrap(),
        Some(created.clone())
    );
    assert_eq!(repo.list_by_coach(coach).await.unwrap(), [created]);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn list_is_newest_created_first_then_by_id_and_only_that_coachs(pool: PgPool) {
    let repo = PgCoachReplyPhraseRepository::new(pool.clone());
    let (coach, other) = (support::coach(&pool).await, support::coach(&pool).await);
    // 入れる順はわざと並びと違える
    create(&repo, 5, coach, 1).await;
    create(&repo, 9, coach, 3).await;
    create(&repo, 3, coach, 4).await;
    create(&repo, 7, coach, 3).await;
    create(&repo, 8, other, 9).await;

    assert_eq!(ids(&repo, coach).await, [3, 7, 9, 5]);
    assert_eq!(ids(&repo, other).await, [8]);
    assert_eq!(
        ids(&repo, support::coach(&pool).await).await,
        Vec::<u128>::new()
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn another_coachs_phrase_is_not_found_and_apply_conflicts_without_changing_it(pool: PgPool) {
    let repo = PgCoachReplyPhraseRepository::new(pool.clone());
    let (coach, other) = (support::coach(&pool).await, support::coach(&pool).await);
    let theirs = create(&repo, 1, other, 2).await;

    assert_eq!(repo.find(coach, theirs.id()).await.unwrap(), None);
    assert_eq!(
        repo.find(other, theirs.id()).await.unwrap(),
        Some(theirs.clone())
    );

    // 自分のコーチの ID で、他人の行へ版が合う Update・Delete を流しても Conflict
    let update = CoachReplyPhraseChange::Update(edited(&theirs, 2, 3));
    assert!(is_conflict(repo.apply(coach, &update, rev(1)).await));
    let delete = CoachReplyPhraseChange::Delete { id: theirs.id() };
    assert!(is_conflict(repo.apply(coach, &delete, rev(1)).await));

    assert_eq!(repo.find(other, theirs.id()).await.unwrap(), Some(theirs));
    // 行が無い（ほかの画面で消された）ときも Conflict
    let missing = CoachReplyPhraseChange::Delete { id: pid(99) };
    assert!(is_conflict(repo.apply(coach, &missing, rev(1)).await));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn stale_revision_update_and_delete_conflict_and_leave_the_row(pool: PgPool) {
    let repo = PgCoachReplyPhraseRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    let created = create(&repo, 1, coach, 2).await;
    // 版 3 まで進める
    let v2 = edited(&created, 2, 3);
    repo.apply(coach, &CoachReplyPhraseChange::Update(v2.clone()), rev(1))
        .await
        .unwrap();
    let v3 = edited(&v2, 3, 4);
    repo.apply(coach, &CoachReplyPhraseChange::Update(v3.clone()), rev(2))
        .await
        .unwrap();

    for previous in [1, 2, 4] {
        let update = CoachReplyPhraseChange::Update(edited(&v3, 4, 9));
        assert!(
            is_conflict(repo.apply(coach, &update, rev(previous)).await),
            "update {previous}"
        );
        let delete = CoachReplyPhraseChange::Delete { id: v3.id() };
        assert!(
            is_conflict(repo.apply(coach, &delete, rev(previous)).await),
            "delete {previous}"
        );
        assert_eq!(repo.find(coach, v3.id()).await.unwrap(), Some(v3.clone()));
    }
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn update_and_delete_with_the_current_revision(pool: PgPool) {
    let repo = PgCoachReplyPhraseRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    let first = create(&repo, 1, coach, 2).await;
    let second = create(&repo, 2, coach, 3).await;

    let updated = edited(&first, 2, 7);
    repo.apply(
        coach,
        &CoachReplyPhraseChange::Update(updated.clone()),
        rev(1),
    )
    .await
    .unwrap();
    let found = repo.find(coach, first.id()).await.unwrap().unwrap();
    assert_eq!(found, updated);
    assert_eq!(found.title().as_str(), "直した題");
    assert_eq!(found.body().as_str(), "直した本文");
    assert_eq!(found.revision(), rev(2));
    assert_eq!(found.created_at(), at(2));
    assert_eq!(found.updated_at(), at(7));
    // ほかの行は変わらない
    assert_eq!(
        repo.find(coach, second.id()).await.unwrap(),
        Some(second.clone())
    );

    repo.apply(
        coach,
        &CoachReplyPhraseChange::Delete { id: first.id() },
        rev(2),
    )
    .await
    .unwrap();
    assert_eq!(repo.find(coach, first.id()).await.unwrap(), None);
    assert_eq!(ids(&repo, coach).await, [2]);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn concurrent_creates_at_29_let_only_one_through_and_stay_at_30(pool: PgPool) {
    let repo = PgCoachReplyPhraseRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    for i in 0..29u64 {
        create(&repo, 1000 + u128::from(i), coach, i).await;
    }
    assert_eq!(repo.list_by_coach(coach).await.unwrap().len(), 29);

    let (repo_a, repo_b) = (
        PgCoachReplyPhraseRepository::new(pool.clone()),
        PgCoachReplyPhraseRepository::new(pool.clone()),
    );
    let (a, b) = tokio::join!(
        repo_a.create(draft(1, coach, 100)),
        repo_b.create(draft(2, coach, 101)),
    );

    let (ok, rejected): (Vec<_>, Vec<_>) = [a, b].into_iter().partition(Result::is_ok);
    assert_eq!(ok.len(), 1, "1 件だけ通る");
    assert!(
        matches!(
            rejected.into_iter().next().unwrap(),
            Err(ReplyPhraseCreateError::Rejected(
                MessagingError::ReplyPhraseLimitReached { .. }
            ))
        ),
        "もう 1 件は件数の上限で断られる"
    );
    assert_eq!(repo.list_by_coach(coach).await.unwrap().len(), 30);
    // 数えるのは直接の表でも 30
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM messaging.coach_reply_phrases")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 30);
}
