// @vitest-environment node
// コーチの毎週のまとめ公開（t-641・admin-web の 2 操作）の契約の形。入力はリポジトリ内の openapi.yaml と生成型 schema.ts だけ。
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, expectTypeOf, test } from "vitest";
import { parse } from "yaml";

import type { components } from "@/api/schema";

/* eslint-disable @typescript-eslint/no-explicit-any */
const admin: any = parse(
  readFileSync(
    fileURLToPath(new URL("../../../specs/contracts/api/admin-web/openapi.yaml", import.meta.url)),
    "utf8",
  ),
);
const schemas = admin.components.schemas;

const opOf = (id: string) => {
  for (const [path, item] of Object.entries<any>(admin.paths)) {
    for (const method of ["get", "put", "post", "patch", "delete"]) {
      if (item[method]?.operationId === id) return { path, method, op: item[method] };
    }
  }
  return undefined;
};
const preview = () => opOf("previewWeeklySlots")!;
const publish = () => opOf("publishWeeklySlots")!;
const single = () => opOf("publishSlot")!;

describe("(1) 2 操作の入り口", () => {
  test.each([
    ["previewWeeklySlots", "/slots/weekly-preview", []],
    ["publishWeeklySlots", "/slots/weekly", ["slot.published"]],
  ])("%s は POST %s で、タグ・x-context は scheduling、x-analytics-events は %j", (id, path, events) => {
    const o = opOf(id);
    expect(o, `${id} が無い`).toBeDefined();
    expect(o!.path).toBe(path);
    expect(o!.method).toBe("post");
    expect(o!.op.tags).toEqual(["scheduling"]);
    expect(o!.op["x-context"]).toBe("scheduling");
    expect(o!.op["x-analytics-events"]).toEqual(events);
  });

  test("x-deprecated-roles は publishSlot と同じ（今は publishSlot に無いので、2 操作にも無い）", () => {
    expect(preview().op["x-deprecated-roles"]).toEqual(single().op["x-deprecated-roles"]);
    expect(publish().op["x-deprecated-roles"]).toEqual(single().op["x-deprecated-roles"]);
  });

  test("本文は必須で、preview は Conditions、publish は Request を $ref する", () => {
    for (const [o, ref] of [
      [preview(), "WeeklySlotSeriesConditions"],
      [publish(), "WeeklySlotPublicationRequest"],
    ] as const) {
      expect(o.op.requestBody.required).toBe(true);
      expect(o.op.requestBody.content["application/json"].schema).toEqual({
        $ref: `#/components/schemas/${ref}`,
      });
    }
  });

  test("200 の応答のスキーマは preview が WeeklySlotPreview、publish が WeeklySlotPublicationResult", () => {
    expect(preview().op.responses["200"].content["application/json"].schema).toEqual({
      $ref: "#/components/schemas/WeeklySlotPreview",
    });
    expect(publish().op.responses["200"].content["application/json"].schema).toEqual({
      $ref: "#/components/schemas/WeeklySlotPublicationResult",
    });
  });

  test.each(["previewWeeklySlots", "publishWeeklySlots"])(
    "%s は 401・403・422 が共通の応答で、409 を持たない（重なりは 422 でも 409 でもなく outcome）",
    (id) => {
      const r = opOf(id)!.op.responses;
      expect(r["401"]).toEqual({ $ref: "#/components/responses/Unauthorized" });
      expect(r["403"]).toEqual({ $ref: "#/components/responses/Forbidden" });
      expect(r["422"]).toEqual({ $ref: "#/components/responses/UnprocessableEntity" });
      expect(r["409"]).toBeUndefined();
    },
  );

  test("publish の description に、0 件でも 200（published_count 0）で 422 は外した残りが 0 件だけという規則がある", () => {
    const d: string = publish().op.description;
    expect(d).toMatch(/published_count.*0/);
    expect(d).toMatch(/200/);
    expect(d).toMatch(/外した残りが 0 件/);
    expect(d).toMatch(/この最後の 1 つだけ/);
  });

  test("preview の description に、0 件でも 200（publishable_count 0）がある", () => {
    const d: string = preview().op.description;
    expect(d).toMatch(/0 件でも 200/);
    expect(d).toMatch(/publishable_count/);
  });
});

describe("(2) スキーマの形", () => {
  test("6 つのスキーマがある", () => {
    for (const n of [
      "WeeklySlotSeriesConditions",
      "WeeklySlotPublicationRequest",
      "WeeklySlotOccurrence",
      "WeeklySlotOutcome",
      "WeeklySlotPreview",
      "WeeklySlotPublicationResult",
    ]) {
      expect(schemas[n], `${n} が無い`).toBeDefined();
    }
    expect(Object.keys(schemas).filter((n) => n.startsWith("WeeklySlot")).sort()).toHaveLength(6);
  });

  test("WeeklySlotSeriesConditions に excluded_starts_at は無い", () => {
    const s = schemas.WeeklySlotSeriesConditions;
    expect(Object.keys(s.properties)).not.toContain("excluded_starts_at");
    expect([...s.required].sort()).toEqual(["first_ends_at", "first_starts_at", "sport", "weeks"]);
  });

  test("WeeklySlotPublicationRequest は allOf で Conditions を参照し、excluded_starts_at（日時の配列）を足す", () => {
    const s = schemas.WeeklySlotPublicationRequest;
    expect(s.allOf).toHaveLength(2);
    expect(s.allOf[0]).toEqual({ $ref: "#/components/schemas/WeeklySlotSeriesConditions" });
    const extra = s.allOf[1];
    expect(Object.keys(extra.properties)).toEqual(["excluded_starts_at"]);
    expect(extra.properties.excluded_starts_at.type).toBe("array");
    expect(extra.properties.excluded_starts_at.items).toMatchObject({ type: "string", format: "date-time" });
    expect(extra.required ?? []).not.toContain("excluded_starts_at");
  });

  test("weeks は整数で 2〜12、capacity は整数で 1〜6（publishSlot と同じ）", () => {
    const p = schemas.WeeklySlotSeriesConditions.properties;
    expect(p.weeks).toMatchObject({ type: "integer", minimum: 2, maximum: 12 });
    expect(p.capacity).toMatchObject({ type: "integer", minimum: 1, maximum: 6 });
    expect(p.capacity.minimum).toBe(schemas.PublishSlotRequest.properties.capacity.minimum);
    expect(p.capacity.maximum).toBe(schemas.PublishSlotRequest.properties.capacity.maximum);
  });

  test("WeeklySlotOutcome は 6 値", () => {
    expect(schemas.WeeklySlotOutcome.type).toBe("string");
    expect(schemas.WeeklySlotOutcome.enum).toEqual([
      "publishable",
      "published",
      "excluded",
      "starts_in_the_past",
      "starts_too_far_ahead",
      "overlaps",
    ]);
  });

  test.each([
    ["WeeklySlotOccurrence", ["ends_at", "outcome", "starts_at"]],
    ["WeeklySlotPreview", ["occurrences", "publishable_count"]],
    ["WeeklySlotPublicationResult", ["occurrences", "published_count"]],
  ])("%s の required は %j（slot_id・overlapping_slot_id は後から足す任意項目で required にしない）", (name, required) => {
    expect([...schemas[name].required].sort()).toEqual(required);
  });

  test("slot_id・overlapping_slot_id は任意の uuid で、required に無い", () => {
    const o = schemas.WeeklySlotOccurrence;
    for (const k of ["slot_id", "overlapping_slot_id"]) {
      expect(o.properties[k]).toMatchObject({ type: "string", format: "uuid" });
      expect(o.required).not.toContain(k);
    }
  });

  test("Occurrence の outcome は WeeklySlotOutcome を指し、応答の occurrences は Occurrence の配列", () => {
    expect(schemas.WeeklySlotOccurrence.properties.outcome).toEqual({
      $ref: "#/components/schemas/WeeklySlotOutcome",
    });
    for (const n of ["WeeklySlotPreview", "WeeklySlotPublicationResult"]) {
      const o = schemas[n].properties.occurrences;
      expect(o.type).toBe("array");
      expect(o.items).toEqual({ $ref: "#/components/schemas/WeeklySlotOccurrence" });
    }
  });

  test("新しい ErrorCode は足していない（理由は outcome で返す）", () => {
    expect(schemas.ErrorCode.enum.filter((c: string) => /weekly|series|occurrence/i.test(c))).toEqual([]);
  });
});

describe("(3) 既存の publishSlot は変わっていない", () => {
  test("POST /slots・タグ・x-analytics-events・本文・応答", () => {
    const o = single();
    expect(o.path).toBe("/slots");
    expect(o.method).toBe("post");
    expect(o.op.tags).toEqual(["scheduling"]);
    expect(o.op["x-context"]).toBe("scheduling");
    expect(o.op["x-analytics-events"]).toEqual(["slot.published"]);
    expect(o.op.requestBody.required).toBe(true);
    expect(o.op.requestBody.content["application/json"].schema).toEqual({
      $ref: "#/components/schemas/PublishSlotRequest",
    });
    expect(o.op.responses["201"].content["application/json"].schema).toEqual({ $ref: "#/components/schemas/Slot" });
    expect(Object.keys(o.op.responses).sort()).toEqual(["201", "401", "403", "409", "422"]);
    expect(o.op.responses["409"]).toEqual({ $ref: "#/components/responses/Conflict" });
    expect(o.op.responses["422"]).toEqual({ $ref: "#/components/responses/UnprocessableEntity" });
  });

  test("PublishSlotRequest の項目と required", () => {
    const s = schemas.PublishSlotRequest;
    expect([...s.required].sort()).toEqual(["ends_at", "sport", "starts_at"]);
    expect(Object.keys(s.properties).sort()).toEqual(["capacity", "ends_at", "lesson_menu_id", "sport", "starts_at"]);
    expect(s.properties.capacity).toMatchObject({ type: "integer", minimum: 1, maximum: 6 });
  });
});

describe("(4) 生成型 schema.ts（型の検査。typecheck で落ちる）", () => {
  type Conditions = components["schemas"]["WeeklySlotSeriesConditions"];
  type Request = components["schemas"]["WeeklySlotPublicationRequest"];

  test("Conditions に excluded_starts_at は無く、Request にだけある", () => {
    expectTypeOf<keyof Conditions>().not.toEqualTypeOf<never>();
    expectTypeOf<"excluded_starts_at">().not.toMatchTypeOf<keyof Conditions>();
    expectTypeOf<"excluded_starts_at">().toMatchTypeOf<keyof Request>();
    expectTypeOf<Request["excluded_starts_at"]>().toEqualTypeOf<string[] | undefined>();
    // Request は Conditions を満たす（allOf の交わり）
    expectTypeOf<Request>().toMatchTypeOf<Conditions>();
    // @ts-expect-error Conditions に excluded_starts_at は渡せない
    const bad: Conditions = { sport: "tennis", first_starts_at: "", first_ends_at: "", weeks: 2, excluded_starts_at: [] };
    void bad;
  });

  test("slot_id・overlapping_slot_id は任意、outcome は 6 値", () => {
    type Occ = components["schemas"]["WeeklySlotOccurrence"];
    expectTypeOf<Occ["slot_id"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<Occ["overlapping_slot_id"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<components["schemas"]["WeeklySlotOutcome"]>().toEqualTypeOf<
      "publishable" | "published" | "excluded" | "starts_in_the_past" | "starts_too_far_ahead" | "overlaps"
    >();
  });

  test("生成ファイルの文面でも、Conditions のブロックに excluded_starts_at が無い", () => {
    const text = readFileSync(fileURLToPath(new URL("../src/api/schema.ts", import.meta.url)), "utf8");
    const start = text.indexOf("WeeklySlotSeriesConditions: {");
    expect(start).toBeGreaterThan(0);
    const block = text.slice(start, text.indexOf("};", start));
    expect(block).not.toContain("excluded_starts_at");
    expect(text).toMatch(/WeeklySlotPublicationRequest: components\["schemas"\]\["WeeklySlotSeriesConditions"\] & \{/);
  });
});
