import { afterAll, expect, test } from "bun:test";

const PORT = 18791;
const proc = Bun.spawn(["bun", `${import.meta.dir}/server.ts`], { env: { ...process.env, PORT: String(PORT) } });
afterAll(() => proc.kill());

async function client() {
  const inbox: any[] = [];
  let ws: WebSocket;
  for (let tries = 0; ; tries++) {
    ws = new WebSocket(`ws://localhost:${PORT}/ws`);
    const ok = await new Promise((r) => { ws.onopen = () => r(true); ws.onerror = () => r(false); });
    if (ok) break;
    if (tries > 50) throw new Error("server did not start");
    await Bun.sleep(50);
  }
  ws.onmessage = (e) => inbox.push(JSON.parse(e.data));
  const next = async (want: (m: any) => boolean) => {
    for (let k = 0; k < 200; k++) {
      const i = inbox.findIndex(want);
      if (i >= 0) return inbox.splice(0, i + 1)[i];
      await Bun.sleep(10);
    }
    throw new Error("timed out");
  };
  return { ws, next, send: (m: object) => ws.send(JSON.stringify(m)) };
}

test("two players meet, trade turns and see each other leave", async () => {
  const [a, b, c] = [await client(), await client(), await client()];
  a.send({ t: "create", map: "River", civ: "Franks" });
  const { code } = await a.next((m) => m.t === "lobby");
  expect(code).toMatch(/^\d{6}$/);
  c.send({ t: "join", code: "nope" });
  expect((await c.next((m) => m.t === "error")).msg).toContain("No game");
  b.send({ t: "join", code, civ: "Vikings" });
  expect((await a.next((m) => m.t === "lobby" && m.civs.length === 2)).civs).toEqual(["Franks", "Vikings"]);
  b.send({ t: "begin" }); // only the host may start
  a.send({ t: "begin" });
  const [sa, sb] = [await a.next((m) => m.t === "start"), await b.next((m) => m.t === "start")];
  expect(sa.seed).toBe(sb.seed);
  expect([sa.you, sb.you]).toEqual([0, 1]);
  c.send({ t: "join", code });
  expect((await c.next((m) => m.t === "error")).msg).toContain("already started");
  b.send({ t: "order", o: { AdvanceAge: 7 } });
  const busy = (m: any) => m.t === "turn" && m.o.length > 0;
  expect((await a.next(busy)).o).toEqual([[1, { AdvanceAge: 7 }]]);
  expect((await b.next(busy)).o).toEqual([[1, { AdvanceAge: 7 }]]);
  a.send({ t: "hash", n: 1, h: 5 });
  b.send({ t: "hash", n: 1, h: 6 });
  await a.next((m) => m.t === "drift");
  b.ws.close();
  expect((await a.next(busy)).o).toEqual([[1, "Resign"]]);
});

test("serves only the game's own files", async () => {
  await client();
  const get = async (p: string) => (await fetch(`http://localhost:${PORT}${p}`)).status;
  expect(await get("/")).toBe(200);
  expect(await get("/health")).toBe(200);
  expect(await get("/server.ts")).toBe(404);
  expect(await get("/..%2fCargo.toml")).toBe(404);
});
