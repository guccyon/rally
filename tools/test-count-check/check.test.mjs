// test-count-check（PR が変えた試験ファイルの試験の場合の数と assert の数が減っていないか）の受け入れの試験。
// 手本は tools/changelog-check/check.test.mjs。一時ディレクトリに git リポを作り、base と head のコミットを作って、
// check.mjs を子プロセスで走らせて終了コードと出力を見る。リポジトリの外の設定・ファイルには頼らない（K-0186）。
//
// check.mjs の呼び出しの形（この試験が前提にする入口）:
//   node check.mjs --base <ref> --head <ref> [--summary <ファイル>]    # PR 本文は標準入力
//   終了コード 0 = 通る / 1 = 落ちる / 2 = 読めなかった
//
// 受け入れ条件の番号（試験名の頭の [条件N]）:
//   1 対象のファイル / 2 試験の場合の数 / 3 assert の数 / 4 比べ方 / 5 理由の欄
//   6 判定と出力 / 7 CI（起動条件）/ 8 CI（権限・本文の渡し方）/ 9 ツールの自己試験が CI で走る / 10 文書
import assert from "node:assert/strict";
import { spawnSync, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, describe, test } from "node:test";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const CHECK = join(HERE, "check.mjs");
const REPO_ROOT = join(HERE, "..", "..");

// ---------------------------------------------------------------- 一時の git リポ

const tmpDirs = [];
after(() => {
  for (const d of tmpDirs) rmSync(d, { recursive: true, force: true });
});

function write(dir, path, text) {
  mkdirSync(join(dir, path, ".."), { recursive: true });
  writeFileSync(join(dir, path), text);
}

/**
 * main に base のファイルを置いて 1 コミット、そこから pr ブランチを切って head の変更を 1 コミット。
 * head: パス → 中身（null は消す）。renames: [[元, 先]]（head の中身を書く前に git mv する）。
 * mainAfter: PR を切った後に main に足す変更（merge-base の試験用）。
 */
function makeRepo({ base = {}, head = {}, renames = [], mainAfter = null } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "test-count-check-"));
  tmpDirs.push(dir);
  const g = (...args) => execFileSync("git", ["-C", dir, ...args], { encoding: "utf8" });
  g("init", "-q", "-b", "main");
  g("config", "user.email", "test@example.invalid");
  g("config", "user.name", "test");
  g("config", "commit.gpgsign", "false");
  write(dir, "README.md", "# 試験用のリポ\n");
  for (const [p, text] of Object.entries(base)) write(dir, p, text);
  g("add", "-A");
  g("commit", "-q", "-m", "base");
  g("checkout", "-q", "-b", "pr");
  for (const [from, to] of renames) {
    mkdirSync(join(dir, to, ".."), { recursive: true });
    g("mv", from, to);
  }
  for (const [p, text] of Object.entries(head)) {
    if (text === null) rmSync(join(dir, p), { force: true });
    else write(dir, p, text);
  }
  g("add", "-A");
  g("commit", "-q", "-m", "head", "--allow-empty");
  if (mainAfter) {
    g("checkout", "-q", "main");
    for (const [p, text] of Object.entries(mainAfter)) {
      if (text === null) rmSync(join(dir, p), { force: true });
      else write(dir, p, text);
    }
    g("add", "-A");
    g("commit", "-q", "-m", "main moved");
    g("checkout", "-q", "pr");
  }
  return dir;
}

function runCheck(dir, { base = "main", head = "pr", body = "", extra = [] } = {}) {
  // check.mjs が無い間に「終了コード 1 = 落ちる」の試験が node の起動失敗で偶然通らないようにする
  assert.ok(existsSync(CHECK), `check.mjs がまだ無い: ${CHECK}`);
  const r = spawnSync(process.execPath, [CHECK, "--base", base, "--head", head, ...extra], {
    cwd: dir,
    input: body,
    encoding: "utf8",
  });
  return { code: r.status, stdout: r.stdout, stderr: r.stderr, out: `${r.stdout}\n${r.stderr}` };
}

function expectFail(r, path) {
  assert.equal(r.code, 1, r.out);
  assert.match(r.out, new RegExp(`::error file=${path.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}::`), r.out);
}

function expectPass(r) {
  assert.equal(r.code, 0, r.out);
  assert.doesNotMatch(r.out, /::error/, r.out);
}

// ---------------------------------------------------------------- 言語ごとの試験ファイルの生成
// gen(cases, { comments }) : cases は試験 1 つごとの assert の数の並び。例 [2, 1] は 2 つの試験（assert が 2 つと 1 つ）

const lines = (n, f) => Array.from({ length: n }, (_, i) => f(i)).join("");

const GEN = {
  rust: (cases, { comments = false } = {}) =>
    `pub fn answer() -> u32 {\n    42\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n` +
    cases
      .map((n, i) => {
        const attr = i % 2 === 1 ? `#[tokio::test(flavor = "multi_thread")]\n    async fn case_${i}() {` : `#[test]\n    fn case_${i}() {`;
        const macros = ["assert_eq!(answer(), 42);", "assert!(answer() > 0);", "assert_ne!(answer(), 0);"];
        return `    ${attr}\n${lines(n, (k) => `        ${macros[k % 3]}\n`)}    }\n\n`;
      })
      .join("") +
    `}\n` +
    (comments ? `// #[test]\n// fn commented_out() {\n//     assert_eq!(1, 1);\n// }\n` : ""),
  rustIt: (cases, { comments = false } = {}) =>
    `use std::fs;\n\n` +
    cases
      .map((n, i) => `#[test]\nfn arch_${i}() {\n${lines(n, () => `    assert!(fs::metadata(".").is_ok());\n`)}}\n\n`)
      .join("") +
    (comments ? `// #[test]\n// assert!(false);\n` : ""),
  dart: (cases, { comments = false } = {}) =>
    `import 'package:flutter_test/flutter_test.dart';\n\nvoid main() {\n  group('画面', () {\n` +
    cases
      .map((n, i) =>
        i % 2 === 1
          ? `    testWidgets('case ${i}', (tester) async {\n${lines(n, () => `      await expectLater(Future.value(1), completion(1));\n`)}    });\n`
          : `    test('case ${i}', () {\n${lines(n, () => `      expect(1, 1);\n`)}    });\n`,
      )
      .join("") +
    `  });\n}\n` +
    (comments ? `// test('commented out', () {\n//   expect(1, 1);\n// });\n` : ""),
  ts: (cases, { comments = false } = {}) =>
    `import { describe, expect, it, test } from "vitest";\n\ndescribe("画面", () => {\n` +
    cases
      .map((n, i) => {
        const fn = i % 3 === 0 ? "it" : i % 3 === 1 ? "test" : "it.skip";
        return `  ${fn}("case ${i}", () => {\n${lines(n, () => `    expect(1).toBe(1);\n`)}  });\n`;
      })
      .join("") +
    `});\n` +
    (comments ? `// it("commented out", () => {\n//   expect(1).toBe(1);\n// });\n` : ""),
  mjs: (cases, { comments = false } = {}) =>
    `import assert from "node:assert/strict";\nimport { test } from "node:test";\n\n` +
    cases
      .map(
        (n, i) =>
          `test("case ${i}", (t) => {\n${lines(n, (k) => (k % 2 === 0 ? `  assert.equal(1, 1);\n` : `  t.assert.ok(true);\n`))}});\n\n`,
      )
      .join("") +
    (comments ? `// test("commented out", () => {\n//   assert.equal(1, 1);\n// });\n` : ""),
  py: (cases, { comments = false } = {}) =>
    `def answer():\n    return 42\n\n\n` +
    cases.map((n, i) => `def test_case_${i}():\n${lines(n, () => `    assert answer() == 42\n`)}    pass\n\n\n`).join("") +
    (comments ? `# def test_commented_out():\n#     assert answer() == 42\n` : ""),
};

const SPECS = [
  { name: "Rust（src のインライン #[cfg(test)]）", gen: GEN.rust, path: "apps/backend/crates/domain/src/money.rs" },
  { name: "Rust（crates/*/tests/*.rs）", gen: GEN.rustIt, path: "apps/backend/crates/architecture/tests/layers.rs" },
  { name: "Dart（*_test.dart）", gen: GEN.dart, path: "apps/student-app/test/widgets/home_test.dart" },
  { name: "TypeScript（*.test.ts）", gen: GEN.ts, path: "apps/admin-web/tests/orders.test.ts" },
  { name: "TypeScript（*.test.tsx）", gen: GEN.ts, path: "apps/admin-web/tests/OrderList.test.tsx" },
  { name: "Node（*.test.mjs）", gen: GEN.mjs, path: "tools/sample-tool/check.test.mjs" },
  { name: "Node（*.test.js）", gen: GEN.mjs, path: "apps/sample/lib/util.test.js" },
  { name: "Python（test_*.py）", gen: GEN.py, path: "tools/sample-tool/test_check.py" },
];

const NO_REASON = "## 概要\n\n試験を整理した。\n\n## 対応内容\n\n- 整理\n";
const WITH_REASON = "## 概要\n\n試験を整理した。\n\n### 試験を減らした理由\n\n同じ事を確かめる試験が 2 つあったので 1 つにまとめた。\n\n## 対応内容\n\n- 整理\n";

// ---------------------------------------------------------------- 条件 1〜4: 言語ごとの数え方と比べ方

for (const spec of SPECS) {
  describe(`${spec.name}`, () => {
    const baseFiles = (cases = [2, 2], opts) => ({ [spec.path]: spec.gen(cases, opts) });

    test("[条件2・4・6] 試験の場合の数だけが減る（assert の数は減らない）と落ちる", () => {
      // 場合 2→1、assert 4→4
      const dir = makeRepo({ base: baseFiles([2, 2]), head: baseFiles([4]) });
      const r = runCheck(dir, { body: NO_REASON });
      expectFail(r, spec.path);
      assert.match(r.out, /2→1/, r.out);
    });

    test("[条件3・4・6] assert の数だけが減る（試験の場合の数は同じ）と落ちる", () => {
      // 場合 2→2、assert 4→3
      const dir = makeRepo({ base: baseFiles([2, 2]), head: baseFiles([2, 1]) });
      const r = runCheck(dir, { body: NO_REASON });
      expectFail(r, spec.path);
      assert.match(r.out, /4→3/, r.out);
    });

    test("[条件3・4] assert を 1 つも持たない試験に差し替えて assert が 0 になっても落ちる", () => {
      const dir = makeRepo({ base: baseFiles([1]), head: baseFiles([0]) });
      expectFail(runCheck(dir, { body: NO_REASON }), spec.path);
    });

    test("[条件4・6] 数が同じ（書き直しだけ）なら通る", () => {
      const dir = makeRepo({ base: baseFiles([2, 1]), head: baseFiles([1, 2]) });
      expectPass(runCheck(dir, { body: NO_REASON }));
    });

    test("[条件4・6] 場合も assert も増えれば通る", () => {
      const dir = makeRepo({ base: baseFiles([2, 2]), head: baseFiles([2, 2, 1]) });
      expectPass(runCheck(dir, { body: NO_REASON }));
    });

    test("[条件1・4] 試験ファイルを足した PR は通る（base 側は 0）", () => {
      const dir = makeRepo({ base: {}, head: baseFiles([1, 1]) });
      expectPass(runCheck(dir, { body: NO_REASON }));
    });

    test("[条件1・4・6] 試験ファイルを消した PR は落ちる（head 側は 0）", () => {
      const dir = makeRepo({ base: baseFiles([1, 1]), head: { [spec.path]: null } });
      expectFail(runCheck(dir, { body: NO_REASON }), spec.path);
    });

    test("[条件1・4・5] 試験ファイルを消しても理由の欄があれば通る", () => {
      const dir = makeRepo({ base: baseFiles([1, 1]), head: { [spec.path]: null } });
      expectPass(runCheck(dir, { body: WITH_REASON }));
    });

    test("[条件2・3] コメント行の試験・assert は数えない（コメントを消すだけの PR は通る）", () => {
      const dir = makeRepo({ base: baseFiles([1, 1], { comments: true }), head: baseFiles([1, 1]) });
      expectPass(runCheck(dir, { body: NO_REASON }));
    });

    test("[条件2・3・4] 試験をコメントアウトして減らしても落ちる", () => {
      const dir = makeRepo({ base: baseFiles([1, 1]), head: baseFiles([1], { comments: true }) });
      expectFail(runCheck(dir, { body: NO_REASON }), spec.path);
    });

    test("[条件1・4] 名前を変えただけ（中身は同じ）なら通る", () => {
      const to = spec.path.replace(/([^/]+)(\.[^.]+)$/, "renamed_$1$2");
      const dir = makeRepo({ base: baseFiles([2, 2]), head: {}, renames: [[spec.path, to]] });
      expectPass(runCheck(dir, { body: NO_REASON }));
    });

    test("[条件1・4・6] 名前を変えて試験も減らしたら、元のパスと比べて落ちる（先のパスを出す）", () => {
      const to = spec.path.replace(/([^/]+)(\.[^.]+)$/, "renamed_$1$2");
      const dir = makeRepo({ base: baseFiles([2, 2]), head: { [to]: spec.gen([2, 1]) }, renames: [[spec.path, to]] });
      expectFail(runCheck(dir, { body: NO_REASON }), to);
    });

    test("[条件4・5] 減っていても理由の欄があれば通る", () => {
      const dir = makeRepo({ base: baseFiles([2, 2]), head: baseFiles([2, 1]) });
      expectPass(runCheck(dir, { body: WITH_REASON }));
    });
  });
}

// ---------------------------------------------------------------- 条件 1: 対象のファイルの見分け

describe("[条件1] 対象のファイルの見分け", () => {
  test("[条件1] 試験ファイルでないもの（本体・補助・文書）は、試験らしい文字があっても数えない", () => {
    const base = {
      "apps/admin-web/src/util.ts": 'export const s = "it(\\"x\\") expect(1)";\nit("a", () => { expect(1); });\n',
      "apps/admin-web/tests/helpers.ts": 'export function it2() {}\nit("h", () => { expect(1); });\n',
      "tools/sample-tool/helper.py": "def test_like():\n    assert 1\n",
      "docs/notes.md": "```ts\nit('a', () => { expect(1) })\n```\n",
      "apps/backend/crates/domain/src/plain.rs": "pub fn f() {\n    assert!(true);\n    assert_eq!(1, 1);\n}\n",
    };
    const head = {
      "apps/admin-web/src/util.ts": "export const s = 1;\n",
      "apps/admin-web/tests/helpers.ts": "export function it2() {}\n",
      "tools/sample-tool/helper.py": "def test_like():\n    pass\n",
      "docs/notes.md": "なし\n",
      "apps/backend/crates/domain/src/plain.rs": "pub fn f() {}\n",
    };
    expectPass(runCheck(makeRepo({ base, head }), { body: NO_REASON }));
  });

  test("[条件1] 試験の印（#[test]）の無い .rs の assert は数えない。印がある .rs は src にあっても数える", () => {
    const plain = { "apps/backend/src/lib.rs": "pub fn f() {\n    assert!(true);\n}\n" };
    expectPass(runCheck(makeRepo({ base: plain, head: { "apps/backend/src/lib.rs": "pub fn f() {}\n" } }), { body: NO_REASON }));
    const withTests = { "apps/backend/src/lib.rs": GEN.rust([1, 1]) };
    expectFail(
      runCheck(makeRepo({ base: withTests, head: { "apps/backend/src/lib.rs": GEN.rust([1]) } }), { body: NO_REASON }),
      "apps/backend/src/lib.rs",
    );
  });

  test("[条件1・2] #[sqlx::test] と引数つきの #[tokio::test(...)] も試験の印として数える", () => {
    const rs = (n) =>
      Array.from({ length: n }, (_, i) =>
        i % 2 === 0 ? `#[sqlx::test]\nasync fn db_${i}(pool: PgPool) {\n    assert!(true);\n}\n\n` : `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]\nasync fn rt_${i}() {\n    assert!(true);\n}\n\n`,
      ).join("");
    const path = "apps/backend/crates/infra/src/repo.rs";
    expectFail(runCheck(makeRepo({ base: { [path]: rs(3) }, head: { [path]: rs(2) } }), { body: NO_REASON }), path);
    expectPass(runCheck(makeRepo({ base: { [path]: rs(2) }, head: { [path]: rs(3) } }), { body: NO_REASON }));
  });

  test("[条件1] 試験の印が head から全部無くなった .rs（base にだけ印がある）も対象で、落ちる", () => {
    const path = "apps/backend/crates/domain/src/money.rs";
    const dir = makeRepo({ base: { [path]: GEN.rust([1, 1]) }, head: { [path]: "pub fn answer() -> u32 {\n    42\n}\n" } });
    expectFail(runCheck(dir, { body: NO_REASON }), path);
  });

  test("[条件1] PR が変えていない試験ファイルは、数が少なくても見ない", () => {
    const base = {
      "apps/admin-web/tests/untouched.test.ts": GEN.ts([1]),
      "apps/admin-web/tests/touched.test.ts": GEN.ts([1]),
    };
    const head = { "apps/admin-web/tests/touched.test.ts": GEN.ts([1, 1]) };
    const r = runCheck(makeRepo({ base, head }), { body: NO_REASON });
    expectPass(r);
    assert.doesNotMatch(r.out, /untouched/, r.out);
  });

  test("[条件1] 差分は merge-base から。PR の後に既定ブランチ側で試験が減っても PR のものとして見ない", () => {
    const path = "apps/admin-web/tests/shared.test.ts";
    const other = "apps/admin-web/tests/other.test.ts";
    const dir = makeRepo({
      base: { [path]: GEN.ts([2, 2]), [other]: GEN.ts([1]) },
      head: { [other]: GEN.ts([1, 1]) },
      mainAfter: { [path]: GEN.ts([1]) },
    });
    expectPass(runCheck(dir, { body: NO_REASON }));
  });
});

// ---------------------------------------------------------------- 条件 2・3: 数え方の細部

describe("[条件2・3] 数え方の細部", () => {
  test("[条件2] Dart: group( は試験の場合に数えない（group をまとめ直しても通る）", () => {
    const path = "apps/student-app/test/a_test.dart";
    const two = `import 'package:flutter_test/flutter_test.dart';\nvoid main() {\n  group('a', () {\n    test('x', () {\n      expect(1, 1);\n    });\n  });\n  group('b', () {\n    test('y', () {\n      expect(1, 1);\n    });\n  });\n}\n`;
    const one = `import 'package:flutter_test/flutter_test.dart';\nvoid main() {\n  group('ab', () {\n    test('x', () {\n      expect(1, 1);\n    });\n    test('y', () {\n      expect(1, 1);\n    });\n  });\n}\n`;
    expectPass(runCheck(makeRepo({ base: { [path]: two }, head: { [path]: one } }), { body: NO_REASON }));
  });

  test("[条件2] TypeScript: it.each・it.skip・test.only などの修飾つきも 1 つの場合として数える", () => {
    const path = "apps/admin-web/tests/mod.test.ts";
    const mk = (decls) => `import { it, test } from "vitest";\n${decls.join("\n")}\n`;
    const base = mk(['it.each([1, 2])("a %s", () => {});', 'test.only("b", () => {});', 'it.skip("c", () => {});']);
    const head = mk(['it.each([1, 2])("a %s", () => {});', 'test.only("b", () => {});']);
    expectFail(runCheck(makeRepo({ base: { [path]: base }, head: { [path]: head } }), { body: NO_REASON }), path);
  });

  test("[条件3] TypeScript・Node: assert( と assert.<名前>( と t.assert.<名前>( を assert として数える", () => {
    const path = "tools/sample-tool/asserts.test.mjs";
    const mk = (body) => `import assert from "node:assert/strict";\nimport { test } from "node:test";\ntest("a", (t) => {\n${body}});\n`;
    const base = mk("  assert(true);\n  assert.equal(1, 1);\n  t.assert.ok(true);\n");
    const r = runCheck(makeRepo({ base: { [path]: base }, head: { [path]: mk("  assert(true);\n  assert.equal(1, 1);\n") } }), { body: NO_REASON });
    expectFail(r, path);
    assert.match(r.out, /3→2/, r.out);
  });

  test("[条件3] Rust: assert_eq!・assert_ne!・assert! など assert で始まるマクロを数える", () => {
    const path = "apps/backend/crates/domain/src/m.rs";
    const mk = (macros) => `#[test]\nfn a() {\n${macros.map((m) => `    ${m}\n`).join("")}}\n`;
    const all = ["assert!(true);", "assert_eq!(1, 1);", "assert_ne!(1, 2);"];
    expectFail(runCheck(makeRepo({ base: { [path]: mk(all) }, head: { [path]: mk(all.slice(0, 2)) } }), { body: NO_REASON }), path);
  });

  test("[条件3] Python: assert 文と self.assert<名前>( を数える（unittest の試験メソッドも場合に数える）", () => {
    const path = "tools/sample-tool/test_unittest_style.py";
    const mk = (n) =>
      `import unittest\n\n\nclass T(unittest.TestCase):\n    def test_a(self):\n        assert True\n${Array.from({ length: n }, () => "        self.assertEqual(1, 1)\n").join("")}`;
    expectFail(runCheck(makeRepo({ base: { [path]: mk(2) }, head: { [path]: mk(1) } }), { body: NO_REASON }), path);
    expectPass(runCheck(makeRepo({ base: { [path]: mk(1) }, head: { [path]: mk(2) } }), { body: NO_REASON }));
  });

  test("[条件3] Dart: expect( と expectLater( を assert として数える", () => {
    const path = "apps/student-app/test/e_test.dart";
    const mk = (body) => `import 'package:flutter_test/flutter_test.dart';\nvoid main() {\n  test('a', () async {\n${body}  });\n}\n`;
    const base = mk("    expect(1, 1);\n    await expectLater(Future.value(1), completion(1));\n");
    expectFail(runCheck(makeRepo({ base: { [path]: base }, head: { [path]: mk("    expect(1, 1);\n") } }), { body: NO_REASON }), path);
  });
});

// ---------------------------------------------------------------- 条件 4: ファイルごとの比べ

describe("[条件4] 比べ方", () => {
  test("[条件4] ファイルごとに比べる。あるファイルの試験を消して別のファイルに足しても、減ったファイルは落ちる", () => {
    const a = "apps/admin-web/tests/a.test.ts";
    const b = "apps/admin-web/tests/b.test.ts";
    const dir = makeRepo({
      base: { [a]: GEN.ts([1, 1]), [b]: GEN.ts([1]) },
      head: { [a]: GEN.ts([1]), [b]: GEN.ts([1, 1, 1]) },
    });
    const r = runCheck(dir, { body: NO_REASON });
    expectFail(r, a);
    assert.doesNotMatch(r.out, /::error file=apps\/admin-web\/tests\/b\.test\.ts::/, r.out);
  });

  test("[条件4・6] 減ったファイルが複数あれば、ファイルごとに ::error を出す", () => {
    const a = "apps/admin-web/tests/a.test.ts";
    const b = "tools/sample-tool/test_b.py";
    const dir = makeRepo({
      base: { [a]: GEN.ts([1, 1]), [b]: GEN.py([1, 1]) },
      head: { [a]: GEN.ts([1]), [b]: GEN.py([1]) },
    });
    const r = runCheck(dir, { body: NO_REASON });
    expectFail(r, a);
    assert.match(r.out, /::error file=tools\/sample-tool\/test_b\.py::/, r.out);
  });
});

// ---------------------------------------------------------------- 条件 5: 理由の欄

describe("[条件5] 理由の欄", () => {
  const path = "apps/admin-web/tests/orders.test.ts";
  const decreased = () => makeRepo({ base: { [path]: GEN.ts([2, 2]) }, head: { [path]: GEN.ts([1]) } });

  test("[条件5] `### 試験を減らした理由` があり中身がある → 通る", () => {
    expectPass(runCheck(decreased(), { body: WITH_REASON }));
  });

  test("[条件5] 見出しだけで中身が空（次の見出しが続く）→ 落ちる", () => {
    const body = "## 概要\n\nx\n\n### 試験を減らした理由\n\n## 対応内容\n\n- 整理\n";
    expectFail(runCheck(decreased(), { body }), path);
  });

  test("[条件5] 見出しだけで中身が空白行だけ（本文の末尾）→ 落ちる", () => {
    expectFail(runCheck(decreased(), { body: "## 概要\n\nx\n\n### 試験を減らした理由\n\n   \n\n" }), path);
  });

  test("[条件5] `## 工場の記録` の下にしか無い → 落ちる", () => {
    const body = "## 概要\n\nx\n\n## 対応内容\n\n- 整理\n\n## 工場の記録\n\n### 試験を減らした理由\n\n機械が足した文。\n";
    expectFail(runCheck(decreased(), { body }), path);
  });

  test("[条件5] 本文が空 → 落ちる", () => {
    expectFail(runCheck(decreased(), { body: "" }), path);
  });

  test("[条件5] 理由が `## 工場の記録` より前にあれば、工場の記録に別の文があっても通る", () => {
    const body = `${WITH_REASON}\n## 工場の記録\n\n- 記録\n`;
    expectPass(runCheck(decreased(), { body }));
  });

  test("[条件5] 理由の欄があるだけで減っていない PR も通る。本文が空でも減っていなければ通る", () => {
    const dir = makeRepo({ base: { [path]: GEN.ts([1]) }, head: { [path]: GEN.ts([1, 1]) } });
    expectPass(runCheck(dir, { body: "" }));
    expectPass(runCheck(dir, { body: WITH_REASON }));
  });

  test("[条件5] 本文を直したら（同じ差分で本文だけ変えて走らせ直すと）通る", () => {
    const dir = decreased();
    expectFail(runCheck(dir, { body: NO_REASON }), path);
    expectPass(runCheck(dir, { body: WITH_REASON }));
  });
});

// ---------------------------------------------------------------- 条件 6: 出力と終了コード

describe("[条件6] 判定と出力", () => {
  const path = "apps/admin-web/tests/out.test.ts";
  // 場合 2→1、assert 5→3（数がそれぞれ違うので、どの数を出しているか見分けられる）
  const mk = () => makeRepo({ base: { [path]: GEN.ts([3, 2]) }, head: { [path]: GEN.ts([3]) } });

  test("[条件6] 落ちるとき、::error に base→head の場合の数と assert の数を出す", () => {
    const r = runCheck(mk(), { body: NO_REASON });
    expectFail(r, path);
    const errLine = r.out.split("\n").find((l) => l.startsWith("::error"));
    assert.match(errLine, /2→1/, errLine);
    assert.match(errLine, /5→3/, errLine);
  });

  test("[条件6] 理由の欄があって通るときも、減ったファイルの一覧を出す", () => {
    const r = runCheck(mk(), { body: WITH_REASON });
    assert.equal(r.code, 0, r.out);
    assert.match(r.out, new RegExp(path.replace(/\./g, "\\.")), r.out);
    assert.doesNotMatch(r.out, /::error/, r.out);
  });

  test("[条件6] --summary を渡すと、そのファイルにも減ったファイルを書く（通る場合・落ちる場合）", () => {
    for (const [body, code] of [[NO_REASON, 1], [WITH_REASON, 0]]) {
      const dir = mk();
      const summary = join(dir, "..", `summary-${code}.md`);
      tmpDirs.push(summary);
      const r = runCheck(dir, { body, extra: ["--summary", summary] });
      assert.equal(r.code, code, r.out);
      assert.match(readFileSync(summary, "utf8"), new RegExp(path.replace(/\./g, "\\.")));
    }
  });

  test("[条件6] 減ったファイルが無ければ終了コード 0 で ::error を出さない", () => {
    const dir = makeRepo({ base: { [path]: GEN.ts([1]) }, head: { [path]: GEN.ts([1]) } });
    expectPass(runCheck(dir, { body: "" }));
  });

  test("[条件6] 試験ファイルを 1 つも変えない PR（文書だけ）は終了コード 0", () => {
    const dir = makeRepo({ base: {}, head: { "docs/a.md": "# a\n" } });
    expectPass(runCheck(dir, { body: "" }));
  });

  test("[条件6] git の差分を読めない（存在しない ref）なら黙って通さず終了コード 2", () => {
    const dir = mk();
    const r = runCheck(dir, { base: "origin/does-not-exist", body: WITH_REASON });
    assert.equal(r.code, 2, r.out);
    assert.doesNotMatch(r.out, /::error file=/, r.out);
  });

  test("[条件6] git のリポジトリでない場所で走らせたら終了コード 2", () => {
    const dir = mkdtempSync(join(tmpdir(), "test-count-check-nogit-"));
    tmpDirs.push(dir);
    const r = runCheck(dir, { body: WITH_REASON });
    assert.equal(r.code, 2, r.out);
  });
});

// ---------------------------------------------------------------- 条件 7〜9: CI のワークフロー

describe("[条件7〜9] .github/workflows/test-count-check.yml", () => {
  const WF = join(REPO_ROOT, ".github", "workflows", "test-count-check.yml");
  const load = () => {
    assert.ok(existsSync(WF), `ワークフローがまだ無い: ${WF}`);
    return readFileSync(WF, "utf8");
  };
  const code = (text) => text.split("\n").filter((l) => !/^\s*#/.test(l));

  test("[条件7] ワークフロー名・ジョブ名が test-count-check", () => {
    const t = load();
    assert.match(t, /^name: test-count-check\s*$/m);
    assert.match(t, /^ {2}test-count-check:\s*$/m);
    assert.match(t, /^ {4}name: test-count-check\s*$/m);
  });

  test("[条件7] pull_request の opened・synchronize・reopened・edited で走る（本文だけを直しても再び走る）", () => {
    const t = load();
    const m = t.match(/pull_request:\s*\n\s*types:\s*\[([^\]]*)\]/);
    assert.ok(m, "pull_request の types が読めない");
    const types = m[1].split(",").map((s) => s.trim()).sort();
    assert.deepEqual(types, ["edited", "opened", "reopened", "synchronize"]);
  });

  test("[条件7] checkout は fetch-depth: 0 で、基準に github.base_ref を使う", () => {
    const t = load();
    assert.match(t, /fetch-depth:\s*0/);
    assert.match(t, /github\.base_ref/);
  });

  test("[条件8] permissions は contents: read だけ", () => {
    const t = load();
    const m = t.match(/^permissions:\s*\n((?:[ \t]+\S.*\n)+)/m);
    assert.ok(m, "トップレベルの permissions が無い");
    const entries = m[1].split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));
    assert.deepEqual(entries, ["contents: read"]);
    // ジョブごとの permissions で広げていない
    assert.equal(code(t).filter((l) => /^\s+permissions:/.test(l)).length, 0);
  });

  test("[条件8] secrets を参照しない", () => {
    assert.doesNotMatch(code(load()).join("\n"), /secrets\./);
  });

  test("[条件8] PR 本文は env の BODY を通して渡し、run の中に ${{ }} を直接埋めない", () => {
    const t = load();
    assert.match(t, /BODY:\s*\$\{\{\s*github\.event\.pull_request\.body\s*\}\}/);
    const ls = code(t);
    for (let i = 0; i < ls.length; i++) {
      const m = ls[i].match(/^(\s*)(?:- )?run:\s*(.*)$/);
      if (!m) continue;
      const indent = m[1].length;
      const body = [m[2]];
      if (/^[|>][+-]?$/.test(m[2].trim())) {
        for (let j = i + 1; j < ls.length && (ls[j].trim() === "" || ls[j].search(/\S/) > indent); j++) body.push(ls[j]);
      }
      assert.doesNotMatch(body.join("\n"), /\$\{\{/, `run に \${{ }} を直接埋めている: ${body.join(" ")}`);
    }
  });

  test("[条件9] 同じワークフローで tools/test-count-check の node --test が走る", () => {
    const t = code(load()).join("\n");
    assert.match(t, /tools\/test-count-check/);
    assert.match(t, /node --test/);
    // check.mjs を PR の検査として呼ぶ
    assert.match(t, /test-count-check\/check\.mjs/);
  });
});

// ---------------------------------------------------------------- 条件 10: 文書（計画の追加の条件）

describe("[条件10] 文書", () => {
  test("[条件10] README に数える規則・理由の欄・終了コード・走らせ方がある", () => {
    const p = join(HERE, "README.md");
    assert.ok(existsSync(p), "README.md がまだ無い");
    const t = readFileSync(p, "utf8");
    assert.match(t, /### 試験を減らした理由/);
    assert.match(t, /node --test/);
    assert.match(t, /終了コード/);
  });

  test("[条件10] CLAUDE.md に、試験を減らす PR は理由の欄を書く旨がある", () => {
    const t = readFileSync(join(REPO_ROOT, "CLAUDE.md"), "utf8");
    assert.match(t, /### 試験を減らした理由/);
  });
});
