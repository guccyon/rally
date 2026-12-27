// @vitest-environment node
// 通話品質の読み取り 2 操作（#1538）の契約の形。入力はリポジトリ内の openapi.yaml だけ。
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, test } from "vitest";
import { parse } from "yaml";

/* eslint-disable @typescript-eslint/no-explicit-any */
const doc: any = parse(
  readFileSync(
    fileURLToPath(new URL("../../../specs/contracts/api/admin-web/openapi.yaml", import.meta.url)),
    "utf8",
  ),
);

const operations = [
  { path: "/headquarters/call-quality/sessions", operationId: "listCallQualitySessions" },
  { path: "/headquarters/call-quality/coaches", operationId: "listCoachCallQuality" },
];

describe.each(operations)("$operationId", ({ path, operationId }) => {
  const methods = () => Object.keys(doc.paths[path] ?? {});

  test(`${path} は GET だけで、operationId が ${operationId}`, () => {
    expect(methods()).toEqual(["get"]);
    expect(doc.paths[path].get.operationId).toBe(operationId);
  });

  test("operationId が契約の中で一意", () => {
    const ids = Object.values<any>(doc.paths).flatMap((item) =>
      Object.values<any>(item)
        .map((op) => op?.operationId)
        .filter(Boolean),
    );
    expect(ids.filter((id) => id === operationId)).toHaveLength(1);
  });

  test("行動イベントは空（x-analytics-events: []）", () => {
    expect(doc.paths[path].get["x-analytics-events"]).toEqual([]);
  });

  test("応答に 403（本部以外）と 422（期間の誤り）がある", () => {
    const responses = doc.paths[path].get.responses;
    expect(Object.keys(responses)).toEqual(expect.arrayContaining(["200", "403", "422"]));
    expect(responses["403"].$ref).toBe("#/components/responses/Forbidden");
    expect(responses["422"].$ref).toBe("#/components/responses/UnprocessableEntity");
  });

  test("クエリは from・to の任意の日付だけ", () => {
    const params = doc.paths[path].get.parameters;
    expect(params.map((p: any) => p.name).sort()).toEqual(["from", "to"]);
    for (const p of params) {
      expect(p.in).toBe("query");
      expect(p.required).toBe(false);
      expect(p.schema).toEqual({ type: "string", format: "date" });
    }
  });

  test("説明が式の正本と評価器の ADR をファイル名で指し、画面は計算しない", () => {
    const description: string = doc.paths[path].get.description;
    expect(description).toContain("specs/analytics/kpi.yaml");
    expect(description).toContain("call_quality_score");
    expect(description).toContain("docs/adr/0017-kpi-semantic-layer-evaluator.md");
    expect(description).toContain("docs/adr/0018-call-quality-score-via-kpi-evaluator.md");
    expect(description).not.toContain("domain");
    expect(description).toContain("画面");
  });
});

describe("応答のスキーマ", () => {
  const schemas = doc.components.schemas;

  test("sessions の 200 は CallQualitySessionList", () => {
    const s = doc.paths["/headquarters/call-quality/sessions"].get.responses["200"];
    expect(s.content["application/json"].schema.$ref).toBe("#/components/schemas/CallQualitySessionList");
  });

  test("coaches の 200 は CoachCallQualityList", () => {
    const s = doc.paths["/headquarters/call-quality/coaches"].get.responses["200"];
    expect(s.content["application/json"].schema.$ref).toBe("#/components/schemas/CoachCallQualityList");
  });

  test("CallQualitySessionList の必須の項目と sessions の要素", () => {
    const s = schemas.CallQualitySessionList;
    expect([...s.required].sort()).toEqual(
      ["from", "to", "low_quality_threshold", "limit", "total_count", "low_quality_count", "sessions"].sort(),
    );
    expect(s.properties.sessions.type).toBe("array");
    expect(s.properties.sessions.items.$ref).toBe("#/components/schemas/CallQualitySession");
  });

  test("CoachCallQualityList の必須の項目と coaches の要素", () => {
    const s = schemas.CoachCallQualityList;
    expect([...s.required].sort()).toEqual(["coaches", "from", "low_quality_threshold", "to"]);
    expect(s.properties.coaches.type).toBe("array");
    expect(s.properties.coaches.items.$ref).toBe("#/components/schemas/CoachCallQuality");
  });

  test("CoachCallQuality の必須の項目と割合の範囲（0〜1）", () => {
    const s = schemas.CoachCallQuality;
    expect([...s.required].sort()).toEqual(
      [
        "coach_id",
        "coach_display_name",
        "session_count",
        "average_score",
        "low_quality_count",
        "low_quality_rate",
      ].sort(),
    );
    expect(s.properties.low_quality_rate).toMatchObject({ type: "number", minimum: 0, maximum: 1 });
  });

  test("CallQualitySession の必須の項目が契約の期待どおり", () => {
    expect([...schemas.CallQualitySession.required].sort()).toEqual(
      [
        "session_id",
        "booking_id",
        "started_at",
        "ended_at",
        "duration_sec",
        "coach_id",
        "coach_display_name",
        "student_display_name",
        "participant_count",
        "packet_loss_rate",
        "jitter_ms",
        "round_trip_ms",
        "disconnect_count",
        "score",
        "is_low_quality",
      ].sort(),
    );
  });

  test("CallQualitySession で null 可なのは 2 つの表示名だけ", () => {
    const props = schemas.CallQualitySession.properties;
    const nullable = Object.keys(props).filter((k) => {
      const t = props[k].type;
      return Array.isArray(t) && t.includes("null");
    });
    expect(nullable.sort()).toEqual(["coach_display_name", "student_display_name"]);
  });

  test("CallQualitySession の score は 0〜100 の整数、packet_loss_rate は百分率", () => {
    const props = schemas.CallQualitySession.properties;
    expect(props.score).toMatchObject({ type: "integer", minimum: 0, maximum: 100 });
    expect(props.packet_loss_rate).toMatchObject({ type: "number", minimum: 0, maximum: 100 });
    expect(props.is_low_quality.type).toBe("boolean");
  });
});
