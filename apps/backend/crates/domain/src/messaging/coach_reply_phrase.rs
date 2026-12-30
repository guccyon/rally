use std::time::SystemTime;

use super::{
    CoachReplyPhraseBody, CoachReplyPhraseChange, CoachReplyPhraseId, CoachReplyPhraseRevision,
    CoachReplyPhraseTitle, MessagingError,
};
use crate::identity::AccountId;

/// コーチが残す、返信に呼び出せる自分用の定型文（glossary の coach_reply_phrase）。コーチ 1 人に最大
/// [`Self::MAX_PER_COACH`] 件。
///
/// 読める・書けるのは持ち主のコーチ本人だけ（境界と保存先が守る）。直す・消すは版を送り返す楽観的な排他で、判定は
/// [`Self::decide_create`]・[`Self::decide_update`]・[`Self::decide_delete`] の 1 か所。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachReplyPhrase {
    id: CoachReplyPhraseId,
    coach_id: AccountId,
    title: CoachReplyPhraseTitle,
    body: CoachReplyPhraseBody,
    revision: CoachReplyPhraseRevision,
    created_at: SystemTime,
    updated_at: SystemTime,
}

impl CoachReplyPhrase {
    /// コーチ 1 人が持てる定型文の数。
    pub const MAX_PER_COACH: usize = 30;

    /// 保存先から読んだ定型文を組み立てる（保存先の実装・試験用）。
    pub fn restore(
        id: CoachReplyPhraseId,
        coach_id: AccountId,
        title: CoachReplyPhraseTitle,
        body: CoachReplyPhraseBody,
        revision: CoachReplyPhraseRevision,
        created_at: SystemTime,
        updated_at: SystemTime,
    ) -> Self {
        Self {
            id,
            coach_id,
            title,
            body,
            revision,
            created_at,
            updated_at,
        }
    }

    pub fn id(&self) -> CoachReplyPhraseId {
        self.id
    }

    pub fn coach_id(&self) -> AccountId {
        self.coach_id
    }

    pub fn title(&self) -> &CoachReplyPhraseTitle {
        &self.title
    }

    pub fn body(&self) -> &CoachReplyPhraseBody {
        &self.body
    }

    pub fn revision(&self) -> CoachReplyPhraseRevision {
        self.revision
    }

    /// 最初に作った時刻（直しても変わらない）。
    pub fn created_at(&self) -> SystemTime {
        self.created_at
    }

    /// 最後に直した時刻。
    pub fn updated_at(&self) -> SystemTime {
        self.updated_at
    }

    /// 作る判定。`existing` はそのコーチが今持っている件数。[`Self::MAX_PER_COACH`] 以上なら
    /// [`MessagingError::ReplyPhraseLimitReached`]。通れば版 1・`created_at` = `updated_at` = `now`。
    pub fn decide_create(
        existing: usize,
        id: CoachReplyPhraseId,
        coach: AccountId,
        title: CoachReplyPhraseTitle,
        body: CoachReplyPhraseBody,
        now: SystemTime,
    ) -> Result<CoachReplyPhrase, MessagingError> {
        if existing >= Self::MAX_PER_COACH {
            return Err(MessagingError::ReplyPhraseLimitReached {
                max: Self::MAX_PER_COACH,
            });
        }
        Ok(Self::restore(
            id,
            coach,
            title,
            body,
            CoachReplyPhraseRevision::FIRST,
            now,
            now,
        ))
    }

    /// 直す判定。`current` は今の定型文（無い・ほかのコーチのものは `None`）、`expected` は画面が開いたときの版。
    ///
    /// - `None` → [`MessagingError::ReplyPhraseNotFound`]
    /// - 版が違う → [`MessagingError::ReplyPhraseRevisionConflict`]
    /// - 版が同じ → [`CoachReplyPhraseChange::Update`]（版 +1・`updated_at` は `now`・`created_at` はそのまま。
    ///   内容が同じでも版は上げる）
    pub fn decide_update(
        current: Option<&CoachReplyPhrase>,
        expected: CoachReplyPhraseRevision,
        title: CoachReplyPhraseTitle,
        body: CoachReplyPhraseBody,
        now: SystemTime,
    ) -> Result<CoachReplyPhraseChange, MessagingError> {
        let current = current.ok_or(MessagingError::ReplyPhraseNotFound)?;
        if current.revision != expected {
            return Err(MessagingError::ReplyPhraseRevisionConflict);
        }
        Ok(CoachReplyPhraseChange::Update(Self::restore(
            current.id,
            current.coach_id,
            title,
            body,
            current.revision.next(),
            current.created_at,
            now,
        )))
    }

    /// 消す判定。`None` なら何度でも [`CoachReplyPhraseChange::Unchanged`]、版が同じなら
    /// [`CoachReplyPhraseChange::Delete`]、違えば [`MessagingError::ReplyPhraseRevisionConflict`]。
    pub fn decide_delete(
        current: Option<&CoachReplyPhrase>,
        expected: CoachReplyPhraseRevision,
    ) -> Result<CoachReplyPhraseChange, MessagingError> {
        let Some(current) = current else {
            return Ok(CoachReplyPhraseChange::Unchanged);
        };
        if current.revision != expected {
            return Err(MessagingError::ReplyPhraseRevisionConflict);
        }
        Ok(CoachReplyPhraseChange::Delete { id: current.id })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;

    const COACH: AccountId = AccountId::from_u128(1);
    const OTHER_COACH: AccountId = AccountId::from_u128(2);
    const ID: CoachReplyPhraseId = CoachReplyPhraseId::from_u128(77);

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn title(raw: &str) -> CoachReplyPhraseTitle {
        CoachReplyPhraseTitle::parse(raw).unwrap()
    }

    fn body(raw: &str) -> CoachReplyPhraseBody {
        CoachReplyPhraseBody::parse(raw).unwrap()
    }

    fn rev(n: u32) -> CoachReplyPhraseRevision {
        CoachReplyPhraseRevision::new(n).unwrap()
    }

    /// 版 `n`・最初に作ったのが 10・最後に直したのが 20 の定型文。
    fn existing(n: u32) -> CoachReplyPhrase {
        CoachReplyPhrase::restore(
            ID,
            COACH,
            title("前の題"),
            body("前の本文"),
            rev(n),
            at(10),
            at(20),
        )
    }

    fn create(existing: usize) -> Result<CoachReplyPhrase, MessagingError> {
        CoachReplyPhrase::decide_create(
            existing,
            ID,
            COACH,
            title(" 持ち物\n"),
            body("ラケットとタオル\n"),
            at(500),
        )
    }

    fn update(
        current: Option<&CoachReplyPhrase>,
        expected: u32,
        new_title: &str,
        new_body: &str,
    ) -> Result<CoachReplyPhraseChange, MessagingError> {
        CoachReplyPhrase::decide_update(
            current,
            rev(expected),
            title(new_title),
            body(new_body),
            at(500),
        )
    }

    #[test]
    fn the_limit_is_30_per_coach() {
        assert_eq!(CoachReplyPhrase::MAX_PER_COACH, 30);
    }

    #[test]
    fn restore_keeps_every_field() {
        let phrase = existing(4);
        assert_eq!(phrase.id(), ID);
        assert_eq!(phrase.coach_id(), COACH);
        assert_eq!(phrase.title().as_str(), "前の題");
        assert_eq!(phrase.body().as_str(), "前の本文");
        assert_eq!(phrase.revision(), rev(4));
        assert_eq!(phrase.created_at(), at(10));
        assert_eq!(phrase.updated_at(), at(20));
    }

    // 作る: 29 件までは作れる（版 1・created_at = updated_at = now・書いたとおり）
    #[test]
    fn create_below_the_limit_makes_revision_1() {
        for existing in [0, 1, 29] {
            let expected = CoachReplyPhrase::restore(
                ID,
                COACH,
                title(" 持ち物\n"),
                body("ラケットとタオル\n"),
                rev(1),
                at(500),
                at(500),
            );
            assert_eq!(create(existing), Ok(expected), "existing={existing}");
        }
    }

    // 作る: 30 件で LimitReached { max: 30 }（それ以上でも）
    #[test]
    fn create_at_or_over_the_limit_is_rejected() {
        for existing in [30, 31, 1000] {
            assert_eq!(
                create(existing),
                Err(MessagingError::ReplyPhraseLimitReached { max: 30 }),
                "existing={existing}"
            );
        }
    }

    // 直す: 無い（ほかのコーチのものも None で渡る）→ NotFound。版は何でも
    #[test]
    fn update_without_a_phrase_is_not_found() {
        for expected in [1, 5] {
            assert_eq!(
                update(None, expected, "題", "本文"),
                Err(MessagingError::ReplyPhraseNotFound),
                "{expected}"
            );
        }
    }

    // 直す: 版が違えば RevisionConflict（古い・新しい・大きく違う）
    #[test]
    fn update_with_a_wrong_revision_conflicts() {
        let current = existing(3);
        for expected in [1, 2, 4, 99] {
            assert_eq!(
                update(Some(&current), expected, "題", "本文"),
                Err(MessagingError::ReplyPhraseRevisionConflict),
                "{expected}"
            );
        }
    }

    // 直す: 版が合えば版 +1・updated_at = now・created_at・id・持ち主はそのまま・題と本文は書いたとおり
    #[test]
    fn update_with_the_current_revision_bumps_it() {
        let current = existing(4);
        let updated = CoachReplyPhrase::restore(
            ID,
            COACH,
            title(" 直した題\n"),
            body("\n直した本文 "),
            rev(5),
            at(10),
            at(500),
        );
        assert_eq!(
            update(Some(&current), 4, " 直した題\n", "\n直した本文 "),
            Ok(CoachReplyPhraseChange::Update(updated))
        );
    }

    // 直す: 内容が同じでも版を上げ、updated_at を今にする（created_at は変えない）
    #[test]
    fn update_with_identical_content_still_bumps_the_revision() {
        let current = existing(2);
        let Ok(CoachReplyPhraseChange::Update(updated)) =
            update(Some(&current), 2, "前の題", "前の本文")
        else {
            panic!("Update になるはず");
        };
        assert_eq!(updated.revision(), rev(3));
        assert_eq!(updated.updated_at(), at(500));
        assert_eq!(updated.created_at(), at(10));
        assert_eq!(updated.title(), current.title());
        assert_eq!(updated.body(), current.body());
    }

    // 直す: 持ち主は今の定型文のまま（呼ぶ側の取り違えを持ち込まない）
    #[test]
    fn update_keeps_the_owner_of_the_current_phrase() {
        let current = CoachReplyPhrase::restore(
            ID,
            OTHER_COACH,
            title("題"),
            body("本文"),
            rev(1),
            at(10),
            at(20),
        );
        let Ok(CoachReplyPhraseChange::Update(updated)) = update(Some(&current), 1, "題", "本文")
        else {
            panic!("Update になるはず");
        };
        assert_eq!(updated.coach_id(), OTHER_COACH);
        assert_eq!(updated.id(), ID);
    }

    // 消す: 無ければ何度でも Unchanged（版は何でも）
    #[test]
    fn delete_without_a_phrase_is_unchanged() {
        for n in [1, 5] {
            assert_eq!(
                CoachReplyPhrase::decide_delete(None, rev(n)),
                Ok(CoachReplyPhraseChange::Unchanged),
                "{n}"
            );
        }
    }

    // 消す: 版が違えば RevisionConflict、同じなら Delete { id }
    #[test]
    fn delete_needs_the_current_revision() {
        let current = existing(3);
        assert_eq!(
            CoachReplyPhrase::decide_delete(Some(&current), rev(3)),
            Ok(CoachReplyPhraseChange::Delete { id: ID })
        );
        for n in [1, 2, 4, 99] {
            assert_eq!(
                CoachReplyPhrase::decide_delete(Some(&current), rev(n)),
                Err(MessagingError::ReplyPhraseRevisionConflict),
                "{n}"
            );
        }
    }
}
