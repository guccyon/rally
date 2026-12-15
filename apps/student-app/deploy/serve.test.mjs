// serve.mjs の URL の扱いのテスト（rally/t-57）。不正な % 列の URL 1 件でプロセスが落ちない・400 を返すこと、既存の配信の振る舞いを守ること。
// root は import の時点で決まるので、WEB_ROOT は import より先に設定する。
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";

const SECRET = "OUTSIDE-ROOT-SECRET-57";
const base = mkdtempSync(join(tmpdir(), "serve-test-"));
const webRoot = join(base, "web");
mkdirSync(webRoot);
writeFileSync(join(webRoot, "index.html"), "<html>INDEX-57</html>");
writeFileSync(join(webRoot, "app.js"), "console.log('APP-57');");
writeFileSync(join(base, "secret.txt"), SECRET);
process.env.WEB_ROOT = webRoot;

const { handler } = await import("./serve.mjs");

let server;
let port;

before(async () => {
  server = http.createServer(handler);
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  port = server.address().port;
});

after(() => {
  server.closeAllConnections();
  server.close();
});

/** 生のパスをそのまま送る（fetch は URL を正規化するので使わない） */
function get(path) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: "127.0.0.1", port, method: "GET", path }, (res) => {
      const chunks = [];
      res.on("data", (c) => chunks.push(c));
      res.on("end", () => resolve({ status: res.statusCode, body: Buffer.concat(chunks).toString("utf8") }));
    });
    req.on("error", reject);
    req.setTimeout(3000, () => req.destroy(new Error(`応答が来ない: ${path}`)));
    req.end();
  });
}

async function assertHealthy() {
  const r = await get("/healthz");
  assert.equal(r.status, 200);
  assert.equal(r.body, "ok");
}

test("不正な % 列 /%E0 は 400 で、そのあとも /healthz が 200 ok", async () => {
  const r = await get("/%E0");
  assert.equal(r.status, 400);
  await assertHealthy();
});

test("不正な % 列 / % だけ（/%）は 400 で、そのあとも /healthz が 200 ok", async () => {
  const r = await get("/%");
  assert.equal(r.status, 400);
  await assertHealthy();
});

test("不正な % 列が深いパスにあっても 400 で、サーバーは動き続ける", async () => {
  const r = await get("/a/%zz/b.js");
  assert.equal(r.status, 400);
  await assertHealthy();
});

test("置いたファイル /app.js は 200 で中身が返る", async () => {
  const r = await get("/app.js");
  assert.equal(r.status, 200);
  assert.match(r.body, /APP-57/);
});

test("ないパスは index.html を返す", async () => {
  const r = await get("/no/such/path");
  assert.equal(r.status, 200);
  assert.match(r.body, /INDEX-57/);
});

test("% で隠した .. で WEB_ROOT の外へ出ても root 外の中身は返らない", async () => {
  for (const p of ["/..%2fsecret.txt", "/..%2f..%2fetc%2fpasswd", "/%2e%2e/secret.txt"]) {
    const r = await get(p);
    assert.ok(!r.body.includes(SECRET), `${p} が root 外の中身を返した`);
    assert.ok(!r.body.includes("root:"), `${p} が root 外の中身を返した`);
  }
  await assertHealthy();
});
