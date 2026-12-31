# ADR 0023: 初回レッスン後のフォローのお知らせ（`first_lesson_followup`）の契約と、開封の操作・設定オフなら作らない・スイッチは保存の後続で出す

- 状態: 提案（工場）（2026-12-31、Issue #1464 の t1-a・tk-92、設計書 t-235）
- 関係: ADR 0013（レッスンのリマインド。決定 5 の「設定がオフなら作らない」と同じ扱い）、`specs/contracts/api/student-app/openapi.yaml` の `NotificationKind`・`NotificationDestination`・`openMyNotification`、`specs/glossary.yaml` の `notification`・`notification_settings`
- 番号について: チケットの本文と設計書は「ADR 0019」と書くが、0019（student-cancel-reason）・0020（coach-student-note）・0021（weekly-slot-publication）・0022（coach-reply-phrase）は使用済みのため、空いている 0023 にした。以下の設計書の本文の「ADR 0019」は、この ADR（0023）を指す。

## 決定

1. **開封は専用の操作 `openMyNotification`（POST /notifications/me/{notification_id}/open → 204）で記録する**。`markMyNotificationsRead` は全件を既読にする操作で、どの 1 件を開いたかが分からず、予約のイベントと結べない。開いたお知らせを既読にし、行動イベント `followup_notification.opened` は `first_lesson_followup` の最初の 1 回だけ記録する。何度呼んでもよい。自分のでない・取り下げ済みは 404。
2. **受け取り設定「レッスン後のフォロー」がオフの生徒には、お知らせそのものを作らない**（一覧にも載らない）。ADR 0013 の決定 5（`lesson_reminder`）と同じ扱い。既定はオン。設定の項目 `first_lesson_followup` は任意で、載っていなければ true と読む。
3. **設定画面のスイッチは、backend が設定を保存する後続で出す**。今の backend は新しい項目を黙って捨てるので、保存の前にスイッチを出すと、切っても読み直しでオンに戻る。それまで `notification_settings_screen.dart` の `shownKinds` で除き、スイッチは今の 6 つのままにする。表示名「レッスン後のフォロー」と既定値は `labels_test`・`http_student_api_test` で確かめる。

## 後続の仕事

- `shownKinds` の除外を外し、`notification_settings_screen_test` を 7 つにする（#1473 か #1474 の完了の条件）
- 送信処理（定期の処理が、72 時間後・168 時間後に、次の予約が無い生徒へお知らせを作る。設定オフなら作らない）と、設定の保存（expand）・一意性
- 開封のルート（`openMyNotification` の backend）と行動イベントの発火、開く先へ進む動き（`canOpen` を true にする）
- `events.yaml` への `followup_notification.opened` の追加（`planned_by` の印）と、ストーリー `student-followed-up-after-first-lesson`（子 2）

## 設計書の全文（t-235）

> この件は t-235 を切った件の一部。設計書は t-235 で開発部が書いたもの（この件の範囲に当たるところに従う）。

## 設計書（スパイク 1 回目）

**方針**: t-235 は 2 つの子タスクに切る。事業主が推す案 (a) で承認した（2026-12-29）ので、その形に決めて書き直した。どちらの子も 1 つの流れで作れる大きさで、docs を除いて触る層は 2 つまで。
【子 1: 契約と生徒アプリ（先にマージ）】student-app の openapi に、足すだけの追加を入れる。
- `NotificationKind` に `first_lesson_followup` を足す
- `NotificationSettings`・`UpdateNotificationSettingsRequest` に任意の項目 `first_lesson_followup` を足す（default true。載っていなければ true）
- `NotificationDestinationKind`（`slot_search`|`coach_profile`）と `NotificationDestination` を足し、`Notification.destination` を任意の項目として足す
- お知らせ 1 件を開いたことを伝える新しい操作 `openMyNotification` を足す（POST /notifications/me/{notification_id}/open → 204）
- `NotificationKind` の説明に次を書く: 3 日・7 日の条件、文言の方針、「受け取り設定がオフの生徒にはフォローのお知らせそのものを作らない（一覧にも載らない。lesson_reminder と同じ扱い）」
- 生徒アプリは、契約の試験（contract_test.dart）が通るだけの型を追従させる。表示名は「レッスン後のフォロー」（labels.dart で返し、labels_test で確かめる）、既定値はオン（fromJson で欠けていれば true を、http_student_api_test で確かめる）
- 設定画面のスイッチはまだ出さない。notification_settings_screen.dart で、並べる種類から firstLessonFollowup を除く（shownKinds）。スイッチは、backend が設定を保存するようになる後続（#1473 か #1474）で出す
- glossary・ADR 0019・CHANGELOG も同じ PR で直す
【子 2: 行動イベント・backend の試験・ストーリー（子 1 の後）】
- events.yaml に `followup_notification.opened` を足す。発火するユースケースはまだ無いので、`planned_by: "guccyon/rally#1464"` の印を付ける
- backend の網羅の試験（analytics_emission.rs・analytics_event_payload.rs）は、印の付いたイベントを外して見る。印の付いたイベントが発火の表に載ったら落ちる試験も足す
- ストーリー `student-followed-up-after-first-lesson` を足す（status: draft）
asyncapi・DB・backend の本体は変えない。フォローはリマインド（ADR 0013）と同じく、notification の定時処理がサーバーの記録に問い合わせて作るため。
開封の記録は、backend の新しい操作で行う。開封のルートと発火、設定の保存、スイッチの表示、送信処理は後続の #1473・#1474 で行う。
**直し方**: 直す・足す　**確信度**: 0.80

### 事業主の直し（方針のチェックに添えた決定。この設計書はこれで書き直した）
- claude-on-owner-request: 推す案 (a) で進める。スイッチは backend が設定を保存する後続で出す。受け取り設定がオフの生徒には、フォローのお知らせそのものを作らない（レッスンのリマインドと同じ扱い）
事業主は、書き直す前の方針・体験の変化・確かめたい要件を見たうえで、この直しで進めると答えた。直しに触れていないところには異論が出ていない。書き直しで新しく足したことは、まだ見せていない。

### どの層をどう変えるか
- 契約（specs/contracts/api/student-app/openapi.yaml・子 1）: 足すだけの追加を入れる: NotificationKind の first_lesson_followup、設定とリクエストの任意の first_lesson_followup（default true）、NotificationDestinationKind・NotificationDestination・任意の Notification.destination、POST /notifications/me/{notification_id}/open（openMyNotification）。説明に 3 つを書く: 3 日・7 日の条件、文言の方針、設定がオフならお知らせを作らないこと
- 生徒アプリ（apps/student-app・子 1）: models.dart に種類・設定・開く先の型を足す（設定が欠けていれば true、知らない開く先は null）。labels.dart に「レッスン後のフォロー」とアイコンを足し、canOpen は false にする。設定画面は shownKinds で新しい種類を除き、スイッチは今の 6 つのままにする。contract_test・http_student_api_test・fake・labels_test・notification_settings_screen_test を合わせる
- 文書（子 1）: glossary.yaml の notification と notification_settings に種類を足す。docs/adr/0019 に決定を書く: 開封の操作、設定オフなら作らない、スイッチは保存の後続で出す。CHANGELOG.md の [Unreleased] に行を足す
- 行動イベント（specs/analytics/events.yaml・子 2）: followup_notification.opened を足す（context notification・actor student・required [student_id, notification_id, lesson_id, days_after, destination, occurred_at]・kpi null・planned_by "guccyon/rally#1464"）。冒頭の書き方の説明に planned_by を足す
- backend（試験だけ・子 2）: analytics_emission.rs と analytics_event_payload.rs は、planned_by の付いたイベントを網羅から外す。planned_by が文字列であることと、発火の表に載っていないことを確かめる試験を足す。本体と DB は変えない
- ストーリー・文書（子 2）: specs/stories/student-followed-up-after-first-lesson.yaml を足す（status: draft。known_gaps に、送信・発火・開く先へ進む動き・設定のスイッチが未実装と書く）。stories/README の一覧と、specs/README の planned_by の説明を足す
- 境界間イベント（asyncapi）: 変えない。フォローは ADR 0013 と同じく、notification の定時処理が scheduling と lesson に問い合わせて作る
- DB・インフラ・backend の本体: 変えない。設定の保存（expand）・フォローの一意性・開封のルートは、後続の #1473・#1474 で作る

### 問いへの答え
- q1: このタスクを、1 つの流れで作れる大きさのどの子のタスクに切るか: 2 つに切る（事業主が承認した案 (a)）。
子 1「契約と生徒アプリの追従: フォローのお知らせの種類・設定・開く先・開封の操作」: 触る層は contract と mobile（ほかに docs の glossary・ADR 0019・CHANGELOG）。設定画面のスイッチは出さない（shownKinds で除く）。先にマージする。
子 2「行動イベントとストーリー: フォローのお知らせを開いた（planned_by）」: 触る層は analytics の定義と backend の試験（ほかに docs のストーリー・README）。ストーリーの touches が子 1 の openMyNotification を参照するので、子 1 のマージの後に着手する。
子 3（backend の設定の保存）は作らない。保存とスイッチの表示は後続の #1473 か #1474 で行う。
切った理由: openapi の追加で同期が要るのは student-app だけで、events.yaml の追加で同期が要るのは backend だけ。だから 2 層ずつに分けられ、互いの CI を落とさない。events.yaml に足すと analytics_emission.rs が発火まで求めるので、planned_by の印で網羅から外し、発火は後続に回す。
閉じた PR #1602 の差分は流用してよい。直す所: (1) main の lesson_reminder と合わせる (2) ラベルを「レッスン後のフォロー」にする (3) 開封の操作を足す (4) 設定オフの説明を「お知らせを作らない」にする (5) 設定画面から新しい種類を除く (6) changelog.d をやめて CHANGELOG.md に書く
- （決定）設定画面に「レッスン後のフォロー」のスイッチを出す時期: 事業主の決定（2026-12-29）: 子 1・子 2 では出さない。backend が設定を保存する後続（#1473 か #1474）で出す。それまで表示名と既定値は、labels_test と http_student_api_test で確かめる
- （決定）受け取り設定がオフの生徒への扱い: 事業主の決定（2026-12-29）: フォローのお知らせそのものを作らない（一覧にも載らない）。レッスンのリマインド（ADR 0013 の決定 5）と同じ扱いで、契約の説明と ADR 0019 に書く

### 根拠
- 事業主の決定（2026-12-29、spike.handover の approve）: 推す案 (a) で進める。スイッチは backend が設定を保存する後続で出す。受け取り設定がオフの生徒には、フォローのお知らせそのものを作らない（レッスンのリマインドと同じ扱い）
- 人の答え（2026-12-26 J6）: 表示名「レッスン後のフォロー」、既定値オン
- apps/student-app/test/api/contract_test.dart:79-82: NotificationKind の値は models.dart と完全一致で見る。使う操作は containsAll（95 行以降）で見るので、操作を足すだけなら Dart は変えなくてよい
- apps/student-app/lib/screens/notification_settings_screen.dart:32: スイッチは NotificationKind.values を全部並べる（2026-12-29 の main で確かめた）。種類を足すと、除かない限りスイッチが 1 行増える
- apps/backend/crates/interface/src/notification_settings.rs:39-57・104・129: 設定の本文とリクエストは lesson_reminder までの型付きの項目しか持たない。新しい項目は黙って捨てられるので、保存の前にスイッチを出すと、切っても読み直しでオンに戻る
- apps/student-app/lib/ui/labels.dart:205-211 と test/ui/labels_test.dart:64: ラベルは種類ごとの switch で、試験は全種類のラベルの並びを確かめる。画面に出ない間も、表示名を試験で確かめられる
- apps/backend/crates/application/tests/it/analytics_emission.rs:1-18: events.yaml の全イベントについて、発火するユースケースを求める
- apps/backend/crates/infra/tests/it/analytics_event_payload.rs:181-212: AnalyticsEvent の変種と見本が events.yaml と一致することを求める
- apps/backend/crates/application/tests/it/user_stories.rs:186-218: ストーリーの touches にある operations と events が、openapi と events.yaml にあることを確かめる → ストーリーは子 1・子 2 の両方が入った時点で置く（子 2）
- specs/contracts/api/student-app/openapi.yaml:1391-1414: markMyNotificationsRead は全件を既読にする操作で、どの 1 件を開いたかを特定できない
- specs/contracts/api/student-app/openapi.yaml:2920-3016: lesson_reminder は default true の任意の項目。Notification.booking_id はリマインドだけが持つ（K-0010 の形）
- docs/adr/0013 の決定 1・3・5: リマインドは定期の処理が scheduling に問い合わせて作る（境界間イベントは使わない）。設定が false なら作らない
- docs/adr の最後は 0018（2026-12-29 の main）→ 新しい ADR は 0019
- 閉じた PR #1602: 契約・planned_by・Dart の追従・ストーリーの差分は CI を通っていた。ただし開封の操作が無く、ラベルが人の答えと違い、設定オフの扱いも「お知らせは作る」だった。main はその後 #1475 で lesson_reminder を足したので衝突する
- K-0024（契約を先に）、P-0001（インターフェースを先にマージ）、K-0010（後から足す項目は required にしない）、K-0027（CHANGELOG.md に直接書く）、K-0005（DB は expand）

### 危ういところ
- 人が決めた表示名と既定値は、この 2 つの子では画面に出ない。後続で shownKinds の除外を外し忘れると、スイッチがいつまでも出ない。後続（#1473 か #1474）の完了の条件に「shownKinds の除外を外し、notification_settings_screen_test を 7 つにする」を入れること
- planned_by の印は、発火の網羅の検査をイベントごとに外せる抜け道になる。発火を実装しないまま、印が残り続ける恐れがある。抑えを 2 つ置く: 印の付いたイベントが発火の表に載ったら落ちる試験を足す。印にはチケットを書く。後続の完了の条件に「印を外す」を入れること
- openMyNotification は、backend のルートが無いまま契約に置く。backend が操作を網羅しているかを見る試験は無いので CI は落ちないが、呼ぶと 404 になる期間がある。生徒アプリは子 1 ではこの操作を呼ばない
- x-analytics-events に followup_notification.opened を書くのは子 1、events.yaml に足すのは子 2。その間、名前が片側にしか無い期間がある。両者を突き合わせる検査は今のリポに無いので落ちないが、子 2 は続けてマージする
- docs/adr はすでに 0013・0014 の番号が重なっている。2026-12-29 の main の最後は 0018 なので 0019 とした。子 1 の着手時に、main で番号がまだ空いているかを確かめる
- 子 1 は #1475 の後に着手するという前提だった。#1475 は main に入っている（lesson_reminder がある）。閉じた PR #1602 を流用するときは、その差分と衝突する

### 選ばなかった案
- 1 つの PR に contract・mobile・backend をまとめる（閉じた PR #1602 の形）: 触る層が 3 つで、工場の切る基準を超える。ビルドが着手できなかった理由そのもの
- 案 (b): スイッチを今すぐ出し、backend の設定の保存を子 3 として先に入れる: 事業主が案 (a) を選んだ。domain・infra・interface と DB の expand が増え、子 1 も遅れる
- スイッチを今すぐ出し、backend の保存は後回しにする: backend が新しい項目を黙って捨てるので、切っても読み直しでオンに戻る
- 設定がオフでもお知らせは作り、プッシュ通知だけ送らない（閉じた PR #1602 の扱い）: 事業主が「作らない」（リマインドと同じ）を選んだ
- 子 2 で、開封の操作の backend の実装まで入れて planned_by を使わない: domain・application・interface・infra にまたがり、送信処理（#1473）の前に開封だけを作ることになる。最小限の追従を超える
- 開封の記録に markMyNotificationsRead を流用する: 全件を既読にする操作で、どの 1 件を開いたかが分からない。そのため予約のイベントと結べない
- asyncapi に FollowUpNotificationDue などの境界間イベントを足す: フォローは時間の経過で作るもの。ADR 0013 と同じ、定時処理が問い合わせる形で足りる。購読する側も今は無い
- 3 日後と 7 日後を別の種類（別の設定の項目）にする: 人が決めた受け取り設定は 1 つ（「レッスン後のフォロー」）。日数の区別は、本文・開く先・イベントの days_after で持つ

### ユースケース
- 生徒が初回レッスンの 3 日後に、次の予約が無ければフォローのお知らせを受け取る。開くと、自分のスポーツのスロット検索に進む（後続で実装）
- 3 日後に予約しなかった生徒が 7 日後のお知らせを開くと、担当コーチの紹介に進む。コーチが受付を止めていれば、スロット検索に進む（後続で実装）
- 生徒がお知らせ 1 件を開くと、アプリが openMyNotification を呼ぶ。backend はそのお知らせを既読にし、最初の 1 回だけ followup_notification.opened を記録する（後続で実装）
- 受け取り設定「レッスン後のフォロー」がオフの生徒には、フォローのお知らせが作られない。スイッチは、backend の保存の後続で設定画面に出る
- 古い版のサーバーが first_lesson_followup・destination を返さなくても、アプリは既定（オン・開く先なし）で読む

### インターフェース
- POST /notifications/me/{notification_id}/open（operationId openMyNotification・x-context notification・x-analytics-events [followup_notification.opened]）→ 204 本文なし。何度呼んでもよく、そのお知らせを既読にする。行動イベントを記録するのは first_lesson_followup の最初の 1 回だけ。401 Unauthorized／403 Forbidden（生徒以外）／404 not_found（自分のでない・取り下げ済み）
- schema NotificationKind enum に first_lesson_followup を足す（ほかの値は今のまま）。説明に、設定が false ならお知らせを作らないと書く
- schema NotificationSettings.first_lesson_followup: boolean（任意・default true・載っていなければ true）。UpdateNotificationSettingsRequest.first_lesson_followup: boolean（任意）
- schema NotificationDestinationKind: string enum [slot_search, coach_profile]（値は今後足しうる。未知の値は開く先なしとして読む）
- schema NotificationDestination: {kind: NotificationDestinationKind（必須）, sport?: Sport（slot_search なら必ず）, coach_id?: string uuid（coach_profile なら必ず）}
- schema Notification.destination?: NotificationDestination（任意。今は first_lesson_followup だけが持つ。booking_id は今のまま）
- events.yaml: followup_notification.opened {context: notification, actor: student, required: [student_id, notification_id, lesson_id, days_after(3|7), destination(slot_search|coach_profile), occurred_at], kpi: null, planned_by: "guccyon/rally#1464"}
- Dart（models.dart）: NotificationKind.firstLessonFollowup('first_lesson_followup')。NotificationSettings.firstLessonFollowup（fromJson で欠けていれば true）。UpdateNotificationSettingsRequest.firstLessonFollowup（bool?）。ApiNotification.destination（NotificationDestination?）。enum NotificationDestinationKind {slotSearch, coachProfile} と static tryFromWire(String) → NotificationDestinationKind?。class NotificationDestination {kind, Sport? sport, String? coachId} と static tryFromJson(Object?) → NotificationDestination?
- Dart（labels.dart）: notificationKindLabel(NotificationKind.firstLessonFollowup) → 'レッスン後のフォロー'
- Dart（notification_settings_screen.dart）: static final shownKinds = NotificationKind.values から firstLessonFollowup を除いたもの。for ループは shownKinds を回す（後続で除外を外す）
- Rust 試験: analytics_emission.rs の events_yaml() は planned_by の付いたものを除く。#[test] planned_events_are_not_in_the_table を足す。analytics_event_payload.rs の samples_cover_every_event_of_events_yaml も planned_by を除く

### 変わる見込みのファイル
- specs/contracts/api/student-app/openapi.yaml
- apps/student-app/lib/api/models.dart
- apps/student-app/lib/ui/labels.dart
- apps/student-app/lib/screens/notifications_screen.dart
- apps/student-app/lib/state/notifications.dart
- apps/student-app/lib/screens/notification_settings_screen.dart
- apps/student-app/test/api/contract_test.dart
- apps/student-app/test/api/http_student_api_test.dart
- apps/student-app/test/screens/notification_settings_screen_test.dart
- apps/student-app/test/support/fake_student_api.dart
- apps/student-app/test/ui/labels_test.dart
- specs/glossary.yaml
- docs/adr/0019-first-lesson-followup-notification.md
- CHANGELOG.md
- specs/analytics/events.yaml
- apps/backend/crates/application/tests/it/analytics_emission.rs
- apps/backend/crates/infra/tests/it/analytics_event_payload.rs
- specs/README.md
- specs/stories/student-followed-up-after-first-lesson.yaml
- specs/stories/README.md

プロンプトの版: 11ab67520eed

### 保守する仕様への反映（ビルドが実装と同じ PR に入れる）
- docs/adr/0019-first-lesson-followup-notification.md: この設計書の全文（ワークベンチの設計書の最新の版）を残す
- specs/stories/: student-followed-up-after-first-lesson を増やす（新しいストーリー）（子 2 で足す（status: draft）。known_gaps に、送信・開く先へ進む動き・発火・設定のスイッチが後続と書く。must_not に「設定オフの生徒にフォローのお知らせを作らない」を入れる）

## チケットに人が書いたコメント（古い順。事業主の答えと直しは決定として扱う）

<ticket-comments>
- guccyon: 工場がジョブ 8891 として受け付けました（attempt 1）。着手できるかを判定し、実装役・プロダクトデザイナー・デザインシステムのデザイナーのどれに回すかを決めます。
- guccyon: プランナー（ジョブ 8891）: 着手できます。経路は **実装役** です。

#1464 の t1。student-app の契約（お知らせの種類・設定・開く先）、ストーリー、行動イベントを足す。画面がなく追加だけなので implement 1 役で進める。同じ契約ファイルを #1475 が触るため、その後に着手する。

- 実装役（light）: student-app openapi にフォローのお知らせの種類・設定項目・開く先を足し、ストーリーと行動イベントを置く。画面がなく、契約・ストーリー・分析定義の文書的な追加だけなので実装役 1 人で足りる

とらなかった経路:
- プロダクトデザイナー → 実装役: 画面を作らず、契約と定義の追加だけなのでデザイン役は要らない

要件とユーザーストーリーを本文の「要件とユーザーストーリー（プランナー）」の節に書きました（ストーリー: 増やす `student-followed-up-after-first-lesson`、守る `student-books-after-first-lesson`、契約の差分 2）。

ワークフローの宣言（ADR 0038。衝突の解消・費用の上限・着手・飛ばしは指示役が守らせる。ほかの上限は記録だけ）:
- design_system: 飛ばす（standard）。デザインなし
- ui_design: 飛ばす（standard）。画面なし
- implement: 動かす（light）。契約・ストーリー・イベント定義の追加
- checks: 動かす（standard）。常に
- inspect: 動かす（light）。契約の互換を確認
- judge: 条件で動く（standard）。指摘があれば動く
- merge: 動かす（standard）。常に
- qa: 飛ばす（standard）。契約と文書だけで動く画面がない
- ship: 飛ばす（standard）。後続タスクと一緒に出す
- learn: 動かす（standard）。常に
- 上限: 衝突の解消 4、CI 落ちの直し 2、検査の指摘の直し 2、途中終了の続き 1、QA のやり直し 1、judge のやり直し 1、実装のターン 40、実装の費用 3、チケット全体の費用 6
- 着手: #1475 の後（#1475 が同じ student-app openapi と asyncapi を編集しており、同じ通知スキーマ周辺の衝突を避ける）
- 渡し先: 出荷 train、Learn signals

<sub>Plan 14892</sub>
- guccyon: 工場がジョブ 9215 として受け付けました（attempt 1）。PR 作成まで自動で進めます。
- guccyon: ジョブ 9215 は failed（timeout）。`factoryctl rerun 9215` で再実行できます。

```
[worker] job=9215 repo=guccyon/rally issue=#1472 model=claude-opus-5-5 max_turns=120 engine=guccyon/factory-engine@main

```
- guccyon: ジョブ 9224 が PR を作成しました: https://github.com/guccyon/rally/pull/1602
消費: 2,523,971 tokens（予算 2,000,000）
- guccyon: ジョブ 9231 が PR https://github.com/guccyon/rally/pull/1602 の続き（CI 落ちの直し）を同じブランチに push しました。
消費: 3,720,648 tokens（予算 2,000,000）
- guccyon: 緊急のジョブ 9385 を先に流すため、ジョブ 9341 を止めて順番待ちに戻しました（ジョブ 9386）。止めた時点までの作業は捨てて、最初からやり直します。
- guccyon: ジョブ 9386 が PR https://github.com/guccyon/rally/pull/1602 の続き（衝突の解消）を同じブランチに push しました。
消費: 124,200 tokens（予算 2,000,000）
- guccyon: ジョブ 9427 が PR https://github.com/guccyon/rally/pull/1602 の続き（検査の指摘の直し）を同じブランチに push しました。
消費: 1,292,631 tokens（予算 2,000,000）
</ticket-comments>
