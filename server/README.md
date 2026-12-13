# SYNKRO Cloud Relay (`server/`)

Zero-trust WebSocket relay for SYNKRO online connectivity.  
It only forwards opaque, end-to-end mTLS 1.3 encrypted QUIC datagrams between registered `DeviceId`s — the server never has access to keys, certificates, or plaintext payloads.

## Deploy on Render (Recommended)

1. Push this `server/` folder to a GitHub repository (or connect your full SYNKRO repo and set **Root Directory** to `server`).
2. In Render, click **New + -> Web Service** (or **Blueprint** using `render.yaml`).
3. Configure:
   - **Runtime**: `Node`
   - **Build Command**: `npm install`
   - **Start Command**: `npm start`
   - **Health Check Path**: `/health`
4. Once deployed, copy your Render URL (for example: `https://synkro-relay.onrender.com`) and enter it in SYNKRO's **Relay Server** setting on both Linux and Android (either `wss://synkro-relay.onrender.com` or `https://synkro-relay.onrender.com`).

> **Note on Vercel:** Vercel serverless functions do not support persistent WebSocket servers or raw UDP sockets. Use **Render** (free tier works) for the WebSocket relay.

## Run Locally

```bash
cd server
npm install
npm start
```

Verify health:

```bash
curl http://localhost:10000/health
```
