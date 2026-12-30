// @vitest-environment node
// コーチの生徒のメモ（t-602 の t1・admin-web の 4 操作）の契約の形。入力はリポジトリ内の 2 つの openapi.yaml だけ。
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

const NOTE_PREFIX = "CoachStudentNote";
const SAVE_REQUEST = "SaveCoachStudentNoteRequest";
const isNoteSchema = (name: string) => name.startsWith(NOTE_PREFIX) || name === SAVE_REQUEST;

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

const response200Schema = (operationId: string): string[] => {
  const s = opOf(operationId).op.responses["200"].content["application/json"].schema;
  return directRefs(s);
};

describe("(1) admin-web の 4 操作", () => {
  test.each([
    ["listMyStudentNotes", "/coaches/me/student-notes", "get"],
    ["getMyStudentNote", "/coaches/me/students/{student_id}/note", "get"],
    ["saveMyStudentNote", "/coaches/me/students/{student_id}/note", "put"],
    ["deleteMyStudentNote", "/coaches/me/students/{student_id}/note", "delete"],
  ])("%s は %s の %s で、タグ matching・x-analytics-events は空", (id, path, method) => {
    const o = opOf(id);
    expect(o, `${id} が無い`).toBeDefined();
    expect(o.path).toBe(path);
    expect(o.method).toBe(method);
    expect(o.op.tags).toEqual(["matching"]);
    expect(o.op["x-analytics-events"]).toEqual([]);
    expect(o.op.responses["200"]).toBeDefined();
    expect(o.op.responses["401"]).toBeDefined();
    expect(o.op.responses["403"]).toBeDefined();
  });

  test("タグ matching が宣言されている", () => {
    expect((admin.tags ?? []).map((t: any) => t.name)).toContain("matching");
  });

  test.each(["saveMyStudentNote", "deleteMyStudentNote"])("%s は 409 が Conflict で、404 もある", (id) => {
    const r = opOf(id).op.responses;
    expect(r["409"].$ref).toBe("#/components/responses/Conflict");
    expect(r["404"].$ref).toBe("#/components/responses/NotFound");
  });

  test("getMyStudentNote は 404 がある（自分の生徒でないとき）", () => {
    expect(opOf("getMyStudentNote").op.responses["404"].$ref).toBe("#/components/responses/NotFound");
  });

  test("list は 404・409 を持たない（絞り込みの値違いは 422）", () => {
    const r = opOf("listMyStudentNotes").op.responses;
    expect(r["409"]).toBeUndefined();
    expect(r["422"]).toBeDefined();
  });

  test("応答のスキーマ: list は List、get・save・delete は Detail", () => {
    expect(response200Schema("listMyStudentNotes")).toEqual(["CoachStudentNoteList"]);
    for (const id of ["getMyStudentNote", "saveMyStudentNote", "deleteMyStudentNote"]) {
      expect(response200Schema(id)).toEqual(["CoachStudentNoteDetail"]);
    }
  });

  test("save の本文は SaveCoachStudentNoteRequest で、必須", () => {
    const rb = opOf("saveMyStudentNote").op.requestBody;
    expect(rb.required).toBe(true);
    expect(directRefs(rb)).toEqual([SAVE_REQUEST]);
  });
});

describe("(2) スキーマの形", () => {
  test("6 つのスキーマがある", () => {
    for (const n of [
      "CoachStudentNoteList",
      "CoachStudentNoteSummary",
      "CoachStudentNoteExcerpt",
      "CoachStudentNoteDetail",
      "CoachStudentNote",
      "CoachStudentNoteLesson",
      SAVE_REQUEST,
    ]) {
      expect(adminSchemas[n], `${n} が無い`).toBeDefined();
    }
  });

  test.each([
    ["CoachStudentNoteList", ["students"]],
    ["CoachStudentNoteSummary", ["student_id"]],
    ["CoachStudentNoteExcerpt", ["excerpt", "updated_at"]],
    ["CoachStudentNoteDetail", ["student_id", "note"]],
    ["CoachStudentNote", ["body", "revision", "created_at", "updated_at"]],
    ["CoachStudentNoteLesson", ["booking_id", "starts_at", "ends_at"]],
    [SAVE_REQUEST, ["body", "expected_revision"]],
  ])("%s の required は %j（後から足す項目は required にしない）", (name, required) => {
    expect([...adminSchemas[name].required].sort()).toEqual([...required].sort());
  });

  test("保存の body は maxLength 2000（空は消す意味なので minLength は付けない）", () => {
    const b = adminSchemas[SAVE_REQUEST].properties.body;
    expect(b.type).toBe("string");
    expect(b.maxLength).toBe(2000);
    expect(b.minLength ?? 0).toBe(0);
  });

  test("保存したメモの body も maxLength 2000", () => {
    expect(adminSchemas.CoachStudentNote.properties.body.maxLength).toBe(2000);
  });

  test("一覧の excerpt は maxLength 100", () => {
    expect(adminSchemas.CoachStudentNoteExcerpt.properties.excerpt.maxLength).toBe(100);
  });

  test("revision は整数で minimum 1", () => {
    const r = adminSchemas.CoachStudentNote.properties.revision;
    expect(r.type).toBe("integer");
    expect(r.minimum).toBe(1);
  });

  test("保存の expected_revision は整数か null で minimum 1", () => {
    const e = adminSchemas[SAVE_REQUEST].properties.expected_revision;
    expect(e.type).toEqual(["integer", "null"]);
    expect(e.minimum).toBe(1);
  });

  test("詳細の note は メモか null で、next_lesson・previous_lesson は任意", () => {
    const d = adminSchemas.CoachStudentNoteDetail;
    expect(d.properties.note.oneOf).toEqual([
      { $ref: "#/components/schemas/CoachStudentNote" },
      { type: "null" },
    ]);
    expect(d.required).not.toContain("next_lesson");
    expect(d.required).not.toContain("previous_lesson");
  });

  test("list の query note は任意で enum [with, without]", () => {
    const p = opOf("listMyStudentNotes").op.parameters.find((x: any) => x.name === "note");
    expect(p.in).toBe("query");
    expect(p.required).toBe(false);
    expect(p.schema.enum).toEqual(["with", "without"]);
  });

  test("delete の expected_revision は必須の query で、整数 minimum 1", () => {
    const p = opOf("deleteMyStudentNote").op.parameters.find((x: any) => x.name === "expected_revision");
    expect(p.in).toBe("query");
    expect(p.required).toBe(true);
    expect(p.schema.type).toBe("integer");
    expect(p.schema.minimum).toBe(1);
  });
});

describe("(3) ErrorCode", () => {
  test("note_revision_conflict がある", () => {
    expect(adminSchemas.ErrorCode.enum).toContain("note_revision_conflict");
  });
});

describe("(4) メモのスキーマはコーチ専用の 4 操作だけが指す", () => {
  const noteOps = ["listMyStudentNotes", "getMyStudentNote", "saveMyStudentNote", "deleteMyStudentNote"];
  const noteSchemaNames = Object.keys(adminSchemas).filter(isNoteSchema);

  test("メモのスキーマは 7 つ（6 つの応答・保存の入れ物の名前の取りこぼし・足しすぎを防ぐ）", () => {
    expect(noteSchemaNames.sort()).toEqual(
      [
        "CoachStudentNote",
        "CoachStudentNoteDetail",
        "CoachStudentNoteExcerpt",
        "CoachStudentNoteLesson",
        "CoachStudentNoteList",
        "CoachStudentNoteSummary",
        SAVE_REQUEST,
      ].sort(),
    );
  });

  test("4 操作以外の操作は、$ref をたどってもメモのスキーマに届かない", () => {
    const offenders: string[] = [];
    for (const [id, { op }] of Object.entries(opMap)) {
      if (noteOps.includes(id)) continue;
      const hit = [...reachable(opSchemaRefs(op, admin), adminSchemas)].filter(isNoteSchema);
      if (hit.length) offenders.push(`${id}: ${hit.join(",")}`);
    }
    expect(offenders).toEqual([]);
  });

  test("メモのスキーマ以外のスキーマは、メモのスキーマを指さない（入口は 4 操作だけ）", () => {
    const offenders = Object.entries<any>(adminSchemas)
      .filter(([n]) => !isNoteSchema(n))
      .filter(([, s]) => directRefs(s).some(isNoteSchema))
      .map(([n]) => n);
    expect(offenders).toEqual([]);
  });

  test("components の responses・parameters も、メモのスキーマを指さない", () => {
    const c = { responses: admin.components.responses, parameters: admin.components.parameters };
    expect(directRefs(c).filter(isNoteSchema)).toEqual([]);
  });

  test("4 操作の応答・本文は、どれかのメモのスキーマに届く", () => {
    for (const id of noteOps) {
      const hit = [...reachable(opSchemaRefs(opOf(id).op, admin), adminSchemas)].filter(isNoteSchema);
      expect(hit.length, id).toBeGreaterThan(0);
    }
  });
});

describe("(5) student-app の契約にメモは無い", () => {
  const text = readFileSync(
    fileURLToPath(new URL("../../../specs/contracts/api/student-app/openapi.yaml", import.meta.url)),
    "utf8",
  );

  test("メモのスキーマ・操作・参照が無い", () => {
    expect(Object.keys(student.components.schemas).filter(isNoteSchema)).toEqual([]);
    expect(text).not.toMatch(/CoachStudentNote/);
    expect(text).not.toMatch(/coach_student_note/);
    expect(text).not.toMatch(/student-notes|MyStudentNote/);
    expect(text).not.toMatch(/note_revision_conflict/);
  });

  test("coach_student_note・student_note・note_revision の項目が無い", () => {
    const all = propertyNames(Object.keys(student.components.schemas), student.components.schemas);
    for (const k of ["coach_student_note", "student_note", "coach_note", "note_revision", "revision", "expected_revision"]) {
      expect(all.has(k), k).toBe(false);
    }
  });

  test("note という項目は、既存の動画の相談内容（SubmitVideoRequest）にだけある", () => {
    const holders = Object.keys(student.components.schemas).filter((n) =>
      propertyNames([n], student.components.schemas).has("note"),
    );
    expect(holders).toEqual(["SubmitVideoRequest"]);
  });
});

describe("(6) 既存の予約・生徒の応答にメモの項目は無い", () => {
  const forbidden = ["note", "coach_student_note", "student_note", "coach_note", "note_revision"];

  const names = (starts: string[]) => reachable(starts, adminSchemas);

  test.each([
    ["Booking", ["Booking"]],
    ["CoachBooking", ["CoachBooking"]],
    ["listStudents の応答", response200Schema("listStudents")],
    ["getStudentActivity の応答", response200Schema("getStudentActivity")],
  ])("%s は、たどった先まで note の項目もメモのスキーマも持たない", (_label, starts) => {
    expect(starts.length).toBeGreaterThan(0);
    const reached = names(starts as string[]);
    expect([...reached].filter(isNoteSchema)).toEqual([]);
    const props = propertyNames(reached, adminSchemas);
    for (const k of forbidden) expect(props.has(k), `${k} が ${_label} にある`).toBe(false);
  });

  test("listStudents・getStudentActivity はコーチのメモの操作ではない", () => {
    expect(opOf("listStudents").path).not.toMatch(/student-notes|note/);
    expect(opOf("getStudentActivity").path).not.toMatch(/student-notes|note/);
  });
});
