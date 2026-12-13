const http = require("http");
const crypto = require("crypto");
const { WebSocketServer, WebSocket } = require("ws");

const PORT = Number.parseInt(process.env.PORT || "10000", 10);
const HOST = process.env.HOST || "0.0.0.0";

// Binary packet opcodes (must match crates/synkro-network/src/relay.rs)
const PKT_REGISTER_ACK = 0x02;
const PKT_PING = 0x03;
const PKT_DATA = 0x04;
const PKT_DELIVER = 0x05;
const PKT_PONG = 0x06;
const PKT_CHALLENGE = 0x07;
const PKT_REGISTER_SIGNED = 0x08;

const MAX_PACKET_BYTES = 65536;
const HEARTBEAT_INTERVAL_MS = 25_000;
const STALE_TIMEOUT_MS = 90_000;
const AUTH_TIMEOUT_MS = 10_000;

// Per-IP rate-limiting thresholds
const MAX_CONN_PER_MIN = 25;
const MAX_CONCURRENT_PER_IP = 12;
const MSG_RATE_PER_SEC = 250;
const MSG_BURST = 500;

// DER SPKI prefix for a raw 32-byte Ed25519 public key
const ED25519_SPKI_PREFIX = Buffer.from("302a300506032b6570032100", "hex");

/** @type {Map<string, { ws: WebSocket, lastSeen: number }>} */
const peers = new Map();
/** @type {Map<string, { connTimestamps: number[], activeCount: number }>} */
const ipState = new Map();
const startedAt = Date.now();

function getClientIp(req) {
  const xff = req.headers["x-forwarded-for"];
  if (typeof xff === "string" && xff.trim().length > 0) {
    return xff.split(",")[0].trim();
  }
  return req.socket?.remoteAddress || "unknown";
}

function allowNewConnection(ip) {
  const now = Date.now();
  let entry = ipState.get(ip);
  if (!entry) {
    entry = { connTimestamps: [], activeCount: 0 };
    ipState.set(ip, entry);
  }
  entry.connTimestamps = entry.connTimestamps.filter((ts) => now - ts < 60_000);
  if (entry.activeCount >= MAX_CONCURRENT_PER_IP) {
    return { ok: false, reason: "too many concurrent connections" };
  }
  if (entry.connTimestamps.length >= MAX_CONN_PER_MIN) {
    return { ok: false, reason: "connection rate limit exceeded" };
  }
  entry.connTimestamps.push(now);
  entry.activeCount += 1;
  return { ok: true };
}

function releaseConnection(ip) {
  const entry = ipState.get(ip);
  if (!entry) return;
  entry.activeCount = Math.max(0, entry.activeCount - 1);
}

function verifySignedRegister(buf, challengeNonce) {
  // Format: [0x08] [32-byte device_id] [32-byte ed25519_pubkey] [64-byte signature]
  if (buf.length !== 129 || buf[0] !== PKT_REGISTER_SIGNED) {
    return null;
  }
  const deviceIdBytes = buf.subarray(1, 33);
  const pubkeyBytes = buf.subarray(33, 65);
  const sigBytes = buf.subarray(65, 129);

  const derivedId = crypto.createHash("sha256").update(pubkeyBytes).digest();
  if (!derivedId.equals(deviceIdBytes)) {
    return null;
  }

  try {
    const keyObj = crypto.createPublicKey({
      key: Buffer.concat([ED25519_SPKI_PREFIX, pubkeyBytes]),
      format: "der",
      type: "spki",
    });
    const valid = crypto.verify(null, challengeNonce, keyObj, sigBytes);
    if (!valid) {
      return null;
    }
    return deviceIdBytes;
  } catch (_) {
    return null;
  }
}

const server = http.createServer((req, res) => {
  const url = (req.url || "/").split("?")[0];
  if (url === "/" || url === "/health" || url === "/healthz") {
    const body = JSON.stringify({
      service: "synkro-relay",
      status: "ok",
      protocol: "ws-v2-signed",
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
  noServer: true,
  maxPayload: MAX_PACKET_BYTES,
});

server.on("upgrade", (req, socket, head) => {
  const ip = getClientIp(req);
  const gate = allowNewConnection(ip);
  if (!gate.ok) {
    socket.write("HTTP/1.1 429 Too Many Requests\r\nConnection: close\r\n\r\n");
    socket.destroy();
    return;
  }
  wss.handleUpgrade(req, socket, head, (ws) => {
    ws._clientIp = ip;
    wss.emit("connection", ws, req);
  });
});

wss.on("connection", (ws) => {
  /** @type {string | null} */
  let registeredId = null;
  /** @type {Buffer | null} */
  let registeredIdBytes = null;
  const challengeNonce = crypto.randomBytes(32);

  // Per-socket token bucket for packet rate limiting
  let tokens = MSG_BURST;
  let lastRefill = Date.now();

  ws.isAlive = true;

  // Send Ed25519 challenge immediately
  if (ws.readyState === WebSocket.OPEN) {
    const chalPkt = Buffer.allocUnsafe(33);
    chalPkt[0] = PKT_CHALLENGE;
    challengeNonce.copy(chalPkt, 1);
    ws.send(chalPkt, { binary: true });
  }

  const authTimer = setTimeout(() => {
    if (!registeredId && ws.readyState === WebSocket.OPEN) {
      ws.close(4001, "authentication timeout");
    }
  }, AUTH_TIMEOUT_MS);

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

    const now = Date.now();
    const elapsedSec = (now - lastRefill) / 1000;
    if (elapsedSec > 0) {
      tokens = Math.min(MSG_BURST, tokens + elapsedSec * MSG_RATE_PER_SEC);
      lastRefill = now;
    }
    if (tokens < 1) {
      ws.close(4008, "rate limit exceeded");
      return;
    }
    tokens -= 1;

    const buf = Buffer.isBuffer(raw) ? raw : Buffer.from(raw);
    if (buf.length === 0) {
      return;
    }

    const op = buf[0];

    if (op === PKT_REGISTER_SIGNED) {
      if (registeredId) {
        return;
      }
      const verifiedIdBytes = verifySignedRegister(buf, challengeNonce);
      if (!verifiedIdBytes) {
        ws.close(4001, "invalid registration signature");
        return;
      }
      clearTimeout(authTimer);
      const idHex = verifiedIdBytes.toString("hex");
      const prev = peers.get(idHex);
      if (prev && prev.ws !== ws && prev.ws.readyState === WebSocket.OPEN) {
        try {
          prev.ws.close(4000, "replaced by newer authenticated session");
        } catch (_) {}
      }
      registeredId = idHex;
      registeredIdBytes = Buffer.from(verifiedIdBytes);
      peers.set(idHex, { ws, lastSeen: now });
      ws.isAlive = true;
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(Buffer.from([PKT_REGISTER_ACK]), { binary: true });
      }
      return;
    }

    // All other operations require completed Ed25519 challenge-response auth
    if (!registeredId || !registeredIdBytes) {
      ws.close(4001, "authentication required");
      return;
    }

    if (op === PKT_PING) {
      ws.isAlive = true;
      const entry = peers.get(registeredId);
      if (entry && entry.ws === ws) {
        entry.lastSeen = now;
      }
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(Buffer.from([PKT_PONG]), { binary: true });
      }
      return;
    }

    if (op === PKT_DATA && buf.length > 65) {
      const targetHex = buf.subarray(1, 33).toString("hex");
      const senderBytes = buf.subarray(33, 65);
      // Prevent sender_id spoofing
      if (!senderBytes.equals(registeredIdBytes)) {
        ws.close(4003, "sender_id mismatch");
        return;
      }
      const payload = buf.subarray(65);

      const selfEntry = peers.get(registeredId);
      if (selfEntry && selfEntry.ws === ws) {
        selfEntry.lastSeen = now;
      }

      const target = peers.get(targetHex);
      if (
        target &&
        target.ws.readyState === WebSocket.OPEN &&
        now - target.lastSeen < STALE_TIMEOUT_MS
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
    clearTimeout(authTimer);
    if (ws._clientIp) {
      releaseConnection(ws._clientIp);
    }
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

  // Prune stale per-IP connection tracking entries
  for (const [ip, entry] of ipState.entries()) {
    entry.connTimestamps = entry.connTimestamps.filter((ts) => now - ts < 60_000);
    if (entry.activeCount === 0 && entry.connTimestamps.length === 0) {
      ipState.delete(ip);
    }
  }
}, HEARTBEAT_INTERVAL_MS);

wss.on("close", () => {
  clearInterval(heartbeat);
});

server.listen(PORT, HOST, () => {
  console.log(`synkro-relay (WebSocket, signed-auth + rate-limit) listening on http://${HOST}:${PORT}`);
});
