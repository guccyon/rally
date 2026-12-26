# 製品の概要・対象スポーツ・契約の種別

同じ主題の文書:

- guccyon/rally の README.md
- guccyon/rally の docs/adr/0008-backoffice-separation.md

ここには、上の文書に書かれていない点だけを書く。

## 対象のスポーツとアプリの分担

- スポーツは tennis・golf・baseball・soccer・basketball・swimming の 6 種類。student-app はゴルフを扱わず（golf-app の範囲）、ゴルフを指定すると 422、コーチの提供スポーツからもゴルフを除いて返す。admin-web は 6 種類すべてを扱う
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/interface/src/contract.rs#L31-L86

## 契約種別とスポーツ

- 月額契約はゴルフ以外のスポーツ、ワンショット契約はゴルフだけで結べる。月額は動画とチャットが送り放題、ワンショットは残りの動画添削回数を持つ（Gen1 では型だけ）
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/domain/src/entitlement/entitlement.rs#L8-L66

## 対象スポーツとブランド

- rally の対象はテニス・野球・サッカー・バスケットボール・水泳の生徒。ゴルフは別ブランドの golf-app で、このデザイン正本の対象外
  - 出どころ: guccyon/rally@e989ed1:specs/design/principles.yaml#L12-L14, guccyon/rally@e989ed1:specs/stories/student-resumes-next-action.yaml#L10-L10

## 事業の形と課金

- Rally は生徒とコーチをつなぐ C2C のオンラインレッスン。月額（ゴルフ以外）は動画とチャットが送り放題でビデオ通話だけ暦月の上限（standard 2 回・plus 4 回）。ワンショット（動画添削 1 回ごとの都度課金）はゴルフだけで、ゴルフは別アプリ・別ブランドにする想定（2026-10-29 オーナー）
  - 出どころ: guccyon/rally@e989ed1:specs/product-context.md#L5-L18, guccyon/rally@e989ed1:specs/product-context.md#L28-L34

## 非同期レッスン（動画添削）

- 事業主は動画添削をコアで競合との優位性と位置づける。動画はチャットのメッセージでなく添削依頼の形で上げさせ、添削の回数を管理する。結果はチャットにインラインで出し、やり取りの履歴を大事にする
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0009-subdomain-types.md#L20-L30

## 契約の種別

- 月額契約はゴルフ以外のスポーツ（standard/plus）、ワンショットはゴルフだけで、ゴルフの添削はワンショット決済が確定した動画だけ返せる
  - 出どころ: guccyon/rally@e989ed1:docs/adr/0004-schema-expand-contract.md#L77-L94

## 製品の位置づけ

- rally（オンラインスポーツレッスン Rally）は工場建設のためのデモアプリ（架空）で、運営会社の管理システム（backoffice）の分離は Gen1 では見送り、作るなら別の工場でフルスクラッチの v2 になる見込み（建設者 2026-10-27）。ADR 0008 は将来の参考として残っている
  - 出どころ: guccyon/rally@0005c3a:docs/adr/0008-backoffice-separation.md#L3-L3, guccyon/rally@0005c3a:docs/architecture/product.md#L3-L3

## 生徒アプリの出し方

- 生徒アプリは P0〜P1 では iOS と、スマートフォンのブラウザで開く Web 版（staging の student-web。URL か QR から）で出す。Android アプリは対象外
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/README.md#L3-L3, guccyon/rally@e989ed1:apps/student-app/README.md#L16-L18

## 利用者と画面の原則

- 利用者は 3 種: 生徒（部活・趣味でテニス・野球・サッカー・バスケ・水泳。スマホの student-app）、コーチ（副業が多い。PC の admin-web）、本部の運営（PC の admin-web）。ゴルフは別ブランド golf-app で対象外。原則の優先は 勢いより正確さ（回数・日時・キャンセル規定）> 次の一手を一番前に > 熱い場所は 1 か所 > だれでも使える（48px・200%）> 管理画面は静かに
  - 出どころ: guccyon/rally@154445e:specs/design/principles.yaml#L7-L62

## 月額契約

- Gen1 の月額契約の開始は決済（billing）を扱わず、決済手段もプランの料金も受け取らない。プランの指定を省くと standard。開始と同時に今の暦月の未使用の通話枠ができる
  - 出どころ: guccyon/rally@e989ed1:apps/backend/crates/application/src/entitlement/start_subscription.rs#L19-L30
