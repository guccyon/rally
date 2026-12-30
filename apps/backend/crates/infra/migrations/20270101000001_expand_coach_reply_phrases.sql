-- messaging: コーチが生徒への返信で呼び出す、自分だけの定型文（t-658。domain の CoachReplyPhrase）。
-- 1 件 1 行で、phrase_id が主キー。持ち主は coach_id（identity.coaches）。
-- 題・本文の長さと、コーチごとの件数（30 件まで）は domain とユースケースが守り、DB は CHECK で絞らない（ADR 0004）。
-- 件数はコーチごとの advisory lock の中で数えて守る（infra の実装）。DB に置くのは revision >= 1 だけ。
-- 新しい表と索引を足すだけで、既存の表は変えない。schema messaging は既にある。
-- 変更の規約は docs/adr/0004-schema-expand-contract.md（このファイルは適用後に書き換えない）。

CREATE TABLE messaging.coach_reply_phrases (
    phrase_id  uuid        PRIMARY KEY,
    coach_id   uuid        NOT NULL REFERENCES identity.coaches (coach_id),
    title      text        NOT NULL,
    body       text        NOT NULL,
    -- 楽観的な排他の版（1 から。保存のたびに 1 増える）
    revision   integer     NOT NULL CHECK (revision >= 1),
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL
);

-- 一覧はコーチで絞り、新しい順・同じなら phrase_id の順で読む
CREATE INDEX coach_reply_phrases_coach_created_idx
    ON messaging.coach_reply_phrases (coach_id, created_at DESC, phrase_id);
