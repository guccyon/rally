-- scheduling: 生徒のキャンセルの任意の理由の一言（tk-108・tk-110）。本部が理由の「その他」の中身を詳細（getBooking）で
-- 読めるように、予約に一言を残す列を足す。
--
-- scheduling.bookings に cancel_reason_note（text、NULL 可）を足す。値があるのは、キャンセル済みで cancel_reason が
-- 'other' の予約だけ、500 文字まで（この列だけの CHECK）。cancel_reason の値そのものの CHECK は足さない（許す値を
-- 減らす変更は ADR 0004 の contract。値の集まりは domain の BookingCancelReason と infra の scheduling_values が持つ）。
--
-- NULL はこの版より前のキャンセルと、一言を書かないキャンセル。列を足すだけで、既存の列・行と古い版のアプリの読み書きは
-- そのまま通る。cancel_reason が NULL のとき `cancel_reason = 'other'` は NULL になり CHECK を通ってしまうので、
-- IS NOT NULL を明示する。変更の規約は docs/adr/0004-schema-expand-contract.md（このファイルは適用後に書き換えない）。

ALTER TABLE scheduling.bookings
    ADD COLUMN cancel_reason_note text;

ALTER TABLE scheduling.bookings
    ADD CONSTRAINT bookings_cancel_reason_note_only_when_other
        CHECK (
            cancel_reason_note IS NULL
            OR (
                status = 'cancelled'
                AND cancel_reason IS NOT NULL
                AND cancel_reason = 'other'
                AND char_length(cancel_reason_note) <= 500
            )
        );
