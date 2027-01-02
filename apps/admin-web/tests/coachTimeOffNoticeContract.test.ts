// @vitest-environment node
// コーチの「休みの予告」（coach_time_off_notice。t-836 の t1）の契約の形。入力はリポジトリ内の
// 2 つの openapi.yaml と asyncapi.yaml・events.yaml だけ。
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, test } from "vitest";
import { parse } from "yaml";

/* eslint-disable @typescript-eslint/no-explicit-any */
const repoFile = (rel: string) =>
  fileURLToPath(new URL(`../../../${rel}`, import.meta.url));
const load = (app: string): any =>
  parse(readFileSync(repoFile(`specs/contracts/api/${app}/openapi.yaml`), "utf8"));
const admin = load("admin-web");
const student = load("student-app");
const aSchemas = admin.components.schemas;
const sSchemas = student.components.schemas;
const ref = (name: string) => `#/components/schemas/${name}`;

/** operationId で操作を探す（無ければ落とす。何も確かめないまま通らないため） */
function op(doc: any, operationId: string): { method: string; path: string; op: any } {
  for (const [path, item] of Object.entries<any>(doc.paths)) {
    for (const [method, o] of Object.entries<any>(item)) {
      if (o?.operationId === operationId) return { method, path, op: o };
    }
  }
  throw new Error(`操作 ${operationId} が契約に無い`);
}

/** スキーマから $ref を辿り、届く範囲のスキーマ名と、その中の項目名・type を集める */
function walk(doc: any, schema: any, acc = { names: new Set<string>(), keys: new Set<string>(), types: new Set<string>() }) {
  if (!schema || typeof schema !== "object") return acc;
  if (typeof schema.$ref === "string") {
    const name = schema.$ref.replace("#/components/schemas/", "");
    if (acc.names.has(name)) return acc;
    acc.names.add(name);
    return walk(doc, doc.components.schemas[name], acc);
  }
  for (const t of [].concat(schema.type ?? [])) acc.types.add(t);
  for (const [k, v] of Object.entries<any>(schema.properties ?? {})) {
    acc.keys.add(k);
    walk(doc, v, acc);
  }
  for (const key of ["items", "additionalProperties"]) walk(doc, schema[key], acc);
  for (const key of ["oneOf", "anyOf", "allOf"]) for (const s of schema[key] ?? []) walk(doc, s, acc);
  return acc;
}
const okSchema = (doc: any, operationId: string, status = "200") =>
  op(doc, operationId).op.responses[status].content["application/json"].schema;

const ADMIN_OPS: [string, string, string, string[]][] = [
  ["listMyCoachTimeOffNotices", "get", "/coaches/me/time-off-notices", ["200", "401", "403"]],
  ["createMyCoachTimeOffNotice", "post", "/coaches/me/time-off-notices", ["201", "401", "403", "409", "422"]],
  ["updateMyCoachTimeOffNotice", "put", "/coaches/me/time-off-notices/{notice_id}", ["200", "401", "403", "404", "409", "422"]],
  ["withdrawMyCoachTimeOffNotice", "delete", "/coaches/me/time-off-notices/{notice_id}", ["204", "401", "403", "409"]],
];

describe("admin-web: コーチの休みの予告の 4 操作", () => {
  test.each(ADMIN_OPS)("%s は %s %s で、応答は決めた状態コードだけ", (id, method, path, statuses) => {
    const found = op(admin, id);
    expect(found.method).toBe(method);
    expect(found.path).toBe(path);
    expect(Object.keys(found.op.responses).sort()).toEqual(statuses);
  });

  test.each(ADMIN_OPS)("%s は scheduling・x-analytics-events が空・x-deprecated-roles を持つ", (id) => {
    const o = op(admin, id).op;
    expect(o.tags).toEqual(["scheduling"]);
    expect(o["x-context"]).toBe("scheduling");
    expect(o["x-analytics-events"]).toEqual([]);
    expect(o["x-deprecated-roles"]).toEqual([
      expect.objectContaining({ role: "coach", "x-deprecated-at": "2026-11-11" }),
    ]);
  });

  test("一覧は CoachTimeOffNoticeList、残す・直すは SaveCoachTimeOffNoticeRequest を受けて CoachTimeOffNotice を返す", () => {
    expect(okSchema(admin, "listMyCoachTimeOffNotices").$ref).toBe(ref("CoachTimeOffNoticeList"));
    const saves: [string, string][] = [
      ["createMyCoachTimeOffNotice", "201"],
      ["updateMyCoachTimeOffNotice", "200"],
    ];
    for (const [id, status] of saves) {
      const o = op(admin, id).op;
      expect(o.requestBody.required).toBe(true);
      expect(o.requestBody.content["application/json"].schema.$ref).toBe(ref("SaveCoachTimeOffNoticeRequest"));
      expect(okSchema(admin, id, status).$ref).toBe(ref("CoachTimeOffNotice"));
    }
  });

  test("取り消しは本文なしで、204 に本文が無い。取り消す対象は notice_id（UUID）", () => {
    const o = op(admin, "withdrawMyCoachTimeOffNotice").op;
    expect(o.requestBody).toBeUndefined();
    expect(o.responses["204"].content).toBeUndefined();
    const idParam = admin.components.parameters.TimeOffNoticeId;
    expect(idParam).toMatchObject({ name: "notice_id", in: "path", required: true, schema: { type: "string", format: "uuid" } });
    for (const id of ["updateMyCoachTimeOffNotice", "withdrawMyCoachTimeOffNotice"]) {
      expect(op(admin, id).op.parameters).toEqual([{ $ref: "#/components/parameters/TimeOffNoticeId" }]);
    }
  });

  test("説明に判定の順と、DELETE の冪等・お休み中に直せる範囲の案 A・B・C が書いてある", () => {
    const put = op(admin, "updateMyCoachTimeOffNotice").op.description as string;
    expect(put).toContain("time_off_notice_ended");
    expect(put).toContain("time_off_notice_started");
    expect(put).toContain("time_off_notice_overlaps");
    expect(put.indexOf("time_off_notice_ended")).toBeLessThan(put.indexOf("time_off_notice_started"));
    expect(put.indexOf("time_off_notice_started")).toBeLessThan(put.indexOf("time_off_notice_overlaps"));
    for (const c of ["案 A", "案 B", "案 C"]) expect(put).toContain(c);
    const del = op(admin, "withdrawMyCoachTimeOffNotice").op.description as string;
    expect(del).toContain("204");
    expect(del).toContain("冪等");
  });
});

describe("admin-web: スキーマ", () => {
  test("SaveCoachTimeOffNoticeRequest: starts_on・ends_on が必須、message は string か null で 100 字まで", () => {
    const s = aSchemas.SaveCoachTimeOffNoticeRequest;
    expect([...s.required].sort()).toEqual(["ends_on", "starts_on"]);
    expect(Object.keys(s.properties).sort()).toEqual(["ends_on", "message", "starts_on"]);
    expect(s.properties.starts_on).toMatchObject({ type: "string", format: "date" });
    expect(s.properties.ends_on).toMatchObject({ type: "string", format: "date" });
    expect([...s.properties.message.type].sort()).toEqual(["null", "string"]);
    expect(s.properties.message.maxLength).toBe(100);
  });

  test("CoachTimeOffNotice: 9 項目すべて必須で、日付と日時の形", () => {
    const s = aSchemas.CoachTimeOffNotice;
    const keys = ["notice_id", "starts_on", "ends_on", "returns_on", "starts_at", "ends_at", "message", "created_at", "updated_at"];
    expect(Object.keys(s.properties).sort()).toEqual([...keys].sort());
    expect([...s.required].sort()).toEqual([...keys].sort());
    expect(s.properties.notice_id.format).toBe("uuid");
    for (const k of ["starts_on", "ends_on", "returns_on"]) expect(s.properties[k].format).toBe("date");
    for (const k of ["starts_at", "ends_at", "created_at", "updated_at"]) expect(s.properties[k].format).toBe("date-time");
    expect([...s.properties.message.type].sort()).toEqual(["null", "string"]);
  });

  test("CoachTimeOffNoticeList: notices と、画面が送る前に確かめる 4 つの値が必須", () => {
    const s = aSchemas.CoachTimeOffNoticeList;
    const keys = ["notices", "earliest_starts_on", "latest_starts_on", "max_days", "max_message_length"];
    expect([...s.required].sort()).toEqual([...keys].sort());
    expect(Object.keys(s.properties).sort()).toEqual([...keys].sort());
    expect(s.properties.notices.items.$ref).toBe(ref("CoachTimeOffNotice"));
    expect(s.properties.earliest_starts_on.format).toBe("date");
    expect(s.properties.latest_starts_on.format).toBe("date");
    expect(s.properties.max_days.type).toBe("integer");
    expect(s.properties.max_message_length.type).toBe("integer");
  });

  test("ErrorCode に 3 つの code があり、coach_leave_overlaps はそのまま残る", () => {
    const codes = aSchemas.ErrorCode.enum as string[];
    for (const c of ["time_off_notice_overlaps", "time_off_notice_started", "time_off_notice_ended", "coach_leave_overlaps", "leave_preview_outdated"]) {
      expect(codes).toContain(c);
    }
  });

  test("操作が参照するスキーマに、真偽の項目（type: boolean）が無い", () => {
    for (const [id] of ADMIN_OPS) {
      const found = op(admin, id).op;
      const acc = walk(admin, found.requestBody?.content?.["application/json"]?.schema);
      for (const status of Object.keys(found.responses)) {
        const sc = found.responses[status].content?.["application/json"]?.schema;
        if (sc && !sc.$ref?.includes("/responses/")) walk(admin, sc, acc);
      }
      expect([...acc.types], `${id} から届くスキーマに boolean がある`).not.toContain("boolean");
    }
  });
});

describe("student-app: listCoachTimeOffNotices と生徒側の 2 スキーマ", () => {
  test("GET /coaches/{coach_id}/time-off-notices。scheduling・x-analytics-events が空・応答は 200・401・403・404", () => {
    const found = op(student, "listCoachTimeOffNotices");
    expect(found.method).toBe("get");
    expect(found.path).toBe("/coaches/{coach_id}/time-off-notices");
    expect(found.op["x-context"]).toBe("scheduling");
    expect(found.op["x-analytics-events"]).toEqual([]);
    expect(found.op["x-deprecated-roles"]).toBeUndefined();
    expect(found.op.parameters).toEqual([{ $ref: "#/components/parameters/CoachId" }]);
    expect(Object.keys(found.op.responses).sort()).toEqual(["200", "401", "403", "404"]);
    expect(okSchema(student, "listCoachTimeOffNotices").$ref).toBe(ref("CoachTimeOffNoticeList"));
    expect(found.op.description).toContain("getCoachProfile");
  });

  test("CoachTimeOffNotice: created_at・updated_at が無く、必須は 6 項目、message だけ任意", () => {
    const s = sSchemas.CoachTimeOffNotice;
    expect(Object.keys(s.properties).sort()).toEqual(
      ["ends_at", "ends_on", "message", "notice_id", "returns_on", "starts_at", "starts_on"],
    );
    expect([...s.required].sort()).toEqual(["ends_at", "ends_on", "notice_id", "returns_on", "starts_at", "starts_on"]);
    expect(s.properties).not.toHaveProperty("created_at");
    expect(s.properties).not.toHaveProperty("updated_at");
    expect([...s.properties.message.type].sort()).toEqual(["null", "string"]);
  });

  test("CoachTimeOffNoticeList: notices だけ（必須）", () => {
    const s = sSchemas.CoachTimeOffNoticeList;
    expect(s.required).toEqual(["notices"]);
    expect(Object.keys(s.properties)).toEqual(["notices"]);
    expect(s.properties.notices.items.$ref).toBe(ref("CoachTimeOffNotice"));
  });

  test("届くスキーマに真偽の項目（type: boolean）が無く、ErrorCode は変わらない（3 つの code を足さない）", () => {
    const acc = walk(student, okSchema(student, "listCoachTimeOffNotices"));
    expect([...acc.names].sort()).toEqual(["CoachTimeOffNotice", "CoachTimeOffNoticeList"]);
    expect([...acc.types]).not.toContain("boolean");
    expect((sSchemas.ErrorCode.enum as string[]).filter((c) => c.includes("time_off"))).toEqual([]);
  });
});

describe("既存の応答は変わらない（休みの予告の項目が出ない）", () => {
  test("getCoachProfile の 200 応答は今の 5 項目のまま（$ref を辿って確かめる）", () => {
    const acc = walk(student, okSchema(student, "getCoachProfile"));
    expect([...acc.names]).toContain("CoachProfile");
    expect([...acc.keys].filter((k) => /time_off|notice|returns_on/.test(k))).toEqual([]);
    const s = sSchemas.CoachProfile;
    expect(Object.keys(s.properties).sort()).toEqual(["bio", "coach_id", "display_name", "is_favorite", "sports"]);
    expect([...s.required].sort()).toEqual(["bio", "coach_id", "display_name", "is_favorite", "sports"]);
  });

  test.each([
    ["listCoaches"],
    ["getCoachOverview"],
    ["getCoachLeavePreview"],
    ["startCoachLeave"],
    ["listMyCoachSlots"],
  ])("本部・コーチの既存の操作 %s の応答に time_off 系の項目・スキーマが無い", (id) => {
    const found = op(admin, id).op;
    let checked = 0;
    for (const [status, r] of Object.entries<any>(found.responses)) {
      const sc = r.content?.["application/json"]?.schema;
      if (!sc || !status.startsWith("2")) continue;
      const acc = walk(admin, sc);
      checked += acc.names.size + acc.keys.size;
      expect([...acc.keys, ...acc.names].filter((k) => /time_?off|TimeOff/.test(k))).toEqual([]);
    }
    expect(checked, `${id} の 200 応答から何も辿れていない`).toBeGreaterThan(0);
  });

  test("休みの予告のパスは、新しい操作のパスだけ（本部のコーチのお休みのパスに混ざらない）", () => {
    for (const doc of [admin, student]) {
      for (const [path, item] of Object.entries<any>(doc.paths)) {
        if (!/time-off/.test(path)) continue;
        for (const o of Object.values<any>(item)) {
          expect(o.operationId).toMatch(/TimeOffNotice/);
        }
      }
    }
    // 本部の「コーチのお休み」の操作は、休みの予告の操作とパスを分けたまま
    const leave = op(admin, "startCoachLeave");
    expect(leave.path).not.toMatch(/time-off/);
    expect(leave.op.description).not.toMatch(/time_off_notice/);
  });
});

describe("境界間イベントと行動イベントに休みの予告が出ない", () => {
  test.each([["specs/contracts/events/asyncapi.yaml"], ["specs/analytics/events.yaml"]])(
    "%s に time_off・TimeOff が無い",
    (rel) => {
      const text = readFileSync(repoFile(rel), "utf8");
      expect(text).not.toMatch(/time_?off/i);
    },
  );
});
