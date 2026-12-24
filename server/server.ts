// Age of Rust multiplayer server (Bun). Serves the game page and relays
// orders: every 100 ms each match gets one numbered-by-arrival "turn" holding
// the orders received since the last one. The game itself runs in the
// browsers, which all apply the same turns and so stay identical.
import type { ServerWebSocket } from "bun";

const PORT = Number(process.env.PORT ?? 8791);
const WEB = process.env.WEB_DIR ?? `${import.meta.dir}/../web`;
const TURN_MS = 100;
const MAX_PLAYERS = 4;
const MAX_ROOMS = 200;
const MAX_ORDERS_PER_TURN = 30;
const MAX_MATCH_MS = 4 * 3600_000;
const FILES = ["index.html", "aoe.wasm", "mq_js_bundle.js"];
// Must match MapKind and Civ in the game.
const MAPS = ["Lakes", "GreatLake", "Archipelago", "River"];
const CIVS = ["Britons", "Franks", "Mongols", "Vikings"];

type Client = { room?: Room; seat: number; civ: string; sent: number; misses: number };
type Socket = ServerWebSocket<Client>;
type Room = {
  code: string;
  map: string;
  players: Socket[];
  turn: [number, unknown][];
  timer?: Timer;
  hashes: Map<number, number>;
  drifted: boolean;
};
const rooms = new Map<string, Room>();

const send = (ws: Socket, msg: object) => ws.send(JSON.stringify(msg));
const all = (room: Room, msg: object) => {
  const text = JSON.stringify(msg);
  for (const ws of room.players) ws.send(text);
};

function lobby(room: Room) {
  room.players.forEach((ws, you) => {
    ws.data.seat = you;
    send(ws, { t: "lobby", code: room.code, map: room.map, civs: room.players.map((p) => p.data.civ), you });
  });
}

function newCode(): string {
  for (;;) {
    const code = String(crypto.getRandomValues(new Uint32Array(1))[0] % 1_000_000).padStart(6, "0");
    if (!rooms.has(code)) return code;
  }
}

function start(room: Room) {
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  const civs = room.players.map((p) => p.data.civ);
  room.players.forEach((ws, you) => send(ws, { t: "start", seed, map: room.map, civs, you }));
  const began = Date.now();
  room.timer = setInterval(() => {
    all(room, { t: "turn", o: room.turn });
    room.turn = [];
    for (const ws of room.players) ws.data.sent = 0;
    if (Date.now() - began > MAX_MATCH_MS) for (const ws of [...room.players]) ws.close(1000, "match too long");
  }, TURN_MS);
}

function leave(ws: Socket) {
  const room = ws.data.room;
  if (!room) return;
  ws.data.room = undefined;
  room.players = room.players.filter((p) => p !== ws);
  if (room.players.length === 0) {
    clearInterval(room.timer);
    rooms.delete(room.code);
  } else if (room.timer) {
    room.turn.push([ws.data.seat, "Resign"]);
  } else {
    lobby(room);
  }
}

function handle(ws: Socket, m: any) {
  const d = ws.data;
  if (CIVS.includes(m.civ) && !d.room?.timer) d.civ = m.civ;
  switch (m.t) {
    case "create": {
      if (d.room || !MAPS.includes(m.map)) return;
      if (rooms.size >= MAX_ROOMS) return send(ws, { t: "error", msg: "The server is full, try again later" });
      const room: Room = { code: newCode(), map: m.map, players: [ws], turn: [], hashes: new Map(), drifted: false };
      rooms.set(room.code, room);
      d.room = room;
      return lobby(room);
    }
    case "join": {
      if (d.room) return;
      const room = rooms.get(String(m.code));
      if (!room) {
        // Codes are short, so do not let anyone guess for long.
        if (++d.misses >= 10) ws.close(1008, "too many tries");
        return send(ws, { t: "error", msg: "No game with that code" });
      }
      if (room.timer) return send(ws, { t: "error", msg: "That game has already started" });
      if (room.players.length >= MAX_PLAYERS) return send(ws, { t: "error", msg: "That game is full" });
      room.players.push(ws);
      d.room = room;
      return lobby(room);
    }
    case "civ":
      if (d.room && !d.room.timer) lobby(d.room);
      return;
    case "begin":
      if (d.room && !d.room.timer && d.seat === 0 && d.room.players.length > 1) start(d.room);
      return;
    case "order":
      if (d.room?.timer && m.o !== undefined && ++d.sent <= MAX_ORDERS_PER_TURN) d.room.turn.push([d.seat, m.o]);
      return;
    case "hash": {
      const room = d.room;
      if (!room?.timer || room.drifted || !Number.isInteger(m.n)) return;
      const seen = room.hashes.get(m.n);
      if (seen === undefined) {
        room.hashes.set(m.n, m.h);
        if (room.hashes.size > 50) room.hashes.delete(room.hashes.keys().next().value!);
      } else if (seen !== m.h) {
        room.drifted = true;
        console.error(`room ${room.code}: copies differ at turn ${m.n}`);
        all(room, { t: "drift" });
      }
    }
  }
}

const server = Bun.serve<Client>({
  port: PORT,
  fetch(req, srv) {
    const path = new URL(req.url).pathname;
    if (path === "/ws") {
      const data: Client = { seat: 0, civ: CIVS[0], sent: 0, misses: 0 };
      return srv.upgrade(req, { data }) ? undefined : new Response("WebSocket only", { status: 426 });
    }
    if (path === "/health") return Response.json({ ok: true, rooms: rooms.size });
    const name = path === "/" ? "index.html" : path.slice(1);
    if (!FILES.includes(name)) return new Response("Not found", { status: 404 });
    // The page and the game must never come from different versions.
    return new Response(Bun.file(`${WEB}/${name}`), { headers: { "Cache-Control": "no-cache" } });
  },
  websocket: {
    maxPayloadLength: 16 * 1024,
    idleTimeout: 60,
    message(ws, text) {
      let m: any;
      try {
        m = JSON.parse(String(text));
      } catch {
        return;
      }
      if (m && typeof m === "object") handle(ws, m);
    },
    close: leave,
  },
});
console.log(`Age of Rust server on port ${server.port}`);
