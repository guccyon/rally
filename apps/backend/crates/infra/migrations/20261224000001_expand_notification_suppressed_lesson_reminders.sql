-- notification: 生徒がレッスンのリマインドを切っている間に作らなかったリマインドを、オンに戻したあとで作り直さないための
-- 見送りの印（Issue #1745。判断は docs/adr/0013-lesson-reminder-once-per-booking-timing-recipient.md の決定 5）。
--
-- 1. notification.notifications に suppressed（boolean NOT NULL DEFAULT false）を足す。true の行は「設定がオフで見送った」
--    印で、受け取る人には見せない（一覧・未読の数に出さない。読む側の実装は後の変更で入れる）。
-- 2. 一意索引 notifications_one_per_lesson_reminder は変えない。見送りの行も同じ (予約, 時点, 宛先) の一意に残るので、
--    あとでオンに戻しても挿入は一意に当たり、リマインドは作られない。
--
-- 既定値 false を持つ列を足すだけで、既存の行は false（これまでどおり見せる）になり、古い版のアプリの INSERT は列を
-- 書かなくても通る（ADR 0004 の 2 の緩和）。古い版のアプリは見送りの行を書かない。
-- 変更の規約は docs/adr/0004-schema-expand-contract.md（このファイルは適用後に書き換えない）。

ALTER TABLE notification.notifications
    ADD COLUMN suppressed boolean NOT NULL DEFAULT false;
