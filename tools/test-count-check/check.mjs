// PR が変えた試験ファイルの「試験の場合の数」と「assert の数」が、基準のブランチより減っていないかを見る
// （知見 KR-LSD-20261226-002-1 の担保。F4・F5 で検査役の目を絞っても、試験が痩せていないことを機械で押さえる）。
//
//   printf '%s' "$BODY" | node check.mjs --base origin/main --head HEAD [--summary <GITHUB_STEP_SUMMARY>]
//
// 比べるのは base と head の分かれ目（merge-base）と head。git diff base...head と同じ範囲で、既定ブランチ側の変更は見ない。
// PR 本文は標準入力で受ける。減ったファイルがあっても、本文に `### 試験を減らした理由` の欄（中身つき）があれば通す。
// 決定的（LLM を使わない）。依存は node と git だけ。数え方は README.md に書いてある。
//
// 終了コード: 0 = 通る、1 = 通らない、2 = 読めなかった

import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { parseArgs } from "node:util";
import { pathToFileURL } from "node:url";

export const REASON_HEADING = "### 試験を減らした理由";

// ---------------------------------------------------------------- 言語ごとの設定

/** 文字列・コメントを落とすときの言語ごとの設定。 */
const SYNTAX = {
  rust: { line: "//", block: true, quotes: ['"'], multiline: ['"'], triple: false, rust: true },
  dart: { line: "//", block: true, quotes: ["'", '"'], multiline: [], triple: true },
  js: { line: "//", block: true, quotes: ["'", '"', "`"], multiline: ["`"], triple: false },
  py: { line: "#", block: false, quotes: ["'", '"'], multiline: [], triple: true },
};

const COUNT = {
  rust: {
    cases: /#\[\s*(?:\w+::)*test\s*(?:\([^\]]*\))?\s*\]/g,
    asserts: /\b(?:debug_)?assert(?:_\w+)?!/g,
  },
  dart: {
    cases: /(?<![\w.$])(?:test|testWidgets|blocTest)\s*[(<]/g,
    asserts: /(?<![\w.$])expect(?:Later)?\s*\(/g,
  },
  js: {
    cases: /(?<![\w.$])(?:it|test)(?:\.(?:each|skip|only|todo|concurrent|failing|fails|sequential|serial|fixme|slow))*\s*[(`]/g,
    asserts: /(?<![\w$])(?:t\.)?assert(?:\.\w+)*\s*\(|(?<![\w.$])expect\s*\(/g,
  },
  py: {
    cases: /^[ \t]*(?:async[ \t]+)?def[ \t]+test\w*[ \t]*\(/gm,
    asserts: /(?<![\w.])assert(?![\w])|(?<![\w])self\.assert\w*\s*\(/g,
  },
};

/** パスから言語を決める。試験ファイルの名前でなければ null（.rs は中の印で見分けるので rust を返す）。 */
export function languageOf(path) {
  const name = path.split("/").pop();
  if (/_test\.dart$/.test(name)) return "dart";
  if (/\.test\.(?:ts|tsx|mjs|js)$/.test(name)) return "js";
  if (/^test_.*\.py$/.test(name)) return "py";
  if (/\.rs$/.test(name)) return "rust";
  return null;
}

/** コメントと文字列の中身を空白にする（改行は残す）。試験・assert の数え間違いを減らすため。 */
export function stripCommentsAndStrings(text, lang) {
  const cfg = SYNTAX[lang];
  const n = text.length;
  const blank = (s) => s.replace(/[^\n]/g, " ");
  let out = "";
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (text.startsWith(cfg.line, i)) {
      let j = text.indexOf("\n", i);
      if (j < 0) j = n;
      out += " ".repeat(j - i);
      i = j;
      continue;
    }
    if (cfg.block && text.startsWith("/*", i)) {
      let j = text.indexOf("*/", i + 2);
      j = j < 0 ? n : j + 2;
      out += blank(text.slice(i, j));
      i = j;
      continue;
    }
    if (cfg.rust) {
      const prev = i > 0 ? text[i - 1] : "";
      const raw = /^b?r(#*)"/.exec(text.slice(i, i + 40));
      if (raw && !/[\w]/.test(prev)) {
        const close = `"${raw[1]}`;
        let j = text.indexOf(close, i + raw[0].length);
        j = j < 0 ? n : j + close.length;
        out += blank(text.slice(i, j));
        i = j;
        continue;
      }
      if (c === "'") {
        const ch = /^'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'/.exec(text.slice(i, i + 14));
        out += ch ? " ".repeat(ch[0].length) : c;
        i += ch ? ch[0].length : 1;
        continue;
      }
    }
    if (cfg.quotes.includes(c)) {
      const triple = cfg.triple && text.startsWith(c.repeat(3), i);
      const q = triple ? c.repeat(3) : c;
      const multi = triple || cfg.multiline.includes(c);
      let j = i + q.length;
      while (j < n) {
        if (text[j] === "\\") {
          j += 2;
          continue;
        }
        if (text.startsWith(q, j) || (!multi && text[j] === "\n")) break;
        j++;
      }
      j = Math.min(n, text.startsWith(q, j) ? j + q.length : j);
      out += blank(text.slice(i, j));
      i = j;
      continue;
    }
    out += c;
    i++;
  }
  return out;
}

/**
 * ファイルの中身から、試験の場合の数と assert の数を数える。
 * Rust は試験の印（#[test] など）が 1 つも無いファイルは試験ファイルでないので、assert も 0 とする。
 * @returns {{ cases: number, asserts: number }}
 */
export function countTests(text, lang) {
  if (text == null || !lang) return { cases: 0, asserts: 0 };
  const stripped = stripCommentsAndStrings(text, lang);
  const count = (re) => (stripped.match(re) ?? []).length;
  const cases = count(COUNT[lang].cases);
  if (lang === "rust" && cases === 0) return { cases: 0, asserts: 0 };
  return { cases, asserts: count(COUNT[lang].asserts) };
}

// ---------------------------------------------------------------- 理由の欄

/** 本文に、中身のある `### 試験を減らした理由` の欄があるか。`## 工場の記録` より後ろは見ない。 */
export function hasReason(body) {
  const lines = (body ?? "")
    .replace(/\r\n?/g, "\n")
    .replace(/<!--[\s\S]*?-->/g, "")
    .split("\n");
  const factory = lines.findIndex((l) => /^##\s+工場の記録\s*$/.test(l));
  const scope = factory < 0 ? lines : lines.slice(0, factory);
  const at = scope.findIndex((l) => l.trim() === REASON_HEADING);
  if (at < 0) return false;
  for (const l of scope.slice(at + 1)) {
    if (/^#{1,6}\s/.test(l)) return false;
    if (l.trim()) return true;
  }
  return false;
}

// ---------------------------------------------------------------- 差分の判定

/**
 * 変えたファイルごとの数を比べる。
 * @param {Array<{ path: string, from: string|null, base: {cases:number,asserts:number}, head: {cases:number,asserts:number} }>} files
 *   path は head 側のパス（消したファイルは元のパス）。from は名前の変更の元のパス。
 * @returns {{ ok: boolean, reason: boolean, decreased: typeof files }}
 */
export function judge(files, body) {
  const decreased = files.filter((f) => f.head.cases < f.base.cases || f.head.asserts < f.base.asserts);
  const reason = hasReason(body);
  return { ok: decreased.length === 0 || reason, reason, decreased };
}

const arrow = (a, b) => `${a}→${b}`;

function describeFile(f) {
  const from = f.from ? `（元のパス ${f.from}）` : "";
  return `試験の場合 ${arrow(f.base.cases, f.head.cases)}、assert ${arrow(f.base.asserts, f.head.asserts)}${from}`;
}

export function renderSummary(r) {
  const out = ["## test-count-check", ""];
  if (!r.decreased.length) {
    out.push("通る: 試験の場合の数も assert の数も減ったファイルは無い。", "");
    return out.join("\n");
  }
  out.push(
    r.ok
      ? `通る: 減ったファイルはあるが、本文に \`${REASON_HEADING}\` の欄がある。`
      : `通らない: 試験が減っている。本文に \`${REASON_HEADING}\` の欄を足して理由を書く（書き方は tools/test-count-check/README.md）。`,
    "",
    "| ファイル | 試験の場合 | assert |",
    "|---|---|---|",
    ...r.decreased.map((f) => `| ${f.path}${f.from ? `（元 ${f.from}）` : ""} | ${arrow(f.base.cases, f.head.cases)} | ${arrow(f.base.asserts, f.head.asserts)} |`),
    "",
  );
  return out.join("\n");
}

// ---------------------------------------------------------------- git から読む

function git(args, cwd) {
  return execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 256 * 1024 * 1024 });
}

function show(ref, path, cwd) {
  try {
    return execFileSync("git", ["show", `${ref}:${path}`], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], maxBuffer: 256 * 1024 * 1024 });
  } catch {
    return null;
  }
}

/** git diff --name-status -z の出力を { status, from, path } の並びにする。 */
function parseNameStatus(out) {
  const t = out.split("\0");
  const entries = [];
  for (let i = 0; i < t.length && t[i]; ) {
    const status = t[i][0];
    if (status === "R" || status === "C") {
      entries.push({ status, from: t[i + 1], path: t[i + 2] });
      i += 3;
    } else {
      entries.push({ status, from: null, path: t[i + 1] });
      i += 2;
    }
  }
  return entries;
}

/** git の 2 つの ref から、PR が変えた試験ファイルの数を読む。base は分かれ目（merge-base）に置き換える。 */
export function readFromGit(baseRef, headRef, { cwd } = {}) {
  const mergeBase = git(["merge-base", baseRef, headRef], cwd).trim();
  const diff = git(["diff", "--name-status", "-z", "--find-renames=30%", mergeBase, headRef], cwd);
  const files = [];
  for (const e of parseNameStatus(diff)) {
    if (e.status === "C") continue;
    const basePath = e.status === "R" ? e.from : e.path;
    const baseLang = e.status === "A" ? null : languageOf(basePath);
    // 名前の変更は、先の名前が試験ファイルの名前でなくなっても、元の言語で数える（名前だけの変更を減りと見ない）
    const headLang = e.status === "D" ? null : (languageOf(e.path) ?? (e.status === "R" ? baseLang : null));
    if (!baseLang && !headLang) continue;
    const base = e.status === "A" ? null : show(mergeBase, basePath, cwd);
    const head = e.status === "D" ? null : show(headRef, e.path, cwd);
    const counts = { base: countTests(base, baseLang), head: countTests(head, headLang) };
    if (!counts.base.cases && !counts.base.asserts && !counts.head.cases && !counts.head.asserts) continue;
    files.push({ path: e.path, from: e.status === "R" ? e.from : null, ...counts });
  }
  return files;
}

function readStdin() {
  if (process.stdin.isTTY) return "";
  try {
    return readFileSync(0, "utf8");
  } catch {
    return "";
  }
}

function main() {
  const { values } = parseArgs({ options: { base: { type: "string" }, head: { type: "string", default: "HEAD" }, summary: { type: "string" } } });
  if (!values.base) {
    console.error("--base が要る（例: --base origin/main）");
    return 2;
  }
  let files;
  try {
    files = readFromGit(values.base, values.head);
  } catch (e) {
    console.error(`読めなかった: ${String(e.stderr || e.message).trim()}`);
    console.log("::error::test-count-check: git の差分を読めなかった（base と head の ref・リポジトリを確かめる）");
    return 2;
  }
  const r = judge(files, readStdin());
  if (values.summary) appendFileSync(values.summary, `${renderSummary(r)}\n`);
  if (!r.decreased.length) {
    console.log(`test-count-check: 試験の場合の数も assert の数も減ったファイルは無い（見た試験ファイル ${files.length} 件）`);
    return 0;
  }
  for (const f of r.decreased) {
    if (r.ok) console.log(`減った: ${f.path}: ${describeFile(f)}`);
    else console.log(`::error file=${f.path}::${describeFile(f)}。本文に ${REASON_HEADING} の欄を足して理由を書く`);
  }
  if (r.ok) console.log(`test-count-check: ${r.decreased.length} 件で減っているが、本文に ${REASON_HEADING} の欄があるので通す`);
  return r.ok ? 0 : 1;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) process.exit(main());
