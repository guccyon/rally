// 新しい部品 admin_schedule_preview_row（日ごとの確認の行）は、specs/design/components.yaml・
// specs/design/components/admin_schedule_preview_row.yaml・実装・catalog.tsx の見本の 3 か所をそろえる（K-0013）。
// チェックの部品（admin_checkbox）は足さない（外し方は文字のボタン「外す」「戻す」。設計書 t-633 §6）。
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, test } from "vitest";
import { parse } from "yaml";

import { CATALOG, NOT_IN_ADMIN_WEB } from "@/components/ui/catalog";

// テストは apps/admin-web で動く（npm test）
const root = resolve(process.cwd(), "../../specs/design");
const spec = parse(readFileSync(resolve(root, "components.yaml"), "utf8")) as { components: { id: string }[] };

describe("admin_schedule_preview_row", () => {
  test("components.yaml に部品があり、部品ごとの定義ファイルもある", () => {
    expect(spec.components.map((component) => component.id)).toContain("admin_schedule_preview_row");
    expect(existsSync(resolve(root, "components/admin_schedule_preview_row.yaml"))).toBe(true);
  });

  test("カタログに見本があり、「admin-web で使わない」にはしない", () => {
    expect(CATALOG.some((entry) => entry.component === "admin_schedule_preview_row")).toBe(true);
    expect(NOT_IN_ADMIN_WEB.some((item) => item.component === "admin_schedule_preview_row")).toBe(false);
  });

  test("チェックの部品は足さない", () => {
    expect(spec.components.map((component) => component.id)).not.toContain("admin_checkbox");
    expect(CATALOG.some((entry) => entry.component === "admin_checkbox")).toBe(false);
  });
});
