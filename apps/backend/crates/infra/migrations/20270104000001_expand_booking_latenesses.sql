-- scheduling: 生徒が予約 1 件に任意で付ける「遅れの知らせ」（t-781。domain の BookingLateness。用語 booking_lateness）。
-- expand のみ。新しい表を足すだけで、既存の表・列は変えない。古い版のアプリはこの表を知らずにそのまま動く。
-- 予約 1 件に 0 か 1 行（booking_id が主キー）。知らせ直しは minutes と notified_at を置き換える（後勝ち）。取り消しは行を消す（履歴は持たない）。
-- 新しい表なので、遅れの見込み（5・10・15・20・30 分）は最初から CHECK で絞る（既存の行が無く、contract に当たらない）。
-- 知らせられるか（確定した予約・開始の 2 時間前から開始時刻まで）は domain が決め、DB は持たない。
-- 変更の規約は docs/adr/0004-schema-expand-contract.md（このファイルは適用後に書き換えない）。

CREATE TABLE scheduling.booking_latenesses (
    booking_id  uuid        PRIMARY KEY REFERENCES scheduling.bookings (booking_id),
    minutes     smallint    NOT NULL CHECK (minutes IN (5, 10, 15, 20, 30)),
    notified_at timestamptz NOT NULL
);
