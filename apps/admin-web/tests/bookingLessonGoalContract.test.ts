// @vitest-environment node
// レッスンの前の「やりたいこと」（booking_lesson_goal。t-699）の契約の形。入力はリポジトリ内の 2 つの openapi.yaml だけ。
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, test } from "vitest";
import { parse } from "yaml";

/* eslint-disable @typescript-eslint/no-explicit-any */
const path = (app: string) =>
  fileURLToPath(new URL(`../../../specs/contracts/api/${app}/openapi.yaml`, import.meta.url));
const studentText = readFileSync(path("student-app"), "utf8");
const adminText = readFileSync(path("admin-web"), "utf8");
const student: any = parse(studentText);
const admin: any = parse(adminText);
const sSchemas = student.components.schemas;
const aSchemas = admin.components.schemas;

describe("student-app: saveMyBookingLessonGoal", () => {
  const op = student.paths["/bookings/{booking_id}/lesson-goal"]?.put;

  test("PUT /bookings/{booking_id}/lesson-goal にあり、operationId が saveMyBookingLessonGoal", () => {
    expect(op).toBeDefined();
    expect(op.operationId).toBe("saveMyBookingLessonGoal");
  });

  test("応答の状態は 200・401・403・404・409・422 だけ", () => {
    expect(Object.keys(op.responses).sort()).toEqual(["200", "401", "403", "404", "409", "422"]);
    expect(op.responses["200"].content["application/json"].schema.$ref).toBe(
      "#/components/schemas/BookingLessonGoal",
    );
  });

  test("本文は必須で SaveBookingLessonGoalRequest", () => {
    expect(op.requestBody.required).toBe(true);
    expect(op.requestBody.content["application/json"].schema.$ref).toBe(
      "#/components/schemas/SaveBookingLessonGoalRequest",
    );
  });

  test("SaveBookingLessonGoalRequest.body は minLength 1・maxLength 300 で required [body]", () => {
    const s = sSchemas.SaveBookingLessonGoalRequest;
    expect(s.required).toEqual(["body"]);
    expect(s.properties.body.type).toBe("string");
    expect(s.properties.body.minLength).toBe(1);
    expect(s.properties.body.maxLength).toBe(300);
  });

  test("ErrorCode に booking_already_started がある", () => {
    expect(sSchemas.ErrorCode.enum).toContain("booking_already_started");
  });
});

describe("BookingLessonGoal は両方の契約で同じ形", () => {
  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: body と updated_at が required", (_name, schemas) => {
    const s = (schemas as any).BookingLessonGoal;
    expect([...s.required].sort()).toEqual(["body", "updated_at"]);
    expect(s.properties.body.type).toBe("string");
    expect(s.properties.updated_at.type).toBe("string");
    expect(s.properties.updated_at.format).toBe("date-time");
  });

  test("properties の形（型・長さ・format）が一致する", () => {
    const pick = (s: any) => ({
      required: [...s.required].sort(),
      props: Object.fromEntries(
        Object.entries<any>(s.properties).map(([k, v]) => [
          k,
          { type: v.type, format: v.format, minLength: v.minLength, maxLength: v.maxLength },
        ]),
      ),
    });
    expect(pick(aSchemas.BookingLessonGoal)).toEqual(pick(sSchemas.BookingLessonGoal));
    expect(sSchemas.BookingLessonGoal.properties.body.minLength).toBe(1);
    expect(sSchemas.BookingLessonGoal.properties.body.maxLength).toBe(300);
  });
});

describe("足した項目は任意で、Booking には足さない", () => {
  test("MyBooking の lesson_goal・lesson_goal_editable_until は定義があり required に無い", () => {
    const s = sSchemas.MyBooking;
    expect(s.properties.lesson_goal).toBeDefined();
    expect(s.properties.lesson_goal_editable_until).toBeDefined();
    expect(s.required).not.toContain("lesson_goal");
    expect(s.required).not.toContain("lesson_goal_editable_until");
    expect(JSON.stringify(s.properties.lesson_goal)).toContain("#/components/schemas/BookingLessonGoal");
  });

  test("lesson_goal_editable_until は時刻（date-time）で、null もありうる", () => {
    const p = sSchemas.MyBooking.properties.lesson_goal_editable_until;
    expect(p.format).toBe("date-time");
    expect(p.type).toEqual(expect.arrayContaining(["string", "null"]));
  });

  test("CoachBooking の lesson_goal は BookingLessonGoal で、required に無い", () => {
    const s = aSchemas.CoachBooking;
    expect(s.properties.lesson_goal.$ref).toBe("#/components/schemas/BookingLessonGoal");
    expect(s.required).not.toContain("lesson_goal");
  });

  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: Booking に lesson_goal 系の項目が無い", (_name, schemas) => {
    const b = (schemas as any).Booking;
    expect(Object.keys(b.properties).filter((k) => k.startsWith("lesson_goal"))).toEqual([]);
    expect(JSON.stringify(b)).not.toContain("lesson_goal");
    expect(b.required ?? []).not.toContain("lesson_goal");
  });
});

describe("真偽の lesson_goal_editable は無い（書けるかは時刻 _until だけで返す）", () => {
  test.each([
    ["student-app", studentText],
    ["admin-web", adminText],
  ])("%s の契約に _until の付かない lesson_goal_editable が無い", (_name, text) => {
    expect(text).not.toMatch(/lesson_goal_editable(?!_until)/);
  });

  test("どの schema の項目名にも lesson_goal_editable が無い（_until は MyBooking だけ）", () => {
    expect(aSchemas.CoachBooking.properties.lesson_goal_editable).toBeUndefined();
    expect(sSchemas.MyBooking.properties.lesson_goal_editable).toBeUndefined();
    expect(adminText).not.toContain("lesson_goal_editable");
  });
});
