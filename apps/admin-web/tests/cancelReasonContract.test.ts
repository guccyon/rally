// @vitest-environment node
// 生徒のキャンセルの任意の理由と本部での読み取り（t-586）の契約の形。入力はリポジトリ内の 2 つの openapi.yaml だけ。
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
const student = load("student-app");
const admin = load("admin-web");

const studentValues = ["schedule_conflict", "illness_or_injury", "coach_mismatch", "app_trouble", "other"];
const hqValues = ["coach_leave", ...studentValues];

describe("student-app: cancelBooking", () => {
  const schemas = student.components.schemas;

  test("StudentCancelReason は 5 値で、coach_leave を含まない", () => {
    expect(schemas.StudentCancelReason.enum).toEqual(studentValues);
    expect(schemas.StudentCancelReason.enum).not.toContain("coach_leave");
  });

  test("CancelBookingRequest の cancel_reason は StudentCancelReason を指し、どれも required でない", () => {
    const s = schemas.CancelBookingRequest;
    expect(s.properties.cancel_reason.$ref).toBe("#/components/schemas/StudentCancelReason");
    const required: string[] = s.required ?? [];
    for (const k of ["cancel_reason", "cancel_reason_note", "reason"]) {
      expect(required).not.toContain(k);
    }
  });

  test("cancel_reason_note は文字列で maxLength 500", () => {
    const n = schemas.CancelBookingRequest.properties.cancel_reason_note;
    expect(n.type).toBe("string");
    expect(n.maxLength).toBe(500);
  });

  test("reason は deprecated", () => {
    expect(schemas.CancelBookingRequest.properties.reason.deprecated).toBe(true);
  });

  test("本文は任意（requestBody.required が false）", () => {
    expect(student.paths["/bookings/{booking_id}/cancel"].post.requestBody.required).toBe(false);
  });

  test("cancelBooking に 422 がある", () => {
    const op = student.paths["/bookings/{booking_id}/cancel"].post;
    expect(op.operationId).toBe("cancelBooking");
    expect(op.responses["422"].$ref).toBe("#/components/responses/UnprocessableEntity");
  });
});

describe("admin-web: 本部での読み取り", () => {
  const schemas = admin.components.schemas;

  test("BookingCancelReason は 6 値で、この並び", () => {
    expect(schemas.BookingCancelReason.enum).toEqual(hqValues);
  });

  test.each(["CancelledBooking", "BookingStatusChange"])("%s の cancel_reason_note は任意で maxLength 500", (name) => {
    const s = schemas[name];
    const n = s.properties.cancel_reason_note;
    expect(n.type).toBe("string");
    expect(n.maxLength).toBe(500);
    expect(s.required ?? []).not.toContain("cancel_reason_note");
  });

  test("listCancelledBookings の cancel_reason は任意のクエリで、6 値と none", () => {
    const op = admin.paths["/headquarters/cancelled-bookings"]?.get ??
      Object.values<any>(admin.paths)
        .map((p) => p.get)
        .find((g) => g?.operationId === "listCancelledBookings");
    expect(op.operationId).toBe("listCancelledBookings");
    const p = op.parameters.find((x: any) => x.name === "cancel_reason");
    expect(p.in).toBe("query");
    expect(p.required).toBe(false);
    expect(p.schema.enum).toEqual([...hqValues, "none"]);
    expect(p.schema.enum.filter((v: string) => v !== "none")).toEqual(schemas.BookingCancelReason.enum);
  });
});
