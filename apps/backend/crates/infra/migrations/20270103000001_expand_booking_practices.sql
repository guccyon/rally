-- scheduling: コーチが予約 1 件に任意で残す「次までの練習」（t-756。domain の BookingPractice。用語 booking_practice）。
-- expand のみ。新しい表を足すだけで、既存の表・列は変えない。古い版のアプリはこの表を知らずにそのまま動く。
-- 予約 1 件に 0 か 1 行（booking_id が主キー）。書き直しは本文と updated_at だけを置き換える（created_at と done_at は残す）。
-- done_at は生徒が「やった」と記録した時刻（NULL は「まだ」）。記録・取り消しは本文に触れない。
-- 新しい表なので、本文の長さ（前後の空白を除いて 1〜300 文字）は最初から CHECK で絞る（既存の行が無く、contract に当たらない）。
-- 書けるか（キャンセルされていない・開始後・本人の枠）は domain が決め、DB は持たない。
-- 変更の規約は docs/adr/0004-schema-expand-contract.md（このファイルは適用後に書き換えない）。

CREATE TABLE scheduling.booking_practices (
    booking_id uuid        PRIMARY KEY REFERENCES scheduling.bookings (booking_id),
    body       text        NOT NULL CHECK (char_length(body) BETWEEN 1 AND 300),
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL,
    done_at    timestamptz NULL
);
