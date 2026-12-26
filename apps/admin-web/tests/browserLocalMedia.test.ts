import { afterEach, describe, expect, test, vi } from "vitest";

import { browserLocalMedia } from "@/components/coach/localMedia";

// browserLocalMedia.open が、安全でない接続（http）で「機器がない（none）」と取り違えないこと。

function setSecure(value: boolean) {
  Object.defineProperty(window, "isSecureContext", { value, configurable: true });
}

function setMediaDevices(value: unknown) {
  Object.defineProperty(navigator, "mediaDevices", { value, configurable: true });
}

afterEach(() => {
  Reflect.deleteProperty(navigator, "mediaDevices");
  Reflect.deleteProperty(window, "isSecureContext");
});

describe("browserLocalMedia.open（安全でない接続）", () => {
  test.each(["camera", "mic"] as const)("navigator.mediaDevices がないとき（%s）は none でなく insecure を返す", async (kind) => {
    setSecure(false);
    setMediaDevices(undefined);

    expect(await browserLocalMedia.open(kind)).toEqual({ ok: false, reason: "insecure" });
  });

  test.each(["camera", "mic"] as const)("isSecureContext が false なら（%s）getUserMedia を呼ばず insecure を返す", async (kind) => {
    const getUserMedia = vi.fn();
    setSecure(false);
    setMediaDevices({ getUserMedia });

    expect(await browserLocalMedia.open(kind)).toEqual({ ok: false, reason: "insecure" });
    expect(getUserMedia).not.toHaveBeenCalled();
  });

  test("安全な接続で機器がなければ、これまでどおり none を返す", async () => {
    setSecure(true);
    setMediaDevices({ getUserMedia: vi.fn().mockRejectedValue(new DOMException("none", "NotFoundError")) });

    expect(await browserLocalMedia.open("camera")).toEqual({ ok: false, reason: "none" });
  });

  test("安全な接続で許可を断られたら、これまでどおり denied を返す", async () => {
    setSecure(true);
    setMediaDevices({ getUserMedia: vi.fn().mockRejectedValue(new DOMException("no", "NotAllowedError")) });

    expect(await browserLocalMedia.open("mic")).toEqual({ ok: false, reason: "denied" });
  });
});
