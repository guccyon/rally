import type { Page } from "@playwright/test";

import type { Role } from "@/session/session";

import {
  COACH_REPLY_PHRASES_EMPTY,
  COACH_TIME_OFF_EMPTY,
  COACH_TIME_OFF_ONGOING,
  HQ_BOOKING_DETAIL_STATES,
  PREJOIN_STARTED_SESSION,
  PREJOIN_STARTS_AT,
} from "./fixtures";

// キャプチャする画面の一覧。画面を足したり、たどり方（押す文言）を変えたりしたらここを直す。
// id はファイル名と、前後の比較の突き合わせに使うので変えない（変えると「消えた画面」と「新しい画面」になる）。

export type Screen = {
  id: string;
  title: string;
  /** ログインしておくロール（なければログインしない） */
  role?: Role;
  path: string;
  /** 開く前の準備（ページの前に差し込むスクリプト等） */
  prepare?: (page: Page) => Promise<void>;
  /** 開いたあとにする操作（タブを押す等） */
  open?: (page: Page) => Promise<void>;
};

const coachTab = (name: string) => async (page: Page) => {
  await page.getByRole("tab", { name: new RegExp(`^${name}`) }).click();
};

// 予約枠の需給の期間を入れて「この条件で見る」で読み直し、読み直した結果の文言が出るまで待つ。
const slotSupplyPeriod = (from: string, to: string, shown: string) => async (page: Page) => {
  await page.getByRole("table").waitFor();
  await page.getByLabel("開始日").fill(from);
  await page.getByLabel("終了日").fill(to);
  await page.getByRole("button", { name: "この条件で見る" }).click();
  await page.getByText(shown).waitFor();
};

// 休みの予告の一覧の応答だけを差し替えて予約枠タブを開き、あとの操作をする。
const timeOffOpen = (list: unknown, then: (page: Page) => Promise<void>) => async (page: Page) => {
  await page.route("**/api/coaches/me/time-off-notices", async (route) => {
    if (route.request().method() !== "GET") return route.fallback();
    await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(list) });
  });
  await coachTab("予約枠")(page);
  await then(page);
};

// 毎週まとめて公開する画面（coach-slots-bulk*）。予約枠タブの入口「毎週まとめて公開する」から開き、条件を入れて進める。
// 最初の日 10/28（水）・10:00〜11:00・4 週（fixtures の応答と合わせる）。定員 6 を選ぶと、公開の応答だけが「全部重なっていて 0 件」になる（確かめたあとに別の枠が入った）。
const openBulk = async (page: Page) => {
  await coachTab("予約枠")(page);
  await page.getByRole("button", { name: "毎週まとめて公開する" }).click();
  await page.getByRole("heading", { name: "毎週まとめて公開する" }).waitFor();
};
const fillBulk = (capacity?: string) => async (page: Page) => {
  await openBulk(page);
  await page.getByLabel("曜日").selectOption({ label: "水" });
  await page.getByLabel("開始時刻").fill("10:00");
  await page.getByLabel("終了時刻").fill("11:00");
  await page.getByLabel("最初の日").fill("2026-10-28");
  if (capacity) await page.getByLabel("定員").selectOption({ label: capacity });
};
const checkBulk = (capacity?: string) => async (page: Page) => {
  await fillBulk(capacity)(page);
  await page.getByRole("button", { name: "内容を確かめる" }).click();
  await page.getByRole("heading", { name: "内容の確認" }).waitFor();
};
const confirmBulk = async (page: Page) => {
  await checkBulk()(page);
  await page.getByRole("button", { name: "10/28（水）を外す" }).waitFor();
  await page.getByRole("button", { name: "11/4（水）を外す" }).click();
  await page.getByRole("button", { name: /件を公開する$/ }).click();
  await page.getByRole("alertdialog").waitFor();
};
const publishBulk = (capacity?: string) => async (page: Page) => {
  await checkBulk(capacity)(page);
  if (!capacity) await page.getByRole("button", { name: "11/4（水）を外す" }).click();
  await page.getByRole("button", { name: /^(\d+ 件を)?公開する$/ }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: /件を公開する$/ }).click();
  await page.getByRole("heading", { name: "結果" }).waitFor();
};

// 予約の詳細を読み終わるまで待つ（「予約の詳細を読み込んでいます…」は撮る側の「読み込み中」の待ちに当たらない）。
const bookingDetailLoaded = async (page: Page) => {
  await page.getByText("状態が変わった記録").waitFor();
};

type FakeMedia = {
  /** 開けたら ok、断るなら DOMException の名前（NotAllowedError は許可を断った、NotFoundError は機器がない） */
  camera: "ok" | "NotAllowedError" | "NotFoundError";
  mic: "ok" | "NotAllowedError" | "NotFoundError";
  /** カメラ・マイク・スピーカーを 2 つずつにする（使う機器の欄を撮る） */
  many: boolean;
};

// 入室前チェック（coach-prejoin-check*）のカメラ・マイク。撮る端末に本物の機器はなく、映りは毎回同じにしたいので、
// getUserMedia・enumerateDevices を作り物に差し替える。カメラは止まった絵（人の形と背景）、マイクは無音。
const fakeMedia = (media: FakeMedia) => async (page: Page) => {
  await page.addInitScript((options: FakeMedia) => {
    const devices = navigator.mediaDevices;
    const list = (kind: MediaDeviceKind, labels: string[]) =>
      labels.map((label, i) => ({ deviceId: `${kind}-${i + 1}`, groupId: "g", kind, label, toJSON: () => ({}) }));
    devices.enumerateDevices = async () =>
      [
        ...(options.camera === "NotFoundError"
          ? []
          : list("videoinput", options.many ? ["内蔵カメラ", "外付けカメラ（USB）"] : ["内蔵カメラ"])),
        ...(options.mic === "NotFoundError"
          ? []
          : list("audioinput", options.many ? ["内蔵マイク", "ヘッドセットのマイク"] : ["内蔵マイク"])),
        ...list("audiooutput", options.many ? ["内蔵スピーカー", "ヘッドセット"] : ["内蔵スピーカー"]),
      ] as MediaDeviceInfo[];
    devices.getUserMedia = async (constraints) => {
      const outcome = constraints?.video ? options.camera : options.mic;
      if (outcome !== "ok") throw new DOMException("screenshot", outcome);
      if (!constraints?.video) return new AudioContext().createMediaStreamDestination().stream;
      const canvas = document.createElement("canvas");
      canvas.width = 1280;
      canvas.height = 720;
      const draw = () => {
        const g = canvas.getContext("2d")!;
        g.fillStyle = "#c9d3cf";
        g.fillRect(0, 0, 1280, 720);
        g.fillStyle = "#9fb0aa";
        g.fillRect(0, 0, 420, 720);
        g.fillStyle = "#56645f";
        g.beginPath();
        g.arc(640, 300, 120, 0, Math.PI * 2);
        g.fill();
        g.beginPath();
        g.ellipse(640, 720, 300, 240, 0, Math.PI, 0);
        g.fill();
      };
      draw();
      // 止まった絵でも映像の枠が届くよう、同じ絵を描き続ける
      window.setInterval(draw, 100);
      return canvas.captureStream(10);
    };
  }, media);
};

/** 通話への参加のタブを開き、開始 5 分前を過ぎた予約（12:03 開始）の入室前チェックを開く。 */
const openPrejoinCheck = async (page: Page) => {
  await coachTab("通話への参加")(page);
  await page.getByRole("button", { name: "入室前チェック" }).click();
  await page.getByRole("heading", { name: "入室前チェック" }).waitFor();
};

/** カメラの映りが出るまで待つ。 */
const waitForCamera = async (page: Page) => {
  await page.waitForFunction(() => (document.querySelector("video")?.readyState ?? 0) >= 2);
};

/** 開いたまま開始時刻になる（読み込み直さない）。 */
const reachStartTime = async (page: Page) => {
  await page.clock.setFixedTime(PREJOIN_STARTS_AT);
  await page.getByRole("button", { name: "入室する" }).and(page.locator(":enabled")).waitFor();
};

export const SCREENS: Screen[] = [
  { id: "login", title: "ログイン", path: "/" },
  { id: "not-found", title: "見つからないページ", path: "/coach/login" },
  // デザインシステムの部品のカタログ（本番のメニューには出さない）。部品が変わるとここに出る
  { id: "design-catalog", title: "デザインシステム: 部品のカタログ", path: "/design" },
  { id: "coach-tasks", title: "コーチ: 対応待ち", role: "coach", path: "/coach" },
  { id: "coach-slots", title: "コーチ: 予約枠", role: "coach", path: "/coach", open: coachTab("予約枠") },
  // 休みの予告の欄（coach-slots の既定の応答は「予告あり（これから）」。ここは空・お休み中・フォーム）
  {
    id: "coach-slots-time-off-upcoming",
    title: "コーチ: 予約枠（休みの予告あり・これから）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("予約枠")(page);
      await page.getByRole("button", { name: "期間を直す" }).waitFor();
    },
  },
  {
    id: "coach-slots-time-off-empty",
    title: "コーチ: 予約枠（休みの予告がまだ無い）",
    role: "coach",
    path: "/coach",
    open: timeOffOpen(COACH_TIME_OFF_EMPTY, async (page) => {
      await page.getByText(/^まだ休みの予告はありません/).waitFor();
    }),
  },
  {
    id: "coach-slots-time-off-ongoing",
    title: "コーチ: 予約枠（休みの予告・お休み中と、これからの予告）",
    role: "coach",
    path: "/coach",
    open: timeOffOpen(COACH_TIME_OFF_ONGOING, async (page) => {
      await page.getByText("お休み中", { exact: true }).waitFor();
    }),
  },
  {
    id: "coach-slots-time-off-edit-ongoing",
    title: "コーチ: 予約枠（休みの予告・お休み中の直し。始まりの日は押せない）",
    role: "coach",
    path: "/coach",
    open: timeOffOpen(COACH_TIME_OFF_ONGOING, async (page) => {
      await page.getByRole("button", { name: "期間を直す" }).first().click();
      await page.getByRole("heading", { name: "休みの予告を直す（お休み中）" }).waitFor();
    }),
  },
  {
    id: "coach-slots-time-off-new",
    title: "コーチ: 予約枠（休みの予告を残す・終わりが始まりより前の誤り）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("予約枠")(page);
      await page.getByRole("button", { name: "休みを予告する" }).click();
      await page.getByLabel("始まりの日").fill("2026-11-20");
      await page.getByLabel("終わりの日").fill("2026-11-19");
      await page.getByRole("button", { name: "予告を残す" }).click();
      await page.getByText("終わりの日は、始まりの日と同じかそれより後にしてください。").waitFor();
    },
  },
  {
    id: "coach-slots-period-empty",
    title: "コーチ: 予約枠（期間を指定して 0 件）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("予約枠")(page);
      await page.getByLabel("開始日").fill("2026-12-21");
      await page.getByLabel("終了日").fill("2026-12-27");
      await page.getByRole("button", { name: "この期間で見る" }).click();
      await page.getByText("に始まる枠はありません。").waitFor();
    },
  },
  {
    id: "coach-slots-publish-past",
    title: "コーチ: 予約枠（過去の開始で公開して 422）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("予約枠")(page);
      await page.getByLabel("開始").fill("2020-01-01T10:00");
      await page.getByLabel("終了").fill("2020-01-01T11:00");
      await page.getByRole("button", { name: "枠を公開" }).click();
      await page.getByRole("alert").filter({ hasText: "開始の日時が過去" }).waitFor();
    },
  },
  {
    id: "coach-slots-bulk",
    title: "コーチ: 予約枠（毎週まとめて公開する・条件）",
    role: "coach",
    path: "/coach",
    open: openBulk,
  },
  {
    id: "coach-slots-bulk-check",
    title: "コーチ: 予約枠（毎週まとめて公開する・内容の確認）",
    role: "coach",
    path: "/coach",
    open: checkBulk(),
  },
  {
    id: "coach-slots-bulk-confirm",
    title: "コーチ: 予約枠（毎週まとめて公開する・確認のダイアログ）",
    role: "coach",
    path: "/coach",
    open: confirmBulk,
  },
  {
    id: "coach-slots-bulk-result",
    title: "コーチ: 予約枠（毎週まとめて公開する・結果は一部失敗）",
    role: "coach",
    path: "/coach",
    open: publishBulk(),
  },
  {
    id: "coach-slots-bulk-zero",
    title: "コーチ: 予約枠（毎週まとめて公開する・公開できたスロットが 0 件）",
    role: "coach",
    path: "/coach",
    open: publishBulk("6 人"),
  },
  {
    id: "coach-lesson-menus",
    title: "コーチ: レッスンメニュー",
    role: "coach",
    path: "/coach",
    open: coachTab("レッスンメニュー"),
  },
  { id: "coach-videos", title: "コーチ: 動画の添削", role: "coach", path: "/coach", open: coachTab("動画の添削") },
  {
    id: "coach-chat",
    title: "コーチ: チャット",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("チャット")(page);
      await page.getByRole("button", { name: /山田 花子/ }).first().click();
    },
  },
  {
    id: "coach-chat-phrase-picker",
    title: "コーチ: チャットで定型文の欄を開いた形",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("チャット")(page);
      await page.getByRole("button", { name: /山田 花子/ }).first().click();
      await page.getByRole("button", { name: "定型文", exact: true }).click();
      await page.getByRole("button", { name: /^定型文「.+」を入れる$/ }).first().waitFor();
    },
  },
  { id: "coach-live", title: "コーチ: 通話への参加", role: "coach", path: "/coach", open: coachTab("通話への参加") },
  {
    id: "coach-live-phone",
    title: "コーチ: 通話への参加（phone 幅 390px。「やりたいこと」の段は見えている幅で折り返す）",
    role: "coach",
    path: "/coach",
    prepare: async (page) => {
      await page.setViewportSize({ width: 390, height: 844 });
    },
    open: async (page) => {
      await coachTab("通話への参加")(page);
      await page.getByText("やりたいこと:").first().waitFor({ state: "visible" });
    },
  },
  {
    id: "coach-live-goal-expanded",
    title: "コーチ: 通話への参加（「やりたいこと」を「全文を読む」で広げた）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("通話への参加")(page);
      await page.getByRole("button", { name: "全文を読む" }).first().click();
      await page.getByRole("button", { name: "たたむ" }).first().waitFor({ state: "visible" });
    },
  },
  {
    id: "coach-live-practice",
    title: "コーチ: 通話への参加（「終わった予約」を開いた。終わった行の「次までの練習」と、次の回の行の前回の練習）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("通話への参加")(page);
      await page.getByText(/^終わった予約（/).click();
      await page.getByRole("button", { name: "練習を直す" }).waitFor({ state: "visible" });
    },
  },
  {
    id: "coach-live-practice-form-phone",
    title: "コーチ: 通話への参加（phone 幅 390px。表を横に動かして「次までの練習」の入力を開いた。入力は左に留まる）",
    role: "coach",
    path: "/coach",
    prepare: async (page) => {
      await page.setViewportSize({ width: 390, height: 844 });
    },
    open: async (page) => {
      await coachTab("通話への参加")(page);
      await page.getByText(/^終わった予約（/).click();
      const table = page.getByRole("table", { name: "終わった予約" });
      await table.waitFor({ state: "visible" });
      // 表の包み（overflow-x-auto）を右へ動かす
      await table.evaluate((el) => {
        el.parentElement!.scrollLeft = el.parentElement!.scrollWidth;
      });
      await page.getByRole("button", { name: "練習を直す" }).click();
      await page.getByRole("textbox", { name: /^次までの練習（/ }).waitFor({ state: "visible" });
    },
  },
  {
    id: "coach-live-late-notice",
    title: "コーチ: 通話への参加（生徒が遅れを知らせた予約。予約の行の直下に「遅れの知らせ」の 1 行）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("通話への参加")(page);
      await page.getByRole("row", { name: "遅れの知らせ" }).waitFor({ state: "visible" });
    },
  },
  {
    id: "coach-live-late-notice-phone",
    title: "コーチ: 通話への参加（phone 幅 390px。表を横に動かしても「遅れの知らせ」の行は左に留まり、折り返す）",
    role: "coach",
    path: "/coach",
    prepare: async (page) => {
      await page.setViewportSize({ width: 390, height: 844 });
    },
    open: async (page) => {
      await coachTab("通話への参加")(page);
      const row = page.getByRole("row", { name: "遅れの知らせ" });
      await row.waitFor({ state: "visible" });
      await page.getByRole("table", { name: "これからの予約" }).evaluate((el) => {
        el.parentElement!.scrollLeft = el.parentElement!.scrollWidth;
      });
    },
  },
  {
    id: "coach-prejoin-check",
    title: "コーチ: 入室前チェック（チェック中・開始前。機器が 2 つずつ）",
    role: "coach",
    path: "/coach",
    prepare: fakeMedia({ camera: "ok", mic: "ok", many: true }),
    open: async (page) => {
      await openPrejoinCheck(page);
      await waitForCamera(page);
      await page.getByRole("combobox", { name: "カメラ" }).waitFor();
    },
  },
  {
    id: "coach-prejoin-check-ready",
    title: "コーチ: 入室前チェック（開いたまま開始時刻になった）",
    role: "coach",
    path: "/coach",
    prepare: fakeMedia({ camera: "ok", mic: "ok", many: false }),
    open: async (page) => {
      await openPrejoinCheck(page);
      await waitForCamera(page);
      await reachStartTime(page);
    },
  },
  {
    id: "coach-prejoin-check-failed",
    title: "コーチ: 入室前チェック（入室で 409 slot_not_started）",
    role: "coach",
    path: "/coach",
    prepare: fakeMedia({ camera: "ok", mic: "ok", many: false }),
    open: async (page) => {
      await openPrejoinCheck(page);
      await waitForCamera(page);
      await reachStartTime(page);
      await page.getByRole("button", { name: "入室する" }).click();
      await page.getByRole("alert").filter({ hasText: "開始時刻になっていない" }).waitFor();
    },
  },
  {
    id: "coach-prejoin-check-denied",
    title: "コーチ: 入室前チェック（カメラとマイクの許可を断った）",
    role: "coach",
    path: "/coach",
    prepare: fakeMedia({ camera: "NotAllowedError", mic: "NotAllowedError", many: false }),
    open: async (page) => {
      await openPrejoinCheck(page);
      await page.getByText("カメラとマイクが使えません。").waitFor();
    },
  },
  {
    id: "coach-prejoin-check-insecure",
    title: "コーチ: 入室前チェック（安全でない接続 http で開いた）",
    role: "coach",
    path: "/coach",
    prepare: async (page) => {
      // http の入口と同じに、安全でない接続では navigator.mediaDevices がない
      await page.addInitScript(() => {
        Object.defineProperty(navigator, "mediaDevices", { value: undefined, configurable: true });
        Object.defineProperty(window, "isSecureContext", { value: false, configurable: true });
      });
    },
    open: async (page) => {
      await openPrejoinCheck(page);
      await page.getByText("安全な接続（https）ではないため、カメラとマイクを使えません。").waitFor();
    },
  },
  {
    id: "coach-prejoin-check-nodevice",
    title: "コーチ: 入室前チェック（カメラがない）",
    role: "coach",
    path: "/coach",
    prepare: fakeMedia({ camera: "NotFoundError", mic: "ok", many: false }),
    open: async (page) => {
      await openPrejoinCheck(page);
      await page.getByText("この PC にカメラが見つかりません。").waitFor();
    },
  },
  {
    id: "coach-live-in-call",
    title: "コーチ: 通話への参加（入室して通話中）",
    role: "coach",
    path: "/coach",
    prepare: async (page) => {
      await fakeMedia({ camera: "ok", mic: "ok", many: false })(page);
      // 「入室する」は既定の応答（fixtures.ts）では 409 slot_not_started。この画面だけ入室できたことにする（後から足した route が先に効く）
      await page.route("**/api/live-lesson-sessions", async (route) => {
        if (route.request().method() !== "POST") return route.fallback();
        await route.fulfill({ status: 201, contentType: "application/json", body: JSON.stringify(PREJOIN_STARTED_SESSION) });
      });
    },
    open: async (page) => {
      await openPrejoinCheck(page);
      await waitForCamera(page);
      await reachStartTime(page);
      await page.getByRole("button", { name: "入室する" }).click();
      await page.getByRole("heading", { name: "ビデオ通話中" }).waitFor();
    },
  },
  { id: "coach-student-notes", title: "コーチ: 生徒のメモ（一覧）", role: "coach", path: "/coach",
    open: async (page) => {
      await coachTab("生徒のメモ")(page);
      await page.getByText(/^\d+ 人$/).first().waitFor({ state: "visible" });
    },
  },
  {
    id: "coach-student-note",
    title: "コーチ: 生徒のメモ（1 人分を開く）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("生徒のメモ")(page);
      await page.getByRole("button", { name: /山田 花子/ }).click();
      await page.getByRole("textbox", { name: "メモ" }).waitFor();
      await page.getByText("メモの更新").first().waitFor({ state: "visible" });
    },
  },
  {
    id: "coach-phrases",
    title: "コーチ: 定型文（一覧）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("定型文")(page);
      await page.getByRole("button", { name: /お礼/ }).waitFor();
    },
  },
  {
    id: "coach-phrases-empty",
    title: "コーチ: 定型文（空）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await page.route("**/api/coaches/me/reply-phrases", async (route) => {
        if (route.request().method() !== "GET") return route.fallback();
        await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(COACH_REPLY_PHRASES_EMPTY) });
      });
      await coachTab("定型文")(page);
      await page.getByText(/^まだ定型文はありません/).waitFor();
    },
  },
  {
    id: "coach-phrase-add",
    title: "コーチ: 定型文を追加する",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("定型文")(page);
      await page.getByRole("button", { name: "追加する" }).click();
      await page.getByRole("textbox", { name: "題" }).waitFor();
    },
  },
  {
    id: "coach-phrase-edit",
    title: "コーチ: 定型文を直す",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("定型文")(page);
      await page.getByRole("button", { name: /持ち物/ }).click();
      await page.getByRole("textbox", { name: "本文" }).waitFor();
    },
  },
  { id: "coach-reviews", title: "コーチ: 自分の評価", role: "coach", path: "/coach", open: coachTab("自分の評価") },
  {
    id: "coach-review-reply-phrase-picker",
    title: "コーチ: 自分の評価の返信で定型文の欄を開いた形",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("自分の評価")(page);
      await page.getByRole("button", { name: "返信する" }).first().click();
      await page.getByRole("button", { name: "定型文", exact: true }).click();
      await page.getByRole("button", { name: /^定型文「.+」を入れる$/ }).first().waitFor();
    },
  },
  {
    id: "coach-reviews-unreplied",
    title: "コーチ: 自分の評価（返信していない評価に絞る）",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await coachTab("自分の評価")(page);
      await page.getByRole("combobox", { name: "表示する評価" }).selectOption({ label: "返信していない評価" });
    },
  },
  { id: "coach-profile", title: "コーチ: 自己紹介", role: "coach", path: "/coach", open: coachTab("自己紹介") },
  {
    id: "coach-notifications",
    title: "コーチ: お知らせ",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await page.getByRole("button", { name: /^お知らせ/ }).click();
    },
  },
  {
    id: "coach-notification-reminder",
    title: "コーチ: お知らせのリマインドから予約を開く",
    role: "coach",
    path: "/coach",
    open: async (page) => {
      await page.getByRole("button", { name: /^お知らせ/ }).click();
      await page.getByRole("button", { name: /レッスンの開始 1 時間前です/ }).click();
      await page.getByRole("table", { name: "これからの予約" }).waitFor();
    },
  },
  { id: "hq-home", title: "本部: ホーム", role: "headquarters", path: "/headquarters" },
  { id: "hq-slot-supply", title: "本部: 予約枠の需給", role: "headquarters", path: "/headquarters/slot-supply" },
  {
    id: "hq-slot-supply-period",
    title: "本部: 予約枠の需給（期間を指定）",
    role: "headquarters",
    path: "/headquarters/slot-supply",
    open: slotSupplyPeriod("2026-11-02", "2026-11-08", "2026年11月2日"),
  },
  {
    id: "hq-slot-supply-coach",
    title: "本部: 予約枠の需給（期間とコーチを指定）",
    role: "headquarters",
    path: "/headquarters/slot-supply",
    open: async (page) => {
      await page.getByRole("table").waitFor();
      await page.getByLabel("開始日").fill("2026-11-02");
      await page.getByLabel("終了日").fill("2026-11-08");
      // 選択肢（コーチの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "コーチ" }).selectOption({ label: "鈴木 コーチ" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByRole("heading", { name: "鈴木 コーチ の予約枠の需給" }).waitFor();
    },
  },
  {
    id: "hq-slot-supply-sport",
    title: "本部: 予約枠の需給（期間とスポーツを指定）",
    role: "headquarters",
    path: "/headquarters/slot-supply",
    open: async (page) => {
      await page.getByRole("table").waitFor();
      await page.getByLabel("開始日").fill("2026-11-02");
      await page.getByLabel("終了日").fill("2026-11-08");
      await page.getByRole("combobox", { name: "スポーツ" }).selectOption({ label: "ゴルフ" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByRole("heading", { name: "ゴルフを提供するコーチの予約枠の需給" }).waitFor();
    },
  },
  {
    id: "hq-slot-supply-lesson-menu",
    title: "本部: 予約枠の需給（期間とレッスンメニューを指定）",
    role: "headquarters",
    path: "/headquarters/slot-supply",
    open: async (page) => {
      await page.getByRole("table").waitFor();
      await page.getByLabel("開始日").fill("2026-11-02");
      await page.getByLabel("終了日").fill("2026-11-08");
      // 選択肢（レッスンメニューの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "レッスンメニュー" }).selectOption({ label: "フォアハンドの基礎（鈴木 コーチ）" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/^レッスンメニューで絞っています: フォアハンドの基礎$/).waitFor();
      await page.getByRole("table").waitFor();
    },
  },
  {
    id: "hq-slot-supply-empty",
    title: "本部: 予約枠の需給（期間を指定して 0 件）",
    role: "headquarters",
    path: "/headquarters/slot-supply",
    open: slotSupplyPeriod("2026-12-21", "2026-12-27", "予約枠はなく"),
  },
  {
    id: "hq-coach-reviews",
    title: "本部: コーチの評価",
    role: "headquarters",
    path: "/headquarters/coach-review-summary",
  },
  {
    id: "hq-coach-reviews-selected",
    title: "本部: コーチの評価（低い評価から移ったとき）",
    role: "headquarters",
    path: "/headquarters/coach-review-summary?coach_id=22222222-2222-4222-8222-222222222222",
  },
  {
    // 点数で絞った状態（URL のクエリ max_rating に残した点で開く）。
    id: "hq-coach-reviews-max-rating",
    title: "本部: コーチの評価（点数で絞る）",
    role: "headquarters",
    path: "/headquarters/coach-review-summary?coach_id=22222222-2222-4222-8222-222222222222&max_rating=4",
    open: async (page) => {
      await page.getByText("受けた評価（4 点以下・新しい順）").waitFor();
    },
  },
  {
    id: "hq-coach-reviews-max-rating-empty",
    title: "本部: コーチの評価（点数で絞って 0 件）",
    role: "headquarters",
    path: "/headquarters/coach-review-summary?coach_id=22222222-2222-4222-8222-222222222222&max_rating=3",
    open: async (page) => {
      await page.getByText("3 点以下の評価はありません").waitFor();
    },
  },
  {
    // 期間で絞った状態（URL のクエリ from・to に残した期間で開く）。件数と平均は絞らない。
    id: "hq-coach-reviews-period",
    title: "本部: コーチの評価（期間で絞る）",
    role: "headquarters",
    path: "/headquarters/coach-review-summary?coach_id=22222222-2222-4222-8222-222222222222&from=2026-10-26&to=2026-11-01",
    open: async (page) => {
      await page.getByText("受けた評価（2026年10月26日（月） 〜 2026年11月1日（日）・新しい順）").waitFor();
    },
  },
  { id: "hq-low-reviews", title: "本部: 低い評価", role: "headquarters", path: "/headquarters/low-reviews" },
  {
    // 期間を入れて「この期間で見る」で読み直した状態。
    id: "hq-low-reviews-period",
    title: "本部: 低い評価（期間で絞る）",
    role: "headquarters",
    path: "/headquarters/low-reviews",
    open: async (page) => {
      await page.getByText(/点以下の評価です。$/).waitFor();
      await page.getByLabel("開始日").fill("2026-10-26");
      await page.getByLabel("終了日").fill("2026-11-01");
      await page.getByRole("button", { name: "この期間で見る" }).click();
      await page.getByText("2026年10月26日（月） 〜 2026年11月1日（日） に送られたものです。", { exact: false }).waitFor();
    },
  },
  {
    // コーチを選んで読み直した状態。
    id: "hq-low-reviews-coach",
    title: "本部: 低い評価（コーチで絞る）",
    role: "headquarters",
    path: "/headquarters/low-reviews",
    open: async (page) => {
      await page.getByRole("list", { name: "低い評価の一覧" }).waitFor();
      // 選択肢（コーチの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "コーチ" }).selectOption({ label: "高橋 コーチ" });
      await page.getByText("説明が早口で、何を直せばいいのか分かりにくかったです。").waitFor();
      await page.getByText("通話が途中で何度も切れて、ほとんど教えてもらえませんでした。").waitFor({ state: "detached" });
    },
  },
  {
    // レッスンメニューを選んで読み直した状態（一覧の上に絞っているメニューの名前を出す）。
    id: "hq-low-reviews-lesson-menu",
    title: "本部: 低い評価（レッスンメニューで絞る）",
    role: "headquarters",
    path: "/headquarters/low-reviews",
    open: async (page) => {
      await page.getByRole("list", { name: "低い評価の一覧" }).waitFor();
      // 選択肢（レッスンメニューの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "レッスンメニュー" }).selectOption({ label: "フォアハンドの基礎（鈴木 コーチ）" });
      await page.getByText(/^レッスンメニューで絞っています: フォアハンドの基礎$/).waitFor();
      await page.getByText("説明が早口で、何を直せばいいのか分かりにくかったです。").waitFor({ state: "detached" });
    },
  },
  {
    // スポーツで絞って 0 件の状態（選んだ条件を含めた空の表示）。
    id: "hq-low-reviews-sport-empty",
    title: "本部: 低い評価（スポーツで絞って 0 件）",
    role: "headquarters",
    path: "/headquarters/low-reviews",
    open: async (page) => {
      await page.getByRole("list", { name: "低い評価の一覧" }).waitFor();
      await page.getByRole("combobox", { name: "スポーツ" }).selectOption({ label: "ゴルフ" });
      await page.getByText("条件に合う低い評価はありません").waitFor();
    },
  },
  {
    id: "hq-low-reviews-handling-confirm",
    title: "本部: 低い評価（対応済みにする前の確認）",
    role: "headquarters",
    path: "/headquarters/low-reviews",
    open: async (page) => {
      await page.getByRole("button", { name: /を対応済みにする$/ }).first().click();
      await page.getByRole("button", { name: "対応済みを確定" }).waitFor();
    },
  },
  { id: "hq-coaches", title: "本部: コーチの受付", role: "headquarters", path: "/headquarters/coaches" },
  {
    // 「コーチを登録する」を押してフォームを開いた状態（欄は空）。
    id: "hq-coach-register",
    title: "本部: コーチの登録（フォームを開いた状態）",
    role: "headquarters",
    path: "/headquarters/coaches",
    open: async (page) => {
      await page.getByRole("button", { name: "コーチを登録する" }).click();
      await page.getByRole("button", { name: "登録する" }).waitFor();
    },
  },
  {
    // 入れて「登録する」を押したが、メールアドレスがすでにあり 409 で断られた状態（応答は fixtures.ts の POST /coaches）。
    id: "hq-coach-register-conflict",
    title: "本部: コーチの登録（メールアドレスの重複で 409）",
    role: "headquarters",
    path: "/headquarters/coaches",
    open: async (page) => {
      await page.getByRole("button", { name: "コーチを登録する" }).click();
      await page.getByLabel(/メールアドレス/).fill("suzuki@example.com");
      await page.getByLabel(/表示名（必須）/).fill("鈴木 コーチ");
      await page.getByRole("checkbox", { name: "テニス" }).check();
      await page.getByRole("button", { name: "登録する" }).click();
      await page.getByRole("alert").waitFor();
    },
  },
  {
    // 表示名で探した状態（URL のクエリ q に残した検索語で開く）。
    id: "hq-coaches-search",
    title: "本部: コーチの受付（表示名で探す）",
    role: "headquarters",
    path: "/headquarters/coaches?q=%E9%88%B4%E6%9C%A8",
    open: async (page) => {
      await page.getByRole("table", { name: "コーチの一覧" }).waitFor();
    },
  },
  {
    // 直近 30 日にレッスンのないコーチだけに絞った状態（URL のクエリ inactive=true で開く。該当がなければ空の表示）。
    id: "hq-coaches-inactive",
    title: "本部: コーチの受付（直近 30 日にレッスンのないコーチだけ）",
    role: "headquarters",
    path: "/headquarters/coaches?inactive=true",
    open: async (page) => {
      await page
        .getByRole("table", { name: "コーチの一覧" })
        .or(page.getByText("直近 30 日にレッスンのないコーチはいません"))
        .waitFor();
    },
  },
  {
    // 未対応の低い評価のあるコーチだけに絞った状態（URL のクエリ has_unhandled_low_rated=true で開く。該当がなければ空の表示）。
    id: "hq-coaches-unhandled-low-rated",
    title: "本部: コーチの受付（未対応の低い評価のあるコーチだけ）",
    role: "headquarters",
    path: "/headquarters/coaches?has_unhandled_low_rated=true",
    open: async (page) => {
      await page
        .getByRole("table", { name: "コーチの一覧" })
        .or(page.getByText("未対応の低い評価のあるコーチはいません"))
        .waitFor();
    },
  },
  {
    // 返事のないメッセージのあるコーチだけに絞った状態（URL のクエリ has_unanswered=true で開く。該当がなければ空の表示）。
    id: "hq-coaches-unanswered",
    title: "本部: コーチの受付（返事のないメッセージのあるコーチだけ）",
    role: "headquarters",
    path: "/headquarters/coaches?has_unanswered=true",
    open: async (page) => {
      await page
        .getByRole("table", { name: "コーチの一覧" })
        .or(page.getByText("返事のないメッセージのあるコーチはいません"))
        .waitFor();
    },
  },
  {
    // 返却の遅れている動画のあるコーチだけに絞った状態（URL のクエリ has_overdue_video=true で開く。該当がなければ空の表示）。
    id: "hq-coaches-overdue-video",
    title: "本部: コーチの受付（返却の遅れている動画のあるコーチだけ）",
    role: "headquarters",
    path: "/headquarters/coaches?has_overdue_video=true",
    open: async (page) => {
      await page
        .getByRole("table", { name: "コーチの一覧" })
        .or(page.getByText("返却の遅れている動画のあるコーチはいません"))
        .waitFor();
    },
  },
  {
    id: "hq-coach-suspend",
    title: "本部: コーチの受付の停止の確認",
    role: "headquarters",
    path: "/headquarters/coaches",
    open: async (page) => {
      await page.getByRole("button", { name: "受付を止める" }).click();
      await page.getByLabel("理由（任意）").waitFor();
    },
  },
  {
    id: "hq-coach-overview",
    title: "本部: コーチの様子",
    role: "headquarters",
    path: "/headquarters/coaches",
    open: async (page) => {
      await page.getByRole("link", { name: "鈴木 コーチ" }).click();
      await page.getByRole("heading", { name: "鈴木 コーチ" }).waitFor();
      await page.getByRole("table", { name: "受付の記録" }).waitFor();
    },
  },
  {
    id: "hq-coach-leave",
    title: "本部: コーチのお休み（期間がまだ空）",
    role: "headquarters",
    path: "/headquarters/coach-overview?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page
        .getByRole("navigation", { name: "このコーチで開く画面" })
        .getByRole("link", { name: "お休み", exact: true })
        .click();
      await page.getByRole("heading", { name: "コーチのお休み" }).waitFor();
      await page.getByRole("definition").filter({ hasText: "鈴木 コーチ" }).waitFor();
    },
  },
  {
    id: "hq-coach-leave-preview",
    title: "本部: コーチのお休み（期間の予約と枠）",
    role: "headquarters",
    path: "/headquarters/coaches/leave?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page.getByRole("definition").filter({ hasText: "鈴木 コーチ" }).waitFor();
      await page.getByLabel("始まりの日").fill("2026-10-28");
      await page.getByLabel("終わりの日").fill("2026-11-03");
      await page.getByRole("button", { name: "期間の予約と枠を確かめる" }).click();
      await page.getByRole("list", { name: "期間の予約の一覧" }).waitFor();
    },
  },
  {
    id: "hq-coach-leave-confirm",
    title: "本部: コーチのお休みの確認",
    role: "headquarters",
    path: "/headquarters/coaches/leave?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page.getByRole("definition").filter({ hasText: "鈴木 コーチ" }).waitFor();
      await page.getByLabel("始まりの日").fill("2026-10-28");
      await page.getByLabel("終わりの日").fill("2026-11-03");
      await page.getByRole("button", { name: "期間の予約と枠を確かめる" }).click();
      await page.getByRole("list", { name: "期間の予約の一覧" }).waitFor();
      await page.getByRole("button", { name: "お休みにする" }).click();
      await page.getByRole("alertdialog").waitFor();
    },
  },
  {
    id: "hq-coach-leave-done",
    title: "本部: コーチをお休みにした結果",
    role: "headquarters",
    path: "/headquarters/coaches/leave?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page.getByRole("definition").filter({ hasText: "鈴木 コーチ" }).waitFor();
      await page.getByLabel("始まりの日").fill("2026-10-28");
      await page.getByLabel("終わりの日").fill("2026-11-03");
      await page.getByRole("button", { name: "期間の予約と枠を確かめる" }).click();
      await page.getByRole("list", { name: "期間の予約の一覧" }).waitFor();
      await page.getByRole("button", { name: "お休みにする" }).click();
      await page.getByRole("button", { name: "キャンセルしてお休みにする" }).click();
      await page.getByRole("button", { name: "キャンセルされた予約を見る" }).waitFor();
    },
  },
  { id: "hq-lesson-menus", title: "本部: レッスンメニュー", role: "headquarters", path: "/headquarters/lesson-menus" },
  {
    id: "hq-lesson-menus-search",
    title: "本部: レッスンメニューを名前で探す",
    role: "headquarters",
    path: "/headquarters/lesson-menus?q=%E3%82%B9%E3%82%A4%E3%83%B3%E3%82%B0",
    open: async (page) => {
      await page.getByRole("row", { name: /スイングの見直し/ }).waitFor();
    },
  },
  {
    // 「直近 30 日に予約のないメニューだけ」を入れた状態（URL には残さないので、開いてから切り替える）。
    id: "hq-lesson-menus-unbooked",
    title: "本部: レッスンメニュー（直近 30 日に予約のないメニューだけ）",
    role: "headquarters",
    path: "/headquarters/lesson-menus",
    open: async (page) => {
      await page.getByRole("table", { name: "レッスンメニューの一覧" }).waitFor();
      await page.getByLabel("直近 30 日に予約のないメニューだけ").check();
      await page.getByRole("row", { name: /パターの距離感/ }).waitFor();
      await page.getByRole("row", { name: /フォアハンドの基礎/ }).waitFor({ state: "detached" });
    },
  },
  {
    // レッスンの種類で非同期だけに絞った状態（URL には残さないので、開いてから選ぶ）。
    id: "hq-lesson-menus-lesson-type",
    title: "本部: レッスンメニュー（レッスンの種類で絞る）",
    role: "headquarters",
    path: "/headquarters/lesson-menus",
    open: async (page) => {
      await page.getByRole("table", { name: "レッスンメニューの一覧" }).waitFor();
      await page.getByRole("combobox", { name: "レッスンの種類" }).selectOption({ label: "非同期（動画の添削）" });
      await page.getByRole("row", { name: /サーブの添削/ }).waitFor();
      await page.getByRole("row", { name: /フォアハンドの基礎/ }).waitFor({ state: "detached" });
    },
  },
  {
    id: "hq-lesson-menus-by-coach",
    title: "本部: コーチ 1 人のレッスンメニュー",
    role: "headquarters",
    path: "/headquarters/coach-overview?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page.getByRole("link", { name: "このコーチのレッスンメニューを見る" }).click();
      await page.getByRole("table", { name: "レッスンメニューの一覧" }).waitFor();
    },
  },
  {
    id: "hq-lesson-menu-unpublish",
    title: "本部: レッスンメニューの非公開の確認",
    role: "headquarters",
    path: "/headquarters/lesson-menus",
    open: async (page) => {
      await page.getByRole("button", { name: "「スイングの見直し」を非公開にする" }).click();
    },
  },
  {
    id: "hq-lesson-menu-history",
    title: "本部: レッスンメニューの公開の記録",
    role: "headquarters",
    path: "/headquarters/lesson-menus",
    open: async (page) => {
      await page.getByRole("link", { name: "「パターの距離感」の公開の記録を見る" }).click();
      await page.getByRole("heading", { name: "パターの距離感" }).waitFor();
      await page.getByRole("table", { name: "公開の記録" }).waitFor();
    },
  },
  {
    id: "hq-lesson-menu-history-no-name",
    title: "本部: レッスンメニューの公開の記録（名前を引けないとき）",
    role: "headquarters",
    // レッスンメニューの一覧（fixtures の /lesson-menus）にない ID。記録の応答は ID を問わず同じものが返る。
    path: "/headquarters/lesson-menus/history?lesson_menu_id=aaaa0099-0000-4000-8000-000000000000",
    open: async (page) => {
      await page.getByRole("heading", { name: "（名前を表示できません）" }).waitFor();
      await page.getByRole("table", { name: "公開の記録" }).waitFor();
    },
  },
  { id: "hq-students", title: "本部: 生徒", role: "headquarters", path: "/headquarters/students" },
  {
    id: "hq-students-by-coach",
    title: "本部: 生徒（コーチで絞る）",
    role: "headquarters",
    path: "/headquarters/students?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page.getByRole("combobox", { name: "コーチ" }).and(page.locator(":enabled")).waitFor();
      await page.getByRole("table", { name: "生徒の一覧" }).waitFor();
    },
  },
  {
    id: "hq-students-by-coach-empty",
    title: "本部: 生徒（コーチで絞って 0 件）",
    role: "headquarters",
    path: "/headquarters/students",
    open: async (page) => {
      // 選択肢（コーチの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "コーチ" }).selectOption({ label: "高橋 コーチ" });
      await page.getByText("条件に合う生徒はいません").waitFor();
    },
  },
  {
    // 返事を待っているメッセージのある生徒だけに絞った状態（切り替えを入れる。該当がなければ空の表示）。
    id: "hq-students-has-unanswered",
    title: "本部: 生徒（返事を待っているメッセージのある生徒だけ）",
    role: "headquarters",
    path: "/headquarters/students",
    open: async (page) => {
      await page.getByRole("table", { name: "生徒の一覧" }).or(page.getByText("まだ生徒はいません")).waitFor();
      await page.getByRole("checkbox", { name: "返事を待っているメッセージのある生徒だけ" }).check();
      await page
        .getByRole("table", { name: "生徒の一覧" })
        .or(page.getByText("返事を待っているメッセージのある生徒はいません"))
        .waitFor();
    },
  },
  {
    // 返却待ちの動画のある生徒だけに絞った状態（切り替えを入れる。該当がなければ空の表示）。
    id: "hq-students-has-pending-video",
    title: "本部: 生徒（返却待ちの動画のある生徒だけ）",
    role: "headquarters",
    path: "/headquarters/students",
    open: async (page) => {
      await page.getByRole("table", { name: "生徒の一覧" }).or(page.getByText("まだ生徒はいません")).waitFor();
      await page.getByRole("checkbox", { name: "返却待ちの動画のある生徒だけ" }).check();
      await page
        .getByRole("table", { name: "生徒の一覧" })
        .or(page.getByText("返却待ちの動画のある生徒はいません"))
        .waitFor();
    },
  },
  {
    // 未対応の低い評価をつけた生徒だけに絞った状態（切り替えを入れる。該当がなければ空の表示）。
    id: "hq-students-has-unhandled-low-rated",
    title: "本部: 生徒（未対応の低い評価をつけた生徒だけ）",
    role: "headquarters",
    path: "/headquarters/students",
    open: async (page) => {
      await page.getByRole("table", { name: "生徒の一覧" }).or(page.getByText("まだ生徒はいません")).waitFor();
      await page.getByRole("checkbox", { name: "未対応の低い評価をつけた生徒だけ" }).check();
      await page
        .getByRole("table", { name: "生徒の一覧" })
        .or(page.getByText("未対応の低い評価をつけた生徒はいません"))
        .waitFor();
    },
  },
  {
    id: "hq-students-invalid-coach",
    title: "本部: 生徒（コーチの指定が正しくない 422）",
    role: "headquarters",
    path: "/headquarters/students?coach_id=not-a-uuid",
    open: async (page) => {
      await page.getByRole("alert").filter({ hasText: "コーチは一覧から選び直してください。" }).waitFor();
    },
  },
  {
    id: "hq-student-activity",
    title: "本部: 生徒の利用の様子",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
  },
  {
    id: "hq-student-announcements-unread",
    title: "本部: 生徒の受け取ったお知らせ（未読だけ）",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("checkbox", { name: "未読だけ" }).check();
      await page.getByText(/^未読のものだけを、送った新しい順に/).waitFor();
      await page.getByRole("table", { name: "受け取ったお知らせ" }).waitFor();
    },
  },
  { id: "hq-bookings", title: "本部: 予約", role: "headquarters", path: "/headquarters/bookings" },
  {
    id: "hq-bookings-by-coach",
    title: "本部: コーチ 1 人の予約",
    role: "headquarters",
    path: "/headquarters/coach-overview?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page
        .getByRole("navigation", { name: "このコーチで開く画面" })
        .getByRole("link", { name: "予約", exact: true })
        .click();
      await page.getByText(/^このコーチの枠への予約を/).waitFor();
      await page.getByText(/・\d+ 件$/).waitFor();
    },
  },
  {
    id: "hq-bookings-by-student",
    title: "本部: 生徒 1 人の予約",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("link", { name: "この生徒の予約を見る" }).click();
      await page.getByText(/^この生徒の予約を/).waitFor();
      await page.getByText(/^生徒で絞っています: 山田 花子$/).waitFor();
      await page.getByText(/・\d+ 件$/).waitFor();
    },
  },
  {
    id: "hq-bookings-by-lesson-menu",
    title: "本部: レッスンメニュー 1 件の予約",
    role: "headquarters",
    path: "/headquarters/lesson-menus",
    open: async (page) => {
      await page.getByRole("link", { name: "「フォアハンドの基礎」の予約を見る" }).click();
      await page.getByText(/^このレッスンメニューの予約を/).waitFor();
      await page.getByText(/^レッスンメニューで絞っています: フォアハンドの基礎$/).waitFor();
      await page.getByText(/・\d+ 件$/).waitFor();
    },
  },
  {
    id: "hq-bookings-by-sport",
    title: "本部: スポーツで絞った予約",
    role: "headquarters",
    path: "/headquarters/bookings",
    open: async (page) => {
      await page.getByText(/・\d+ 件$/).waitFor();
      await page.getByRole("combobox", { name: "スポーツ" }).selectOption({ label: "テニス" });
      await page.getByText(/・テニス 3 件$/).waitFor();
    },
  },
  {
    id: "hq-bookings-by-status",
    title: "本部: 状態（確定待ち）で絞った予約",
    role: "headquarters",
    path: "/headquarters/bookings",
    open: async (page) => {
      await page.getByText(/・\d+ 件$/).waitFor();
      await page.getByRole("combobox", { name: "状態" }).selectOption({ label: "確定待ち" });
      await page.getByText(/・確定待ち \d+ 件$/).waitFor();
    },
  },
  {
    id: "hq-cancelled-bookings",
    title: "本部: キャンセルされた予約",
    role: "headquarters",
    path: "/headquarters/cancelled-bookings",
    open: async (page) => {
      // 読み込み中の文言は「キャンセルされた予約を読み込んでいます…」（「読み込み中」を含まない）なので、件数の行を待つ。
      await page.getByText(/・\d+ 件$/).waitFor();
    },
  },
  {
    id: "hq-cancelled-bookings-coach",
    title: "本部: キャンセルされた予約（コーチで絞る）",
    role: "headquarters",
    path: "/headquarters/cancelled-bookings",
    open: async (page) => {
      // ラベルの文字だけで探すと、レッスンメニューの選択肢（「…（鈴木 コーチ）」）にも当たるので、選択欄の名前で探す。
      await page.getByRole("combobox", { name: "コーチ" }).selectOption({ label: "高橋 コーチ" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText("・1 件").waitFor();
    },
  },
  {
    id: "hq-cancelled-bookings-lesson-menu",
    title: "本部: キャンセルされた予約（レッスンメニューで絞る）",
    role: "headquarters",
    path: "/headquarters/cancelled-bookings",
    open: async (page) => {
      await page.getByRole("combobox", { name: "レッスンメニュー" }).selectOption({ label: "フォアハンドの基礎（鈴木 コーチ）" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/^レッスンメニューで絞っています: フォアハンドの基礎$/).waitFor();
      await page.getByText("・1 件").waitFor();
    },
  },
  {
    id: "hq-cancelled-bookings-by-sport",
    title: "本部: キャンセルされた予約（スポーツで絞る）",
    role: "headquarters",
    path: "/headquarters/cancelled-bookings",
    open: async (page) => {
      await page.getByText(/・\d+ 件$/).waitFor();
      await page.getByRole("combobox", { name: "スポーツ" }).selectOption({ label: "テニス" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/・テニス 2 件$/).waitFor();
    },
  },
  {
    id: "hq-cancelled-bookings-by-canceller",
    title: "本部: キャンセルされた予約（キャンセルした人で絞る）",
    role: "headquarters",
    path: "/headquarters/cancelled-bookings",
    open: async (page) => {
      await page.getByText(/・\d+ 件$/).waitFor();
      await page.getByRole("combobox", { name: "キャンセルした人" }).selectOption({ label: "本部" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/・キャンセルした人: 本部・2 件$/).waitFor();
    },
  },
  {
    id: "hq-cancelled-bookings-by-reason",
    title: "本部: キャンセルされた予約（理由で絞る）",
    role: "headquarters",
    path: "/headquarters/cancelled-bookings",
    open: async (page) => {
      await page.getByText(/・\d+ 件$/).waitFor();
      await page.getByRole("combobox", { name: "理由" }).selectOption({ label: "アプリが使いにくい・うまく動かない" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/・1 件$/).waitFor();
    },
  },
  {
    id: "hq-cancelled-bookings-by-canceller-empty",
    title: "本部: キャンセルされた予約（キャンセルした人で絞って 0 件）",
    role: "headquarters",
    path: "/headquarters/cancelled-bookings?cancelled_by=coach",
    open: async (page) => {
      await page.getByText(/^この期間にコーチがキャンセルした予約はありません。/).waitFor();
    },
  },
  {
    id: "hq-booking-detail",
    title: "本部: 予約の詳細",
    role: "headquarters",
    path: "/headquarters/bookings/detail?booking_id=44440010-0000-4000-8000-000000000000",
    open: bookingDetailLoaded,
  },
  ...HQ_BOOKING_DETAIL_STATES.map(({ state, label, bookingId }) => ({
    id: `hq-booking-detail-${state}`,
    title: `本部: 予約の詳細（${label}）`,
    role: "headquarters" as const,
    path: `/headquarters/bookings/detail?booking_id=${bookingId}`,
    open: bookingDetailLoaded,
  })),
  {
    id: "hq-incomplete-coach-profiles",
    title: "本部: 自己紹介の足りないコーチ",
    role: "headquarters",
    path: "/headquarters/coaches/incomplete-profiles",
  },
  {
    id: "hq-incomplete-coach-profiles-empty",
    title: "本部: 自己紹介の足りないコーチ（絞り込んで 0 件）",
    role: "headquarters",
    path: "/headquarters/coaches/incomplete-profiles",
    open: async (page) => {
      await page.getByLabel("スポーツ").selectOption({ label: "水泳" });
      await page.getByText("条件に合うコーチはいません").waitFor();
    },
  },
  {
    id: "hq-incomplete-coach-profiles-accepting",
    title: "本部: 自己紹介の足りないコーチ（受付中で絞る）",
    role: "headquarters",
    path: "/headquarters/coaches/incomplete-profiles",
    open: async (page) => {
      await page.getByLabel("受付の状態").selectOption({ label: "受付中" });
      await page.getByRole("link", { name: "伊藤 コーチ" }).waitFor();
      await page.getByRole("link", { name: "高橋 コーチ" }).waitFor({ state: "detached" });
    },
  },
  {
    // 表示名で探した状態（URL のクエリ q に残した検索語で開く）。
    id: "hq-incomplete-coach-profiles-search",
    title: "本部: 自己紹介の足りないコーチ（表示名で探す）",
    role: "headquarters",
    path: "/headquarters/coaches/incomplete-profiles?q=%E9%AB%98%E6%A9%8B",
    open: async (page) => {
      await page.getByRole("link", { name: "高橋 コーチ" }).waitFor();
      await page.getByRole("link", { name: "伊藤 コーチ" }).waitFor({ state: "detached" });
    },
  },
  {
    id: "hq-incomplete-coach-profiles-search-empty",
    title: "本部: 自己紹介の足りないコーチ（表示名で探して 0 件）",
    role: "headquarters",
    path: "/headquarters/coaches/incomplete-profiles",
    open: async (page) => {
      await page.getByRole("link", { name: "伊藤 コーチ" }).waitFor();
      await page.getByRole("textbox", { name: "表示名" }).fill("山本");
      await page.getByRole("button", { name: "探す" }).click();
      await page.getByText("表示名に「山本」を含む、自己紹介の足りないコーチはいません").waitFor();
    },
  },
  {
    id: "hq-overdue-live-sessions",
    title: "本部: 終わっていないビデオ通話",
    role: "headquarters",
    path: "/headquarters/overdue-live-sessions",
  },
  {
    id: "hq-overdue-live-sessions-by-coach",
    title: "本部: 終わっていないビデオ通話（コーチで絞る）",
    role: "headquarters",
    path: "/headquarters/overdue-live-sessions?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page.getByRole("combobox", { name: "コーチ" }).and(page.locator(":enabled")).waitFor();
      await page.getByRole("table", { name: "終わっていないビデオ通話の一覧" }).waitFor();
    },
  },
  {
    id: "hq-overdue-live-sessions-by-sport",
    title: "本部: 終わっていないビデオ通話（スポーツで絞る）",
    role: "headquarters",
    path: "/headquarters/overdue-live-sessions?sport=tennis",
    open: async (page) => {
      await page.getByRole("combobox", { name: "スポーツ" }).and(page.locator(":enabled")).waitFor();
      await page.getByRole("table", { name: "終わっていないビデオ通話の一覧" }).waitFor();
    },
  },
  {
    id: "hq-overdue-live-sessions-by-coach-empty",
    title: "本部: 終わっていないビデオ通話（コーチで絞って 0 件）",
    role: "headquarters",
    path: "/headquarters/overdue-live-sessions",
    open: async (page) => {
      // 選択肢（コーチの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "コーチ" }).selectOption({ label: "高橋 コーチ" });
      await page.getByText("このコーチの終わっていないビデオ通話はありません").waitFor();
    },
  },
  {
    id: "hq-overdue-live-sessions-invalid-coach",
    title: "本部: 終わっていないビデオ通話（コーチの指定が正しくない 422）",
    role: "headquarters",
    path: "/headquarters/overdue-live-sessions?coach_id=not-a-uuid",
    open: async (page) => {
      await page.getByRole("alert").filter({ hasText: "コーチは一覧から選び直してください。" }).waitFor();
    },
  },
  {
    id: "hq-overdue-live-sessions-by-student",
    title: "本部: 生徒 1 人の終わっていないビデオ通話",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("link", { name: "この生徒の終わっていないビデオ通話を見る" }).click();
      await page.getByText(/^生徒で絞っています: 山田 花子$/).waitFor();
      await page.getByRole("table", { name: "終わっていないビデオ通話の一覧" }).waitFor();
    },
  },
  {
    id: "hq-overdue-live-sessions-invalid-student",
    title: "本部: 終わっていないビデオ通話（生徒の指定が正しくない 422）",
    role: "headquarters",
    path: "/headquarters/overdue-live-sessions?student_id=not-a-uuid",
    open: async (page) => {
      await page.getByRole("alert").filter({ hasText: "生徒は生徒の一覧から選び直してください。" }).waitFor();
    },
  },
  {
    id: "hq-live-sessions",
    title: "本部: ビデオ通話の記録",
    role: "headquarters",
    path: "/headquarters/live-sessions",
  },
  {
    id: "hq-live-sessions-by-student",
    title: "本部: 生徒 1 人のビデオ通話の記録",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("link", { name: "この生徒のビデオ通話の記録を見る" }).click();
      await page.getByText(/^生徒で絞っています: 山田 花子$/).waitFor();
      await page.getByRole("table", { name: "ビデオ通話の記録の一覧" }).waitFor();
    },
  },
  {
    id: "hq-live-sessions-by-sport",
    title: "本部: スポーツで絞ったビデオ通話の記録",
    role: "headquarters",
    path: "/headquarters/live-sessions",
    open: async (page) => {
      await page.getByLabel("スポーツ").selectOption({ label: "テニス" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/・2 件$/).waitFor();
    },
  },
  {
    id: "hq-live-sessions-empty",
    title: "本部: ビデオ通話の記録（0 件）",
    role: "headquarters",
    path: "/headquarters/live-sessions",
    open: async (page) => {
      await page.getByLabel("コーチ").selectOption({ label: "高橋 コーチ" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText("この条件のビデオ通話の記録はありません").waitFor();
    },
  },
  {
    id: "hq-live-sessions-by-lesson-menu",
    title: "本部: ビデオ通話の記録（レッスンメニューで絞って 0 件のとき）",
    role: "headquarters",
    path: "/headquarters/live-sessions",
    open: async (page) => {
      // 選択肢（レッスンメニューの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "レッスンメニュー" }).selectOption({ label: "フォアハンドの基礎（鈴木 コーチ）" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/^レッスンメニューで絞っています: フォアハンドの基礎$/).waitFor();
      await page.getByText("このレッスンメニューのビデオ通話の記録はありません").waitFor();
    },
  },
  { id: "hq-announcements", title: "本部: お知らせ", role: "headquarters", path: "/headquarters/announcements" },
  {
    id: "hq-announcements-period",
    title: "本部: お知らせ（送ったお知らせを期間で絞る）",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      // 「開始日」「終了日」「この期間で見る」は下書きの欄にもあるので、送ったお知らせの欄の中で探す
      const sent = page.getByRole("region", { name: "送ったお知らせ", exact: true });
      await sent.getByLabel("開始日").fill("2026-09-01");
      await sent.getByLabel("終了日").fill("2026-09-30");
      await sent.getByRole("button", { name: "この期間で見る" }).click();
      await page.getByText("この期間に送ったお知らせはありません").waitFor();
    },
  },
  {
    id: "hq-announcement-confirm",
    title: "本部: お知らせの送る前の確認",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      await page.getByLabel("対象").selectOption({ label: "テニスの生徒" });
      await page.getByLabel("題", { exact: true }).fill("コートの予約方法が変わります");
      await page.getByLabel("本文").fill("11月から、コートの予約はアプリの「予約」から行えます。\n詳しくはお知らせの一覧をご覧ください。");
      await page.getByRole("button", { name: "内容を確かめる" }).click();
    },
  },
  {
    id: "hq-announcement-withdraw",
    title: "本部: お知らせの取り下げの確認",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      await page.getByRole("button", { name: "「水泳の体験予約キャンペーン」を取り下げる" }).click();
    },
  },
  {
    id: "hq-announcement-drafts",
    title: "本部: お知らせの下書き",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      await page.getByLabel("題", { exact: true }).fill("年末年始の営業について");
      await page.getByLabel("本文").fill("12月29日から1月3日は、チャットの返信が遅れます。");
      await page.getByRole("button", { name: "下書きに保存" }).click();
      await page.getByRole("list", { name: "下書きの一覧" }).waitFor();
    },
  },
  {
    id: "hq-announcement-drafts-search",
    title: "本部: お知らせの下書きを題で探す（見つからないとき）",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      // 「題で探す」と「探す」は送ったお知らせの欄にもあるので、下書きの欄の中で探す
      const drafts = page.getByRole("region", { name: "下書き", exact: true });
      await drafts.getByLabel("題で探す").fill("夏休み");
      await drafts.getByRole("button", { name: "探す", exact: true }).click();
      await page.getByText("題に「夏休み」を含む下書きはありません").waitFor();
    },
  },
  {
    id: "hq-announcement-drafts-filter",
    title: "本部: お知らせの下書きを期間とスポーツで絞る（見つからないとき）",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      const drafts = page.getByRole("region", { name: "下書き", exact: true });
      await drafts.getByLabel("開始日").fill("2026-09-01");
      await drafts.getByLabel("終了日").fill("2026-09-30");
      await drafts.getByRole("button", { name: "この期間で見る" }).click();
      await drafts.getByLabel("スポーツ").selectOption({ label: "ゴルフ" });
      await page
        .getByText("2026年9月1日（火） 〜 2026年9月30日（水）に最後に直した、ゴルフの生徒に向けた下書きはありません")
        .waitFor();
    },
  },
  {
    id: "hq-announcements-search",
    title: "本部: 送ったお知らせを題で探す（見つからないとき）",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      const sent = page.getByRole("region", { name: "送ったお知らせ", exact: true });
      await sent.getByLabel("題で探す").fill("夏休み");
      await sent.getByRole("button", { name: "探す", exact: true }).click();
      await page.getByText("この期間に送った、題に「夏休み」を含むお知らせはありません").waitFor();
    },
  },
  {
    id: "hq-announcements-sport",
    title: "本部: 送ったお知らせをスポーツで絞る（見つからないとき）",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      const sent = page.getByRole("region", { name: "送ったお知らせ", exact: true });
      await sent.getByLabel("スポーツ").selectOption({ label: "ゴルフ" });
      await page.getByText("この期間にゴルフの生徒に向けて送ったお知らせはありません").waitFor();
    },
  },
  {
    id: "hq-announcements-withdrawn",
    title: "本部: 送ったお知らせを取り下げたかで絞る",
    role: "headquarters",
    path: "/headquarters/announcements",
    open: async (page) => {
      // 各行の「「…」を取り下げる」も「取り下げ」を含むので、欄の名前は exact で探す
      const sent = page.getByRole("region", { name: "送ったお知らせ", exact: true });
      await sent.getByLabel("取り下げ", { exact: true }).selectOption({ label: "取り下げたもの" });
      await page.getByText(/・取り下げたもの・1 件/).waitFor();
    },
  },
  {
    id: "hq-pending-video-reviews",
    title: "本部: 返却待ちの動画添削",
    role: "headquarters",
    path: "/headquarters/pending-video-reviews",
  },
  {
    id: "hq-pending-video-reviews-coach",
    title: "本部: 返却待ちの動画添削（コーチで絞ったとき）",
    role: "headquarters",
    path: "/headquarters/pending-video-reviews?coach_id=22222222-2222-4222-8222-222222222223",
  },
  {
    id: "hq-pending-video-reviews-lesson-menu",
    title: "本部: 返却待ちの動画添削（レッスンメニューで絞って 0 件のとき）",
    role: "headquarters",
    path: "/headquarters/pending-video-reviews",
    open: async (page) => {
      // 選択肢（レッスンメニューの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "レッスンメニュー" }).selectOption({ label: "サーブの添削（鈴木 コーチ）" });
      await page.getByText(/^レッスンメニューで絞っています: サーブの添削$/).waitFor();
      await page.getByText("このレッスンメニューの返却待ちの動画添削はありません").waitFor();
    },
  },
  {
    id: "hq-pending-video-reviews-by-student",
    title: "本部: 生徒 1 人の返却待ちの動画添削",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("link", { name: "返却待ちの動画添削を見る" }).click();
      await page.getByText(/^生徒で絞っています: 山田 花子$/).waitFor();
      await page.getByRole("table", { name: "返却待ちの動画添削の一覧" }).waitFor();
    },
  },
  {
    id: "hq-unanswered-messages",
    title: "本部: 返事のないメッセージ",
    role: "headquarters",
    path: "/headquarters",
    open: async (page) => {
      await page.getByRole("link", { name: "返事の遅れているやり取りを見る" }).click();
      await page.getByRole("table", { name: "返事のないメッセージの一覧" }).waitFor();
    },
  },
  {
    id: "hq-unanswered-messages-coach-empty",
    title: "本部: 返事のないメッセージ（コーチで絞って 0 件のとき）",
    role: "headquarters",
    path: "/headquarters/unanswered-messages?coach_id=22222222-2222-4222-8222-222222222223",
    open: async (page) => {
      await page.getByText("このコーチのやり取りに、返事を待って 24 時間以上たったメッセージはありません").waitFor();
    },
  },
  {
    // コーチで絞った応答は fixtures にないので、条件なしの応答（どれも鈴木 コーチのやり取り）が返る。
    id: "hq-unanswered-messages-by-coach",
    title: "本部: コーチ 1 人の返事のないメッセージ",
    role: "headquarters",
    path: "/headquarters/coach-overview?coach_id=22222222-2222-4222-8222-222222222222",
    open: async (page) => {
      await page.getByRole("link", { name: "このコーチの返事のないメッセージを見る" }).click();
      await page.getByRole("combobox", { name: "コーチ" }).and(page.locator(":enabled")).waitFor();
      await page.getByRole("table", { name: "返事のないメッセージの一覧" }).waitFor();
    },
  },
  {
    id: "hq-unanswered-messages-by-student",
    title: "本部: 生徒 1 人の返事のないメッセージ",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("link", { name: "返事のないメッセージを見る" }).click();
      await page.getByText(/^生徒で絞っています: 山田 花子$/).waitFor();
      await page.getByRole("table", { name: "返事のないメッセージの一覧" }).waitFor();
    },
  },
  {
    id: "hq-low-reviews-by-student",
    title: "本部: 生徒 1 人のつけた低い評価",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("link", { name: "低い評価を見る" }).click();
      await page.getByText(/^生徒で絞っています: 山田 花子$/).waitFor();
      await page.getByRole("list", { name: "低い評価の一覧" }).waitFor();
    },
  },
  {
    id: "hq-returned-video-reviews",
    title: "本部: 返した動画添削",
    role: "headquarters",
    path: "/headquarters/returned-video-reviews",
  },
  {
    id: "hq-returned-video-reviews-by-student",
    title: "本部: 生徒 1 人の返した動画添削",
    role: "headquarters",
    path: "/headquarters/students/activity?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      await page.getByRole("link", { name: "この生徒の返した動画添削の記録を見る" }).click();
      await page.getByText(/^生徒で絞っています: 山田 花子$/).waitFor();
      await page.getByRole("table", { name: "返した動画添削の一覧" }).waitFor();
    },
  },
  {
    id: "hq-returned-video-reviews-by-student-empty",
    title: "本部: 生徒 1 人の返した動画添削（コーチでも絞って 0 件）",
    role: "headquarters",
    path: "/headquarters/returned-video-reviews?student_id=11111111-1111-4111-8111-111111111111",
    open: async (page) => {
      // 選択肢（コーチの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "コーチ" }).selectOption({ label: "高橋 コーチ" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText("この期間に条件に合う返した動画添削はありません").waitFor();
    },
  },
  {
    id: "hq-returned-video-reviews-lesson-menu",
    title: "本部: 返した動画添削（レッスンメニューで絞って 0 件のとき）",
    role: "headquarters",
    path: "/headquarters/returned-video-reviews",
    open: async (page) => {
      // 選択肢（レッスンメニューの一覧）を読むまでは欄が使えないので、selectOption が使えるようになるまで待つ。
      await page.getByRole("combobox", { name: "レッスンメニュー" }).selectOption({ label: "サーブの添削（鈴木 コーチ）" });
      await page.getByRole("button", { name: "この条件で見る" }).click();
      await page.getByText(/^レッスンメニューで絞っています: サーブの添削$/).waitFor();
      await page.getByText("この期間にこのレッスンメニューの返した動画添削はありません").waitFor();
    },
  },
  {
    id: "hq-returned-video-reviews-invalid-student",
    title: "本部: 返した動画添削（生徒の指定が正しくない 422）",
    role: "headquarters",
    path: "/headquarters/returned-video-reviews?student_id=not-a-uuid",
    open: async (page) => {
      await page.getByRole("alert").filter({ hasText: "生徒は生徒の一覧から選び直してください。" }).waitFor();
    },
  },
];
