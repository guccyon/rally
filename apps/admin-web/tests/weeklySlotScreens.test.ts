// 画面の一覧（K-0022）: 画面を足したら screenshots/screens.ts・fixtures.ts も同じ PR で直す
// （直さないと CI の画面のキャプチャで「撮れなかった画面」になる）。
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, test } from "vitest";

const read = (name: string) => readFileSync(resolve(process.cwd(), "screenshots", name), "utf8");

describe("毎週のまとめ公開の画面のキャプチャ", () => {
  test("screens.ts に coach-slots-bulk があり、予約枠タブの URL（view=bulk）かタブの操作で開く", () => {
    const screens = read("screens.ts");
    expect(screens).toMatch(/id:\s*"coach-slots-bulk/);
    expect(screens).toMatch(/毎週まとめて公開する/);
  });

  test("fixtures.ts に 2 つの応答（確かめる・公開する）の見本がある（成功・一部失敗・0 件）", () => {
    const fixtures = read("fixtures.ts");
    expect(fixtures).toMatch(/slots\/weekly-preview/);
    expect(fixtures).toMatch(/slots\/weekly["'`]/);
    expect(fixtures).toMatch(/published_count:\s*0/);
    expect(fixtures).toMatch(/overlaps/);
  });
});
