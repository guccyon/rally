// @vitest-environment node
// コーチの定型文（t-668・admin-web の 4 操作）の契約の形。入力はリポジトリ内の 2 つの openapi.yaml だけ。
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, test } from "vitest";
import { parse } from "yaml";

/* eslint-disable @typescript-eslint/no-explicit-any */
const load = (app: string): any =>
  parse(
    readFileSync(
      fileURLToPath(new URL(`../../../specs/contracts/api/${app}/openapi.yaml`, import.meta.url)),
      "utf8",
    ),
  );
const admin = load("admin-web");
const student = load("student-app");
const adminSchemas = admin.components.schemas;

/** CoachReplyPhrase 系だけの項目名（title・body は Message などにもあるので含めない） */
const PHRASE_KEYS = ["phrase_id", "phrases", "max_phrases", "coach_reply_phrase", "reply_phrase"];

const PHRASE_SCHEMAS = [
  "CoachReplyPhraseList",
  "CoachReplyPhrase",
  "CreateCoachReplyPhraseRequest",
  "UpdateCoachReplyPhraseRequest",
];
const isPhraseSchema = (name: string) => PHRASE_SCHEMAS.includes(name) || /ReplyPhrase/.test(name);
const PHRASE_OPS = ["listMyReplyPhrases", "createMyReplyPhrase", "updateMyReplyPhrase", "deleteMyReplyPhrase"];

type Op = { path: string; method: string; op: any };
const opMap: Record<string, Op> = {};
const ops = opMap as Record<string, Op>;
const opOf = (id: string): Op => ops[id] as Op;
for (const [path, item] of Object.entries<any>(admin.paths)) {
  for (const method of ["get", "put", "post", "patch", "delete"]) {
    if (item[method]?.operationId) opMap[item[method].operationId] = { path, method, op: item[method] };
  }
}

/** ノードの中の $ref の名前（#/components/schemas/X の X）を、直接のものだけ集める */
const directRefs = (node: any, out: string[] = []): string[] => {
  if (Array.isArray(node)) node.forEach((n) => directRefs(n, out));
  else if (node && typeof node === "object") {
    for (const [k, v] of Object.entries<any>(node)) {
      if (k === "$ref" && typeof v === "string") {
        const m = v.match(/^#\/components\/schemas\/(.+)$/);
        if (m) out.push(m[1] as string);
      } else directRefs(v, out);
    }
  }
  return out;
};

/** 起点のスキーマ名から $ref をたどって届く全スキーマ名（起点を含む） */
const reachable = (starts: string[], schemas: any): Set<string> => {
  const seen = new Set<string>();
  const stack = [...starts];
  while (stack.length) {
    const n = stack.pop()!;
    if (seen.has(n) || !schemas[n]) continue;
    seen.add(n);
    stack.push(...directRefs(schemas[n]));
  }
  return seen;
};

/** 操作の本体（パラメータ・本文・応答。components/responses の $ref もたどる）が直接指すスキーマ名 */
const opSchemaRefs = (op: any, doc: any): string[] => {
  const out = directRefs({ parameters: op.parameters, requestBody: op.requestBody });
  for (const r of Object.values<any>(op.responses ?? {})) {
    const target = r.$ref ? doc.components.responses[r.$ref.split("/").pop()!] : r;
    directRefs(target, out);
  }
  return out;
};

/** スキーマ群のどこかに、この名前の項目（properties のキー）があるか */
const propertyNames = (names: Iterable<string>, schemas: any): Set<string> => {
  const keys = new Set<string>();
  const walk = (n: any) => {
    if (Array.isArray(n)) n.forEach(walk);
    else if (n && typeof n === "object") {
      for (const [k, v] of Object.entries<any>(n)) {
        if (k === "properties" && v && typeof v === "object") Object.keys(v).forEach((p) => keys.add(p));
        walk(v);
      }
    }
  };
  for (const name of names) walk(schemas[name]);
  return keys;
};

const response200Schema = (operationId: string, code = "200"): string[] => {
  const s = opOf(operationId).op.responses[code].content["application/json"].schema;
  return directRefs(s);
};


const ROLE_NOTE = "コーチの役割のトークンだけが呼べる（本部・生徒は 403）";

describe("(1) admin-web の 4 操作", () => {
  test.each([
    ["listMyReplyPhrases", "/coaches/me/reply-phrases", "get", "200"],
    ["createMyReplyPhrase", "/coaches/me/reply-phrases", "post", "201"],
    ["updateMyReplyPhrase", "/coaches/me/reply-phrases/{phrase_id}", "put", "200"],
    ["deleteMyReplyPhrase", "/coaches/me/reply-phrases/{phrase_id}", "delete", "200"],
  ])("%s は %s の %s。タグ・x-context は messaging、x-analytics-events は空、廃止の印なし", (id, path, method, ok) => {
    const o = opOf(id);
    expect(o, `${id} が無い`).toBeDefined();
    expect(o.path).toBe(path);
    expect(o.method).toBe(method);
    expect(o.op.tags).toEqual(["messaging"]);
    expect(o.op["x-context"]).toBe("messaging");
    expect(o.op["x-analytics-events"]).toEqual([]);
    expect(o.op["x-deprecated-at"]).toBeUndefined();
    expect(o.op.deprecated).toBeUndefined();
    expect(o.op.responses[ok]).toBeDefined();
    expect(o.op.responses["401"]).toBeDefined();
    expect(o.op.responses["403"]).toBeDefined();
  });

  test("タグ messaging が宣言されている", () => {
    expect((admin.tags ?? []).map((t: any) => t.name)).toContain("messaging");
  });

  test.each(PHRASE_OPS)("%s は coach 専用: 認証は既定の bearerAuth のまま（公開にしない）で、説明に役割を書く", (id) => {
    const o = opOf(id).op;
    expect(admin.security).toEqual([{ bearerAuth: [] }]);
    expect(o.security ?? admin.security).toEqual([{ bearerAuth: [] }]);
    expect(o.description).toContain(ROLE_NOTE);
  });

  test("create は 409（上限）と 422 があり、201 は CoachReplyPhrase", () => {
    const r = opOf("createMyReplyPhrase").op.responses;
    expect(r["409"].$ref).toBe("#/components/responses/Conflict");
    expect(r["422"].$ref).toBe("#/components/responses/UnprocessableEntity");
    expect(response200Schema("createMyReplyPhrase", "201")).toEqual(["CoachReplyPhrase"]);
  });

  test.each(["updateMyReplyPhrase", "deleteMyReplyPhrase"])("%s は 409・422 があり、path は PhraseId", (id) => {
    const o = opOf(id).op;
    expect(o.responses["409"].$ref).toBe("#/components/responses/Conflict");
    expect(o.responses["422"].$ref).toBe("#/components/responses/UnprocessableEntity");
    expect(o.parameters).toContainEqual({ $ref: "#/components/parameters/PhraseId" });
  });

  test("update だけが 404 を持つ（delete は無い・不正な ID でも 200 の冪等）", () => {
    expect(opOf("updateMyReplyPhrase").op.responses["404"].$ref).toBe("#/components/responses/NotFound");
    expect(opOf("deleteMyReplyPhrase").op.responses["404"]).toBeUndefined();
  });

  test("list は 404・409・422 を持たない（照会だけ）", () => {
    const r = opOf("listMyReplyPhrases").op.responses;
    for (const c of ["404", "409", "422"]) expect(r[c], c).toBeUndefined();
  });

  test("応答のスキーマ: list・delete は List、update は 1 件", () => {
    expect(response200Schema("listMyReplyPhrases")).toEqual(["CoachReplyPhraseList"]);
    expect(response200Schema("deleteMyReplyPhrase")).toEqual(["CoachReplyPhraseList"]);
    expect(response200Schema("updateMyReplyPhrase")).toEqual(["CoachReplyPhrase"]);
  });

  test("本文のスキーマ: create は Create、update は Update で、どちらも必須", () => {
    const c = opOf("createMyReplyPhrase").op.requestBody;
    const u = opOf("updateMyReplyPhrase").op.requestBody;
    expect(c.required).toBe(true);
    expect(directRefs(c)).toEqual(["CreateCoachReplyPhraseRequest"]);
    expect(u.required).toBe(true);
    expect(directRefs(u)).toEqual(["UpdateCoachReplyPhraseRequest"]);
  });

  test("説明に規則: 422 が件数・版より先、並び順、409 の理由、UUID でない値の扱い", () => {
    expect(opOf("createMyReplyPhrase").op.description).toMatch(/422 は件数より先/);
    expect(opOf("createMyReplyPhrase").op.description).toContain("reply_phrase_limit_reached");
    expect(opOf("updateMyReplyPhrase").op.description).toMatch(/422 は版より先/);
    expect(opOf("updateMyReplyPhrase").op.description).toContain("UUID でない");
    expect(opOf("deleteMyReplyPhrase").op.description).toMatch(/422 は版より先/);
    expect(opOf("deleteMyReplyPhrase").op.description).toMatch(/UUID でないときは、何も消さず 200/);
    expect(opOf("listMyReplyPhrases").op.description).toMatch(/`created_at` の新しい順。同じなら `phrase_id` の順/);
  });
});

describe("(2) スキーマの形", () => {
  test("4 つのスキーマと PhraseId がある", () => {
    for (const n of PHRASE_SCHEMAS) expect(adminSchemas[n], `${n} が無い`).toBeDefined();
    expect(admin.components.parameters.PhraseId).toBeDefined();
  });

  test("PhraseId は StudentId と同じ書き方の path・必須・uuid", () => {
    const p = admin.components.parameters.PhraseId;
    expect(p.name).toBe("phrase_id");
    expect(p.in).toBe("path");
    expect(p.required).toBe(true);
    expect(p.schema).toEqual({ type: "string", format: "uuid" });
    const s = admin.components.parameters.StudentId;
    expect(p.schema).toEqual(s.schema);
    expect(p.in).toBe(s.in);
  });

  test.each([
    ["CoachReplyPhraseList", ["phrases", "max_phrases"]],
    ["CoachReplyPhrase", ["phrase_id", "title", "body", "revision", "created_at", "updated_at"]],
    ["CreateCoachReplyPhraseRequest", ["title", "body"]],
    ["UpdateCoachReplyPhraseRequest", ["title", "body", "expected_revision"]],
  ])("%s の required は %j（後から足す項目は required にしない）", (name, required) => {
    expect([...adminSchemas[name].required].sort()).toEqual([...required].sort());
  });

  test("phrases は maxItems 30 の CoachReplyPhrase の配列で、max_phrases は整数 minimum 1", () => {
    const l = adminSchemas.CoachReplyPhraseList.properties;
    expect(l.phrases.type).toBe("array");
    expect(l.phrases.maxItems).toBe(30);
    expect(directRefs(l.phrases.items)).toEqual(["CoachReplyPhrase"]);
    expect(l.max_phrases.type).toBe("integer");
    expect(l.max_phrases.minimum).toBe(1);
  });

  test("phrase_id は format: uuid、revision は整数 minimum 1、時刻は date-time", () => {
    const p = adminSchemas.CoachReplyPhrase.properties;
    expect(p.phrase_id).toEqual({ type: "string", format: "uuid" });
    expect(p.revision.type).toBe("integer");
    expect(p.revision.minimum).toBe(1);
    expect(p.created_at.format).toBe("date-time");
    expect(p.updated_at.format).toBe("date-time");
  });

  test.each(["CoachReplyPhrase", "CreateCoachReplyPhraseRequest", "UpdateCoachReplyPhraseRequest"])("%s の題は maxLength 50・本文は maxLength 200（string）", (name) => {
    const p = adminSchemas[name].properties;
    expect(p.title.type).toBe("string");
    expect(p.title.maxLength).toBe(50);
    expect(p.body.type).toBe("string");
    expect(p.body.maxLength).toBe(200);
  });

  test("保存した定型文は題・本文が minLength 1（空は残らない）", () => {
    const p = adminSchemas.CoachReplyPhrase.properties;
    expect(p.title.minLength).toBe(1);
    expect(p.body.minLength).toBe(1);
  });

  test("update の expected_revision は整数 minimum 1（null は許さない）", () => {
    const e = adminSchemas.UpdateCoachReplyPhraseRequest.properties.expected_revision;
    expect(e.type).toBe("integer");
    expect(e.minimum).toBe(1);
  });

  test("delete の expected_revision は必須の query で、整数 minimum 1", () => {
    const p = opOf("deleteMyReplyPhrase").op.parameters.find((x: any) => x.name === "expected_revision");
    expect(p.in).toBe("query");
    expect(p.required).toBe(true);
    expect(p.schema.type).toBe("integer");
    expect(p.schema.minimum).toBe(1);
  });
});

describe("(3) ErrorCode", () => {
  test("reply_phrase_limit_reached と reply_phrase_revision_conflict がある", () => {
    expect(adminSchemas.ErrorCode.enum).toContain("reply_phrase_limit_reached");
    expect(adminSchemas.ErrorCode.enum).toContain("reply_phrase_revision_conflict");
  });
});

describe("(4) 定型文のスキーマはコーチ専用の 4 操作だけが指す", () => {
  test("定型文のスキーマは 4 つだけ（取りこぼし・足しすぎを防ぐ）", () => {
    expect(Object.keys(adminSchemas).filter(isPhraseSchema).sort()).toEqual([...PHRASE_SCHEMAS].sort());
  });

  test("4 操作以外の操作は、$ref をたどっても定型文のスキーマに届かない", () => {
    const offenders: string[] = [];
    for (const [id, { op }] of Object.entries(opMap)) {
      if (PHRASE_OPS.includes(id)) continue;
      const hit = [...reachable(opSchemaRefs(op, admin), adminSchemas)].filter(isPhraseSchema);
      if (hit.length) offenders.push(`${id}: ${hit.join(",")}`);
    }
    expect(offenders).toEqual([]);
  });

  test("定型文のスキーマ以外のスキーマは、定型文のスキーマを指さない", () => {
    const offenders = Object.entries<any>(adminSchemas)
      .filter(([n]) => !isPhraseSchema(n))
      .filter(([, s]) => directRefs(s).some(isPhraseSchema))
      .map(([n]) => n);
    expect(offenders).toEqual([]);
  });

  test("components の responses・parameters も、定型文のスキーマを指さない", () => {
    const c = { responses: admin.components.responses, parameters: admin.components.parameters };
    expect(directRefs(c).filter(isPhraseSchema)).toEqual([]);
  });

  test("4 操作の応答・本文は、どれかの定型文のスキーマに届く", () => {
    for (const id of PHRASE_OPS) {
      const hit = [...reachable(opSchemaRefs(opOf(id).op, admin), adminSchemas)].filter(isPhraseSchema);
      expect(hit.length, id).toBeGreaterThan(0);
    }
  });
});

describe("(5) student-app の契約に定型文は無い", () => {
  const text = readFileSync(
    fileURLToPath(new URL("../../../specs/contracts/api/student-app/openapi.yaml", import.meta.url)),
    "utf8",
  );

  test("定型文のスキーマ・操作・参照が無い", () => {
    expect(Object.keys(student.components.schemas).filter(isPhraseSchema)).toEqual([]);
    expect(text).not.toMatch(/ReplyPhrase/);
    expect(text).not.toMatch(/reply_phrase|reply-phrases|coach_reply_phrase/);
  });

  test("phrase_id・phrases・max_phrases の項目が無い", () => {
    const all = propertyNames(Object.keys(student.components.schemas), student.components.schemas);
    for (const k of PHRASE_KEYS) expect(all.has(k), k).toBe(false);
  });
});

describe("(6) 既存のメッセージ・返信のスキーマに定型文の項目は無い", () => {
  test.each([
    ["Message", ["Message"]],
    ["MessageThread", ["MessageThread"]],
    ["MessageThreadList", ["MessageThreadList"]],
    ["UnansweredMessageThread", ["UnansweredMessageThread"]],
    ["MessageList", ["MessageList"]],
    ["LessonReviewReply", ["LessonReviewReply"]],
  ])("%s は、たどった先まで定型文の項目もスキーマも持たない", (label, starts) => {
    expect(adminSchemas[label], `${label} が無い`).toBeDefined();
    const reached = reachable(starts, adminSchemas);
    expect([...reached].filter(isPhraseSchema)).toEqual([]);
    const props = propertyNames(reached, adminSchemas);
    for (const k of PHRASE_KEYS) expect(props.has(k), `${k} が ${label} にある`).toBe(false);
  });

  test("メッセージ・返信の操作は定型文の操作ではない", () => {
    for (const [id, { path }] of Object.entries(opMap)) {
      if (PHRASE_OPS.includes(id)) continue;
      expect(path, id).not.toMatch(/reply-phrases/);
    }
  });
});
