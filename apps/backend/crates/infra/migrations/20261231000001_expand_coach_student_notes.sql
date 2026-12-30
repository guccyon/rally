-- matching: コーチが生徒ごとに残す自分だけのメモ（t-602。glossary の coach_student_note、domain の CoachStudentNote）。
-- コーチと生徒の組で 1 行。本文の長さ・空でないことは domain が守り、DB は CHECK で絞らない（ADR 0004）。
-- メモを持てるのは生徒に対してだけ（判定は domain とユースケース。DB は役割つきの外部キーで同じ形を守る）。
-- 新しい表を足すだけで、既存の表は変えない。schema matching は 20261101000001 で作ってある。
-- 変更の規約は docs/adr/0004-schema-expand-contract.md（このファイルは適用後に書き換えない）。

CREATE TABLE matching.coach_student_notes (
    coach_id     uuid        NOT NULL REFERENCES identity.coaches (coach_id),
    student_id   uuid        NOT NULL,
    -- coach_student_notes に入れられるのは role = 'student' のアカウントへのメモだけ
    student_role text        NOT NULL DEFAULT 'student' CHECK (student_role = 'student'),
    body         text        NOT NULL,
    -- 楽観的な排他の版（1 から。保存のたびに 1 増える）
    revision     integer     NOT NULL CHECK (revision >= 1),
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    -- 一覧（listMyStudentNotes）はコーチで読むので、コーチを先頭にする
    CONSTRAINT coach_student_notes_pkey PRIMARY KEY (coach_id, student_id),
    CONSTRAINT coach_student_notes_student_fkey FOREIGN KEY (student_id, student_role)
        REFERENCES identity.accounts (account_id, role)
);
