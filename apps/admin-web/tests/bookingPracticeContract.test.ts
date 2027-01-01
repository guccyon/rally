// @vitest-environment node
// コーチが残す「次までの練習」（booking_practice。t-746 の t1）の契約の形。入力はリポジトリ内の 2 つの openapi.yaml だけ。
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, test } from "vitest";
import { parse } from "yaml";

/* eslint-disable @typescript-eslint/no-explicit-any */
const path = (app: string) =>
  fileURLToPath(new URL(`../../../specs/contracts/api/${app}/openapi.yaml`, import.meta.url));
const student: any = parse(readFileSync(path("student-app"), "utf8"));
const admin: any = parse(readFileSync(path("admin-web"), "utf8"));
const sSchemas = student.components.schemas;
const aSchemas = admin.components.schemas;
const ref = (name: string) => `#/components/schemas/${name}`;

describe("admin-web: saveMyCoachBookingPractice", () => {
  const op = admin.paths["/coaches/me/bookings/{booking_id}/practice"]?.put;

  test("PUT /coaches/me/bookings/{booking_id}/practice にあり、operationId が saveMyCoachBookingPractice", () => {
    expect(op).toBeDefined();
    expect(op.operationId).toBe("saveMyCoachBookingPractice");
  });

  test("応答の状態は 200・401・403・404・409・422 だけで、200 は BookingPractice", () => {
    expect(Object.keys(op.responses).sort()).toEqual(["200", "401", "403", "404", "409", "422"]);
    expect(op.responses["200"].content["application/json"].schema.$ref).toBe(ref("BookingPractice"));
  });

  test("本文は必須で SaveBookingPracticeRequest（body は 1〜300 文字で required [body]）", () => {
    expect(op.requestBody.required).toBe(true);
    expect(op.requestBody.content["application/json"].schema.$ref).toBe(ref("SaveBookingPracticeRequest"));
    const s = aSchemas.SaveBookingPracticeRequest;
    expect(s.required).toEqual(["body"]);
    expect(s.properties.body.type).toBe("string");
    expect(s.properties.body.minLength).toBe(1);
    expect(s.properties.body.maxLength).toBe(300);
  });
});

describe("student-app: markMyBookingPracticeDone・unmarkMyBookingPracticeDone", () => {
  const item = student.paths["/bookings/{booking_id}/practice/done"];

  test.each([
    ["put", "markMyBookingPracticeDone"],
    ["delete", "unmarkMyBookingPracticeDone"],
  ])("%s の operationId が %s で、本文なし・x-analytics-events は空", (method, operationId) => {
    const op = item?.[method];
    expect(op).toBeDefined();
    expect(op.operationId).toBe(operationId);
    expect(op.requestBody).toBeUndefined();
    expect(op["x-analytics-events"]).toEqual([]);
  });

  test.each(["put", "delete"])("%s の応答の状態は 200・401・403・404・409 だけで、200 は BookingPractice", (method) => {
    const op = item[method];
    expect(Object.keys(op.responses).sort()).toEqual(["200", "401", "403", "404", "409"]);
    expect(op.responses["200"].content["application/json"].schema.$ref).toBe(ref("BookingPractice"));
  });
});

describe("BookingPractice・PreviousBookingPractice は両方の契約で同じ形", () => {
  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: BookingPractice の properties・required", (_name, schemas) => {
    const s = (schemas as any).BookingPractice;
    expect(Object.keys(s.properties).sort()).toEqual(["body", "done_at", "updated_at"]);
    expect([...s.required].sort()).toEqual(["body", "done_at", "updated_at"]);
    expect(s.properties.body.type).toBe("string");
    expect(s.properties.body.minLength).toBe(1);
    expect(s.properties.body.maxLength).toBe(300);
    expect(s.properties.updated_at.format).toBe("date-time");
    expect(s.properties.done_at.format).toBe("date-time");
    expect(s.properties.done_at.type).toEqual(expect.arrayContaining(["string", "null"]));
  });

  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: PreviousBookingPractice の properties・required", (_name, schemas) => {
    const s = (schemas as any).PreviousBookingPractice;
    expect(Object.keys(s.properties).sort()).toEqual(["booking_id", "practice", "starts_at"]);
    expect([...s.required].sort()).toEqual(["booking_id", "practice", "starts_at"]);
    expect(s.properties.booking_id.format).toBe("uuid");
    expect(s.properties.starts_at.format).toBe("date-time");
    expect(s.properties.practice.$ref).toBe(ref("BookingPractice"));
  });
});

describe("足した項目は任意で、本部の Booking には足さない", () => {
  test("CoachBooking の practice・practice_editable_from・previous_practice は定義があり required に無い", () => {
    const s = aSchemas.CoachBooking;
    expect(s.properties.practice.$ref).toBe(ref("BookingPractice"));
    expect(s.properties.previous_practice.$ref).toBe(ref("PreviousBookingPractice"));
    expect(s.properties.practice_editable_from.format).toBe("date-time");
    expect(s.properties.practice_editable_from.type).toEqual(expect.arrayContaining(["string", "null"]));
    for (const k of ["practice", "practice_editable_from", "previous_practice"]) {
      expect(s.required ?? []).not.toContain(k);
    }
  });

  test("CoachBooking の lesson_goal は変わらない（BookingLessonGoal で required に無い）", () => {
    const s = aSchemas.CoachBooking;
    expect(s.properties.lesson_goal.$ref).toBe(ref("BookingLessonGoal"));
    expect(s.required ?? []).not.toContain("lesson_goal");
  });

  test("MyBooking の practice・previous_practice は定義があり required に無い", () => {
    const s = sSchemas.MyBooking;
    expect(JSON.stringify(s.properties.practice)).toContain(ref("BookingPractice"));
    expect(JSON.stringify(s.properties.previous_practice)).toContain(ref("PreviousBookingPractice"));
    expect(s.required ?? []).not.toContain("practice");
    expect(s.required ?? []).not.toContain("previous_practice");
  });

  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: Booking に practice 系の項目が無い", (_name, schemas) => {
    const b = (schemas as any).Booking;
    expect(Object.keys(b.properties).filter((k) => k.includes("practice"))).toEqual([]);
    expect(JSON.stringify(b)).not.toContain("practice");
  });
});

describe("新しい ErrorCode は足さない", () => {
  test.each([
    ["student-app", sSchemas],
    ["admin-web", aSchemas],
  ])("%s: ErrorCode に practice を含む値が無い", (_name, schemas) => {
    const codes: string[] = (schemas as any).ErrorCode.enum;
    expect(codes.filter((c) => c.includes("practice"))).toEqual([]);
  });
});
