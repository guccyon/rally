# 既存機能のユーザーストーリー

- 生徒は、ログアウト前に確定待ちの予約がキャンセルされるので、スロットを押さえ続けない
  - who: 生徒
  - want: ログアウト時に確定待ちの予約をまとめてキャンセルする
  - screen: profile
  - so_that: 確定もキャンセルもできないまま枠を押さえ続けない（#1718）
  - 出どころ: guccyon/rally@e989ed1:apps/student-app/lib/screens/profile_screen.dart#L114-L120
