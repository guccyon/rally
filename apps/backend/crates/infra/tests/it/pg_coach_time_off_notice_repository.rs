//! `PgCoachTimeOffNoticeRepository`（`scheduling.coach_time_off_notices`）の検証。受け入れの試験（作り手より先に書いた）。
//! 期待する振る舞い（application の in_memory と同じ規則。`application/src/scheduling/coach_time_off_notice_repository.rs` の試験と対）:
//! `list_active` は `ends_at > now` の予告を `starts_at` の早い順に返し（`ends_at` ちょうどは終わった扱い）、ほかのコーチのは含めない・
//! `change` は `decide` にそのコーチの保存済みの予告を全部（終わったものも）渡し、`Save` は同じ ID なら置き換え（1 行のまま）、
//! `Delete` は消し（無くても `Ok`・ほかのコーチのは消さない）、`Nothing` は何も変えず、`decide` の断りは `Rejected` で何も変えない・
//! すべての項目（期間・ひとこと・作った時刻・直した時刻）が保存と読み戻しで変わらず、ひとことなしは NULL で持つ・
//! 同じコーチへの重なる 2 つの保存を同時に流すと 1 つだけが保存され、もう 1 つは `Rejected(Overlaps)`（コーチごとの advisory lock）。
//! 別のコーチへの保存は互いに待たない。
//!
//! Postgres が要るので既定では走らない（`#[ignore]`）。`DATABASE_URL`（ジョブ専用の DB）を設定して
//! `cargo test -p infra -- --include-ignored` で走らせる。入力はすべてこの中の固定の値。

use std::time::Duration;

use crate::support;

use application::scheduling::{
    CoachTimeOffNoticeRepository, SaveCoachTimeOffNoticeError, TimeOffChange, calendar_day,
};
use domain::{
    identity::AccountId,
    scheduling::{
        BookingPeriod, CoachTimeOffMessage, CoachTimeOffNotice, CoachTimeOffNoticeError as E,
        CoachTimeOffNoticeId, TimeOffWindow,
    },
};
use infra::PgCoachTimeOffNoticeRepository;
use sqlx::PgPool;
use time::{Date, Month};

fn jan(day: u8) -> Date {
    Date::from_calendar_date(2027, Month::January, day).unwrap()
}

fn id(n: u128) -> CoachTimeOffNoticeId {
    CoachTimeOffNoticeId::from_u128(n)
}

fn period(from: Date, to: Date) -> BookingPeriod {
    calendar_day::days(from, to).unwrap()
}

/// 今日が 1 月 1 日のときの窓（正午）。
fn window() -> TimeOffWindow {
    TimeOffWindow {
        today_start: calendar_day::start(jan(1)),
        latest_start: calendar_day::start(jan(1) + time::Duration::days(365)),
        now: calendar_day::start(jan(1)) + Duration::from_secs(12 * 3600),
    }
}

fn notice(
    n: u128,
    coach: AccountId,
    from: Date,
    to: Date,
    message: Option<&str>,
    others: &[CoachTimeOffNotice],
) -> Result<CoachTimeOffNotice, E> {
    CoachTimeOffNotice::create(
        id(n),
        coach,
        period(from, to),
        CoachTimeOffMessage::parse(message.map(str::to_owned)).unwrap(),
        &window(),
        others,
    )
}

/// 重なりを domain で確かめてから保存する（ユースケースと同じ作り）。
async fn create(
    repo: &PgCoachTimeOffNoticeRepository,
    n: u128,
    coach: AccountId,
    from: Date,
    to: Date,
) -> Result<TimeOffChange, SaveCoachTimeOffNoticeError> {
    repo.change(coach, |all| {
        Ok(TimeOffChange::Save(notice(n, coach, from, to, None, all)?))
    })
    .await
}

fn now_on(day: Date) -> std::time::SystemTime {
    calendar_day::start(day) + Duration::from_secs(12 * 3600)
}

async fn ids(repo: &PgCoachTimeOffNoticeRepository, coach: AccountId, day: Date) -> Vec<u128> {
    repo.list_active(coach, now_on(day))
        .await
        .unwrap()
        .iter()
        .map(|n| n.id().as_u128())
        .collect()
}

async fn rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM scheduling.coach_time_off_notices")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn every_field_round_trips_and_no_message_is_null(pool: PgPool) {
    let repo = PgCoachTimeOffNoticeRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    let with = notice(1, coach, jan(15), jan(20), Some("旅行です 🎾"), &[]).unwrap();
    let without = notice(2, coach, jan(25), jan(25), None, &[]).unwrap();
    repo.change(coach, |_| Ok(TimeOffChange::Save(with.clone())))
        .await
        .unwrap();
    repo.change(coach, |_| Ok(TimeOffChange::Save(without.clone())))
        .await
        .unwrap();

    let listed = repo.list_active(coach, now_on(jan(10))).await.unwrap();
    assert_eq!(listed, vec![with, without]);
    assert_eq!(listed[1].message().as_str(), None);
    let nulls: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM scheduling.coach_time_off_notices WHERE message IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(nulls, 1);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn list_active_is_earliest_start_first_without_ended_ones_and_per_coach(pool: PgPool) {
    let repo = PgCoachTimeOffNoticeRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    let other = support::coach(&pool).await;
    create(&repo, 1, coach, jan(25), jan(28)).await.unwrap();
    create(&repo, 2, coach, jan(15), jan(20)).await.unwrap();
    create(&repo, 3, coach, jan(5), jan(9)).await.unwrap();
    create(&repo, 4, other, jan(16), jan(18)).await.unwrap();

    assert_eq!(ids(&repo, coach, jan(17)).await, [2, 1]);
    assert_eq!(ids(&repo, other, jan(17)).await, [4]);
    // ends_at（21 日 0 時）ちょうどからは終わった扱い。その 1 ナノ秒前まではまだ出る
    let at_end = calendar_day::end(jan(20));
    let listed = |now| repo.list_active(coach, now);
    assert_eq!(listed(at_end).await.unwrap().len(), 1);
    assert_eq!(
        listed(at_end - Duration::from_micros(1))
            .await
            .unwrap()
            .len(),
        2
    );
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn change_shows_the_decider_all_of_this_coachs_notices_including_ended_ones(pool: PgPool) {
    let repo = PgCoachTimeOffNoticeRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    let other = support::coach(&pool).await;
    create(&repo, 1, coach, jan(2), jan(3)).await.unwrap(); // 10 日にはもう終わっている
    create(&repo, 2, coach, jan(15), jan(20)).await.unwrap();
    create(&repo, 3, other, jan(15), jan(20)).await.unwrap();
    let result = repo
        .change(coach, |all| {
            let mut seen: Vec<u128> = all.iter().map(|n| n.id().as_u128()).collect();
            seen.sort();
            assert_eq!(seen, [1, 2]);
            Ok(TimeOffChange::Nothing)
        })
        .await;
    assert!(matches!(result, Ok(TimeOffChange::Nothing)));
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn save_replaces_delete_removes_and_nothing_changes_nothing(pool: PgPool) {
    let repo = PgCoachTimeOffNoticeRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    create(&repo, 1, coach, jan(15), jan(20)).await.unwrap();

    // 同じ ID の Save は 1 行のまま置き換える（期間もひとことも）
    let moved = notice(1, coach, jan(16), jan(22), Some("延期"), &[]).unwrap();
    repo.change(coach, |_| Ok(TimeOffChange::Save(moved.clone())))
        .await
        .unwrap();
    assert_eq!(rows(&pool).await, 1);
    assert_eq!(
        repo.list_active(coach, now_on(jan(10))).await.unwrap(),
        vec![moved.clone()]
    );

    repo.change(coach, |_| Ok(TimeOffChange::Nothing))
        .await
        .unwrap();
    assert_eq!(
        repo.list_active(coach, now_on(jan(10))).await.unwrap(),
        vec![moved]
    );

    // Delete は消す。無い ID も Ok（2 回目も）
    repo.change(coach, |_| Ok(TimeOffChange::Delete(id(1))))
        .await
        .unwrap();
    repo.change(coach, |_| Ok(TimeOffChange::Delete(id(1))))
        .await
        .unwrap();
    assert_eq!(rows(&pool).await, 0);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn a_rejection_changes_nothing_and_delete_never_touches_another_coachs_row(pool: PgPool) {
    let repo = PgCoachTimeOffNoticeRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    let other = support::coach(&pool).await;
    create(&repo, 1, coach, jan(15), jan(20)).await.unwrap();
    create(&repo, 2, other, jan(15), jan(20)).await.unwrap();

    let rejected = repo.change(coach, |_| Err(E::Overlaps)).await;
    assert_eq!(
        rejected,
        Err(SaveCoachTimeOffNoticeError::Rejected(E::Overlaps))
    );
    assert_eq!(rows(&pool).await, 2);

    // coach が other の予告 ID を消そうとしても消えない
    repo.change(coach, |_| Ok(TimeOffChange::Delete(id(2))))
        .await
        .unwrap();
    assert_eq!(ids(&repo, other, jan(10)).await, [2]);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn overlap_is_decided_inside_the_save_using_the_stored_notices(pool: PgPool) {
    let repo = PgCoachTimeOffNoticeRepository::new(pool.clone());
    let coach = support::coach(&pool).await;
    create(&repo, 1, coach, jan(15), jan(20)).await.unwrap();

    assert_eq!(
        create(&repo, 2, coach, jan(20), jan(25)).await,
        Err(SaveCoachTimeOffNoticeError::Rejected(E::Overlaps))
    );
    // 隣り合う期間（前の終わりの日の翌日から。次の始まりの日の前日まで）は保存できる
    create(&repo, 3, coach, jan(21), jan(25)).await.unwrap();
    create(&repo, 4, coach, jan(10), jan(14)).await.unwrap();
    assert_eq!(ids(&repo, coach, jan(1)).await, [4, 1, 3]);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn two_overlapping_saves_for_the_same_coach_in_parallel_keep_only_one(pool: PgPool) {
    let coach = support::coach(&pool).await;
    for round in 0..10u128 {
        // 毎回、同じコーチの予告を空にしてから流す
        sqlx::query("DELETE FROM scheduling.coach_time_off_notices")
            .execute(&pool)
            .await
            .unwrap();
        let (repo_a, repo_b) = (
            PgCoachTimeOffNoticeRepository::new(pool.clone()),
            PgCoachTimeOffNoticeRepository::new(pool.clone()),
        );
        let (a, b) = tokio::join!(
            create(&repo_a, 100 + round * 2, coach, jan(15), jan(20)),
            create(&repo_b, 101 + round * 2, coach, jan(18), jan(25)),
        );
        let (ok, rejected): (Vec<_>, Vec<_>) = [a, b].into_iter().partition(Result::is_ok);
        assert_eq!(ok.len(), 1, "1 つだけ保存される（{round} 回目）");
        assert_eq!(
            rejected.into_iter().next().unwrap(),
            Err(SaveCoachTimeOffNoticeError::Rejected(E::Overlaps)),
            "もう 1 つは Overlaps で断られる（{round} 回目）"
        );
        assert_eq!(rows(&pool).await, 1);
    }
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn parallel_saves_for_different_coaches_both_succeed(pool: PgPool) {
    let coach = support::coach(&pool).await;
    let other = support::coach(&pool).await;
    let (repo_a, repo_b) = (
        PgCoachTimeOffNoticeRepository::new(pool.clone()),
        PgCoachTimeOffNoticeRepository::new(pool.clone()),
    );
    let (a, b) = tokio::join!(
        create(&repo_a, 1, coach, jan(15), jan(20)),
        create(&repo_b, 2, other, jan(15), jan(20)),
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(rows(&pool).await, 2);
}

#[ignore = "Postgres が要る（DATABASE_URL）"]
#[sqlx::test(migrator = "infra::MIGRATOR")]
async fn many_parallel_non_overlapping_saves_for_one_coach_all_land(pool: PgPool) {
    // 読み書きが混ざると欠ける（lock なしで更新が失われる）ことを見る。毎回ちがう日に 1 日ずつ
    let coach = support::coach(&pool).await;
    let tasks: Vec<_> = (0..8u8)
        .map(|i| {
            let repo = PgCoachTimeOffNoticeRepository::new(pool.clone());
            tokio::spawn(async move {
                create(
                    &repo,
                    200 + u128::from(i),
                    coach,
                    jan(10 + 2 * i),
                    jan(10 + 2 * i),
                )
                .await
            })
        })
        .collect();
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    assert_eq!(rows(&pool).await, 8);
}
