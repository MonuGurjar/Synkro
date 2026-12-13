const http = require("http");
const { WebSocketServer, WebSocket } = require("ws");

const PORT = Number.parseInt(process.env.PORT || "10000", 10);
const HOST = process.env.HOST || "0.0.0.0";

// Binary packet opcodes (must match crates/synkro-network/src/relay.rs)
const PKT_REGISTER = 0x01;
const PKT_REGISTER_ACK = 0x02;
const PKT_PING = 0x03;
const PKT_DATA = 0x04;
const PKT_DELIVER = 0x05;
const PKT_PONG = 0x06;

const MAX_PACKET_BYTES = 65536;
const HEARTBEAT_INTERVAL_MS = 25_000;
const STALE_TIMEOUT_MS = 90_000;

/** @type {Map<string, { ws: WebSocket, lastSeen: number }>} */
const peers = new Map();
const startedAt = Date.now();

const server = http.createServer((req, res) => {
  const url = (req.url || "/").split("?")[0];
  if (url === "/" || url === "/health" || url === "/healthz") {
    const body = JSON.stringify({
      service: "synkro-relay",
      status: "ok",
      protocol: "ws-v1",
      activePeers: peers.size,
      uptimeSeconds: Math.floor((Date.now() - startedAt) / 1000),
    });
    res.writeHead(200, {
      "Content-Type": "application/json",
      "Cache-Control": "no-store",
    });
    res.end(body);
    return;
  }

  res.writeHead(404, { "Content-Type": "application/json" });
  res.end(JSON.stringify({ error: "not found" }));
});

const wss = new WebSocketServer({
  server,
  maxPayload: MAX_PACKET_BYTES,
});

wss.on("connection", (ws) => {
  /** @type {string | null} */
  let registeredId = null;
  ws.isAlive = true;

  ws.on("pong", () => {
    ws.isAlive = true;
    if (registeredId) {
      const entry = peers.get(registeredId);
      if (entry && entry.ws === ws) {
        entry.lastSeen = Date.now();
      }
    }
  });

  ws.on("message", (raw, isBinary) => {
    if (!isBinary) {
      return;
    }
    const buf = Buffer.isBuffer(raw) ? raw : Buffer.from(raw);
    if (buf.length === 0) {
      return;
    }

    const op = buf[0];
    if (op === PKT_REGISTER && buf.length >= 33) {
      const idHex = buf.subarray(1, 33).toString("hex");
      const prev = peers.get(idHex);
      if (prev && prev.ws !== ws && prev.ws.readyState === WebSocket.OPEN) {
        try {
          prev.ws.close(4000, "replaced by newer session");
        } catch (_) {}
      }
      registeredId = idHex;
      peers.set(idHex, { ws, lastSeen: Date.now() });
      ws.isAlive = true;
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(Buffer.from([PKT_REGISTER_ACK]), { binary: true });
      }
      return;
    }

    if (op === PKT_PING) {
      ws.isAlive = true;
      if (registeredId) {
        const entry = peers.get(registeredId);
        if (entry && entry.ws === ws) {
          entry.lastSeen = Date.now();
        }
      }
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(Buffer.from([PKT_PONG]), { binary: true });
      }
      return;
    }

    if (op === PKT_DATA && buf.length > 65) {
      const targetHex = buf.subarray(1, 33).toString("hex");
      const senderBytes = buf.subarray(33, 65);
      const payload = buf.subarray(65);

      if (registeredId) {
        const selfEntry = peers.get(registeredId);
        if (selfEntry && selfEntry.ws === ws) {
          selfEntry.lastSeen = Date.now();
        }
      }

      const target = peers.get(targetHex);
      if (
        target &&
        target.ws.readyState === WebSocket.OPEN &&
        Date.now() - target.lastSeen < STALE_TIMEOUT_MS
      ) {
        const out = Buffer.allocUnsafe(33 + payload.length);
        out[0] = PKT_DELIVER;
        senderBytes.copy(out, 1);
        payload.copy(out, 33);
        target.ws.send(out, { binary: true });
      }
    }
  });

  ws.on("close", () => {
    if (registeredId) {
      const current = peers.get(registeredId);
      if (current && current.ws === ws) {
        peers.delete(registeredId);
      }
    }
  });

  ws.on("error", () => {
    // Handled by 'close'
  });
});

const heartbeat = setInterval(() => {
  const now = Date.now();
  for (const [idHex, entry] of peers.entries()) {
    if (
      entry.ws.readyState !== WebSocket.OPEN ||
      now - entry.lastSeen > STALE_TIMEOUT_MS ||
      entry.ws.isAlive === false
    ) {
      try {
        entry.ws.terminate();
      } catch (_) {}
      peers.delete(idHex);
      continue;
    }
    entry.ws.isAlive = false;
    try {
      entry.ws.ping();
    } catch (_) {}
  }
}, HEARTBEAT_INTERVAL_MS);

wss.on("close", () => {
  clearInterval(heartbeat);
});

server.listen(PORT, HOST, () => {
  console.log(`synkro-relay (WebSocket) listening on http://${HOST}:${PORT}`);
});
