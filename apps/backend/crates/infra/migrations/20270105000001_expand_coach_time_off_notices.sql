-- scheduling: コーチがレッスンを休む期間を前もって生徒に知らせる「休みの予告」（tk-161。domain の CoachTimeOffNotice。用語 coach_time_off_notice）。
-- expand のみ。新しい表と索引を足すだけで、既存の表・列は変えない。古い版のアプリはこの表を知らずにそのまま動く。
-- 1 件 1 行で、notice_id が主キー。持ち主は coach_id（identity.coaches）。message は任意（NULL 可）。
-- 期間の長さ（1〜31 日）・始まりの範囲・重なり・100 字・状態（予告中・お休み中・終わった）は domain とユースケースが守り、DB は CHECK・排他制約で絞らない（ADR 0004）。
-- 重なりは、コーチごとの advisory lock（キー scheduling.coach_time_off_notices:<コーチの ID>）の中で確かめる（infra の実装）。
-- 変更の規約は docs/adr/0004-schema-expand-contract.md（このファイルは適用後に書き換えない）。

CREATE TABLE scheduling.coach_time_off_notices (
    notice_id  uuid        PRIMARY KEY,
    coach_id   uuid        NOT NULL REFERENCES identity.coaches (coach_id),
    starts_at  timestamptz NOT NULL,
    ends_at    timestamptz NOT NULL,
    message    text,
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL
);

-- 終わっていない予告をコーチで絞って読む・重なりを確かめる
CREATE INDEX coach_time_off_notices_coach_ends_idx
    ON scheduling.coach_time_off_notices (coach_id, ends_at);
