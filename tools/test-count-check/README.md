# test-count-check

PR が変えた試験ファイルの「試験の場合の数」と「assert の数」を、基準のブランチと比べる。どちらかが減っていて、PR 本文に減らした理由の欄が無ければ落とす（知見 KR-LSD-20261226-002-1 の担保。F4・F5 で検査役の目を絞っても、試験が痩せていないことを機械で押さえる）。

決定的（LLM を使わない）。依存は node と git だけ（`npm ci` は要らない）。CI は `.github/workflows/test-count-check.yml`。

## 数える規則

比べるのは、基準のブランチと head の分かれ目（merge-base）と head。`git diff base...head` と同じ範囲で、基準側だけで起きた変更は見ない。PR が変えていない試験ファイルは見ない。ファイルごとに比べる（別のファイルに足しても、減ったファイルは落ちる）。

### 試験ファイルの見分け方

| 言語 | 試験ファイル |
|---|---|
| Rust | `.rs` のうち、試験の印（`#[test]`・`#[sqlx::test]`・`#[tokio::test(...)]` など、`#[…::test…]`）があるもの。印が base にだけあるファイルも対象 |
| Dart | `*_test.dart` |
| TypeScript | `*.test.ts`・`*.test.tsx` |
| Node | `*.test.mjs`・`*.test.js` |
| Python | `test_*.py` |

名前がこれらに当たらないもの（本体・補助・文書）は、中に試験らしい文字があっても数えない。

### 試験の場合の数・assert の数

コメントと文字列の中身は数えない（試験をコメントアウトして減らしても減ったと見る）。

| 言語 | 試験の場合 | assert |
|---|---|---|
| Rust | 試験の印 1 つ | `assert!`・`assert_eq!`・`assert_ne!`・`debug_assert*!` など assert で始まるマクロ |
| Dart | `test(`・`testWidgets(`・`blocTest(`（`group(` は数えない） | `expect(`・`expectLater(` |
| TypeScript・Node | `it(`・`test(`（`.each`・`.skip`・`.only` などを付けたものも 1 つ） | `assert(`・`assert.<名前>(`・`t.assert.<名前>(`・`expect(` |
| Python | `def test…(`（unittest のメソッドを含む） | `assert` 文・`self.assert<名前>(` |

Rust は試験の印が 1 つも無いファイルは試験ファイルでないので、assert も数えない。

### 名前の変更と消したファイル

- 名前の変更（`git diff` が rename と見たもの。中身が 3 割以上似ていること）は、元のパスの数と先のパスの数を比べる（先の名前が試験ファイルの名前でなくなっても、元の言語で数える）。中身が同じなら通り、減らしていれば先のパスで落ちる
- 足したファイルは、基準側を 0 として比べるので通る
- 消したファイルは、head 側を 0 として比べるので落ちる（理由の欄があれば通る）

## 理由の欄の書き方

減らすなら、PR 本文に次の見出しと理由を書く。

```markdown
### 試験を減らした理由

同じ事を確かめる試験が 2 つあったので 1 つにまとめた。
```

- 見出しの下に、次の見出しより前に 1 行以上の中身が要る（見出しだけ・空白行だけは落ちる）
- `## 工場の記録` より後ろにある欄は見ない（機械が足した文で通さないため）
- HTML コメント（`<!-- -->`）は中身に数えない
- 本文だけを直しても、`edited` で走り直す

## 終了コード

- 0 = 通る（減ったファイルが無い、または理由の欄がある）
- 1 = 通らない（減ったファイルがあり、理由の欄が無い）。減ったファイルごとに `::error file=<パス>::試験の場合 2→1、assert 5→3` を出す。理由の欄があって通るときも、減ったファイルの一覧は出す
- 2 = 読めなかった（存在しない ref・git のリポジトリでない場所など）。黙って通さない

## 手元での走らせ方

```sh
# 自己試験
cd tools/test-count-check && node --test

# PR の差分を検査する（本文は標準入力）
printf '%s' "$(gh pr view --json body -q .body)" | node tools/test-count-check/check.mjs --base origin/main --head HEAD
```

`--summary <ファイル>` を渡すと、結果をそのファイルに追記する（CI は `$GITHUB_STEP_SUMMARY`）。

## ブランチ保護

このチェック（`test-count-check`）を必須にするかどうかは、リポジトリのブランチ保護で人が設定する。この PR では登録していない。
