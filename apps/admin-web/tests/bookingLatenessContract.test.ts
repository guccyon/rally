// @vitest-environment node
// 生徒が知らせる「遅れの知らせ」（booking_lateness。t-781 の t1）の契約の形。入力はリポジトリ内の 2 つの openapi.yaml だけ。
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, test } from "vitest";
import { parse } from "yaml";

/* eslint-disable @typescript-eslint/no-explicit-any */
const path = (app: string) =>
  fileURLToPath(
    new URL(
      `../../../specs/contracts/api/${app}/openapi.yaml`,
      import.meta.url,
    ),
  );
const student: any = parse(readFileSync(path("student-app"), "utf8"));
const admin: any = parse(readFileSync(path("admin-web"), "utf8"));
const sSchemas = student.components.schemas;
const aSchemas = admin.components.schemas;
const ref = (name: string) => `#/components/schemas/${name}`;
const MINUTES = [5, 10, 15, 20, 30];
const item = student.paths["/bookings/{booking_id}/lateness"];

describe("student-app: notifyMyBookingLateness・withdrawMyBookingLateness", () => {
  test("パスは /bookings/{booking_id}/lateness で、/my/bookings/... は契約のどこにも無い", () => {
    expect(item).toBeDefined();
    for (const doc of [student, admin]) {
      expect(
        Object.keys(doc.paths).filter(
          (p) => p.includes("/my/bookings/") && p.includes("lateness"),
        ),
      ).toEqual([]);
    }
  });

  test.each([
    ["put", "notifyMyBookingLateness"],
    ["delete", "withdrawMyBookingLateness"],
  ])(
    "%s の operationId が %s で、scheduling・x-analytics-events は空",
    (method, operationId) => {
      const op = item[method];
      expect(op.operationId).toBe(operationId);
      expect(op.tags).toEqual(["scheduling"]);
      expect(op["x-context"]).toBe("scheduling");
      expect(op["x-analytics-events"]).toEqual([]);
    },
  );

  test("PUT: 本文は必須で NotifyBookingLatenessRequest、200 は BookingLateness、応答は 200・401・403・404・409・422 だけ", () => {
    const op = item.put;
    expect(op.requestBody.required).toBe(true);
    expect(op.requestBody.content["application/json"].schema.$ref).toBe(
      ref("NotifyBookingLatenessRequest"),
    );
    expect(Object.keys(op.responses).sort()).toEqual([
      "200",
      "401",
      "403",
      "404",
      "409",
      "422",
    ]);
    expect(op.responses["200"].content["application/json"].schema.$ref).toBe(
      ref("BookingLateness"),
    );
  });

  test("DELETE: 本文なしで、応答は 204・401・403・404・409 だけ（204 に本文なし）", () => {
    const op = item.delete;
    expect(op.requestBody).toBeUndefined();
    expect(Object.keys(op.responses).sort()).toEqual([
      "204",
      "401",
      "403",
      "404",
      "409",
    ]);
    expect(op.responses["204"].content).toBeUndefined();
  });

  test("NotifyBookingLatenessRequest は minutes だけ（5・10・15・20・30）", () => {
    const s = sSchemas.NotifyBookingLatenessRequest;
    expect(s.required).toEqual(["minutes"]);
    expect(Object.keys(s.properties)).toEqual(["minutes"]);
    expect(s.properties.minutes.type).toBe("integer");
    expect(s.properties.minutes.enum).toEqual(MINUTES);
  });
});

describe("BookingLateness は両方の契約で同じ形", () => {
  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: properties・required", (_name, schemas) => {
    const s = (schemas as any).BookingLateness;
    expect(Object.keys(s.properties).sort()).toEqual([
      "minutes",
      "notified_at",
    ]);
    expect([...s.required].sort()).toEqual(["minutes", "notified_at"]);
    expect(s.properties.minutes.type).toBe("integer");
    expect(s.properties.minutes.enum).toEqual(MINUTES);
    expect(s.properties.notified_at.format).toBe("date-time");
  });
});

describe("足した項目は任意で、本部の Booking には足さない", () => {
  test("MyBooking の lateness・lateness_notifiable_from・lateness_notifiable_until は定義があり required に無い", () => {
    const s = sSchemas.MyBooking;
    expect(JSON.stringify(s.properties.lateness)).toContain(
      ref("BookingLateness"),
    );
    for (const k of ["lateness_notifiable_from", "lateness_notifiable_until"]) {
      expect(s.properties[k].format).toBe("date-time");
      expect(s.properties[k].type).toEqual(
        expect.arrayContaining(["string", "null"]),
      );
    }
    for (const k of [
      "lateness",
      "lateness_notifiable_from",
      "lateness_notifiable_until",
    ]) {
      expect(s.required ?? []).not.toContain(k);
    }
  });

  test("CoachBooking の lateness は BookingLateness か null で required に無く、境目・真偽の項目は無い", () => {
    const s = aSchemas.CoachBooking;
    expect(JSON.stringify(s.properties.lateness)).toContain(
      ref("BookingLateness"),
    );
    expect(JSON.stringify(s.properties.lateness)).toContain('"null"');
    expect(s.required ?? []).not.toContain("lateness");
    expect(
      Object.keys(s.properties).filter(
        (k) => k.startsWith("lateness") && k !== "lateness",
      ),
    ).toEqual([]);
  });

  test("既存の項目は変わらない（CoachBooking の lesson_goal・practice 系、MyBooking の lesson_goal・practice 系）", () => {
    const c = aSchemas.CoachBooking;
    expect(c.properties.lesson_goal.$ref).toBe(ref("BookingLessonGoal"));
    expect(c.properties.practice.$ref).toBe(ref("BookingPractice"));
    expect(c.properties.previous_practice.$ref).toBe(
      ref("PreviousBookingPractice"),
    );
    const m = sSchemas.MyBooking;
    for (const k of [
      "lesson_goal",
      "lesson_goal_editable_until",
      "practice",
      "previous_practice",
    ]) {
      expect(m.properties[k]).toBeDefined();
    }
  });

  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: Booking に lateness 系の項目が無い", (_name, schemas) => {
    const b = (schemas as any).Booking;
    expect(
      Object.keys(b.properties).filter(
        (k) => k.includes("lateness") || k.includes("late"),
      ),
    ).toEqual([]);
    expect(JSON.stringify(b)).not.toContain("lateness");
  });

  test("本部の一覧（listBookings）・詳細（getBooking）の応答が辿るスキーマに lateness も late を含む項目も無い", () => {
    const ops = Object.values(admin.paths).flatMap((p: any) =>
      Object.values(p),
    ) as any[];
    const collect = (node: any, names: Set<string>) => {
      if (node === null || typeof node !== "object") return;
      if (Array.isArray(node)) {
        node.forEach((n) => collect(n, names));
        return;
      }
      if (typeof node.$ref === "string") {
        const name = node.$ref.replace("#/components/schemas/", "");
        if (names.has(name)) return;
        names.add(name);
        collect(aSchemas[name], names);
        return;
      }
      for (const v of Object.values(node)) collect(v, names);
    };
    const names = new Set<string>();
    for (const id of ["listBookings", "getBooking"]) {
      const op = ops.find((o) => o?.operationId === id);
      expect(op, `${id} が admin-web の openapi に無い`).toBeDefined();
      const schema = op.responses["200"].content["application/json"].schema;
      expect(schema).toBeDefined();
      collect(schema, names);
    }
    for (const n of [
      "HeadquartersBookingList",
      "HeadquartersBooking",
      "HeadquartersBookingDetail",
      "Booking",
    ]) {
      expect([...names]).toContain(n);
    }
    for (const n of names) {
      expect(aSchemas[n], `${n} のスキーマが無い`).toBeDefined();
      const keys = Object.keys(aSchemas[n].properties ?? {});
      expect(
        keys.filter((k) => k.includes("lateness") || k.includes("late")),
        `${n} に lateness 系の項目がある`,
      ).toEqual([]);
    }
  });

  test("admin-web に遅れの知らせの操作は足さない（読むだけ）", () => {
    const ops = Object.values(admin.paths)
      .flatMap((p: any) => Object.values(p))
      .map((op: any) => op?.operationId)
      .filter(
        (id: unknown): id is string =>
          typeof id === "string" && /lateness/i.test(id),
      );
    expect(ops).toEqual([]);
  });
});

describe("ErrorCode", () => {
  test("student-app の ErrorCode に lateness_not_yet_notifiable がある", () => {
    expect(sSchemas.ErrorCode.enum).toContain("lateness_not_yet_notifiable");
  });

  test("admin-web の ErrorCode には足さない", () => {
    expect(
      (aSchemas.ErrorCode.enum as string[]).filter((c) =>
        c.includes("lateness"),
      ),
    ).toEqual([]);
  });
});

describe("境界間イベントと行動イベントに遅れの知らせが出ない", () => {
  test.each([
    ["specs/contracts/events/asyncapi.yaml"],
    ["specs/analytics/events.yaml"],
  ])("%s に lateness が無い", (rel) => {
    const text = readFileSync(
      fileURLToPath(new URL(`../../../${rel}`, import.meta.url)),
      "utf8",
    );
    expect(text).not.toMatch(/lateness/i);
  });
});
