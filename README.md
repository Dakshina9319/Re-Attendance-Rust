# Ré Attendance Portal (Rust + React)

**Owned & Developed by [Texiclo - Fine Solution](https://github.com/Dakshina9319/Re-Attendance-Rust)**

WiFi-gated attendance check-in/check-out and domain-scoped reporting portal built for **Ré — Centre for Exploratory Research** (Kumaraguru Institutions, KCT, Coimbatore).

---

## Stack

- **Backend:** Rust (`axum`, `tokio`, `bcrypt`, `umya-spreadsheet`, `tower-cookies`, `tower-http`)
- **Frontend:** React 18 + TypeScript + Vite
- **Storage:** Local Excel workbook (`attendance.xlsx`) with in-memory `Mutex` synchronization

---

## Quick Start

### 1. Run the Rust Backend
```bash
cargo run
```
On first run, if `attendance.xlsx` does not exist, the backend creates it with `Attendance`, `Audit`, `Users`, and `Config` sheets and seeds initial accounts. Super Admin can configure the allowed **WiFi Name** and **Network** directly from the **Super Admin Portal** without editing code or restarting.

### 2. Run the Frontend
```bash
cd frontend
npm install
npm run dev -- --host 0.0.0.0 --port 5173
```

### 3. Build & Test
```bash
cargo test
cd frontend && npm run build
```

---

## Environment Variables (Backend)

| Variable | Default | Description |
| :--- | :--- | :--- |
| `PORT` | `5000` | HTTP listen port |
| `EXCEL_PATH` | `./attendance.xlsx` | Path to workbook file |
| `WIFI_SUBNET` | Local room network | Fallback allowed CIDRs if not yet configured in Super Admin Portal |
| `CORS_ORIGIN` | `https://localhost:5173,http://localhost:5173` | Comma-separated allowed browser origins |
| `COOKIE_SECURE` | `false` | Set `true` when serving backend directly over HTTPS |
| `SESSION_IDLE_MINUTES` | `15` | Session idle timeout |
| `COOLDOWN_SECONDS` | `60` | Minimum wait between Check IN and Check OUT |

---

## Dynamic WiFi Configuration (Super Admin Portal)

In **Super Admin → Attendance WiFi Settings**, Super Admin can:
- Toggle the WiFi attendance gate on/off (backup mode).
- Set the **Allowed WiFi Name** shown to members (e.g. `KI Re WiFi` or any team/lab WiFi name).
- Configure allowed networks via **Use My Current WiFi**, **Campus / Private LAN Preset**, or custom CIDRs — persisted in the `Config` sheet (`wifi_gate_enabled`, `wifi_name`, `wifi_subnets`).

---

## Excel User Database Schema (`POST /users/import`)

Super Admin can upload an `.xlsx` file from **Super Admin → Upload User Database (.xlsx)**. Reads the `Users` sheet (or the first sheet) with case-insensitive headers:

| Column | Required | Accepted Headers | Notes / Default |
| :--- | :--- | :--- | :--- |
| Email | Yes | `email`, `college_email`, `mail` | Lowercased; rows missing email/name are skipped |
| Name | Yes | `name`, `full_name` | Full name |
| User ID | No | `id`, `user_id`, `roll`, `roll_no` | Auto-generated if blank |
| Role | No | `role` | `super_admin`, `manager`, `lead`, `mentor`, `research associate`, `research intern`, `member` (default: `research intern`) |
| Domain | No | `research_circle`, `circle`, `domain`, `team` | Research circle / team name |
| Active | No | `active`, `status` | `True` / `False` (default: `True`) |
| Password | No | `password` or `password_hash` | Plain password is bcrypt-hashed (default: `Re@2026`); `$2...` hashes are preserved |

---

## 24/7 Cloud Deployment (Rust Backend + Netlify HTTPS Frontend)

To run **24/7** with **Netlify (HTTPS)** for the frontend and **Render / Railway / Fly.io** for the Rust backend:

### 1. Deploy the Rust Backend (24/7 via `Dockerfile` + Firebase Firestore)
1. In [Firebase Console](https://console.firebase.google.com), create a project → **Firestore Database → Create database** (Production mode, rules can stay locked since the backend authenticates via Service Account).
2. Go to **Project Settings → Service accounts → Generate new private key** to download the JSON key.
3. On Render/Railway/Fly.io, create a Web Service from `Dakshina9319/Re-Attendance-Rust` using [Dockerfile](Dockerfile) (Docker runtime).
4. Set environment variables on the backend service:
   - `FIREBASE_SERVICE_ACCOUNT_JSON` = *(paste the full JSON key)*
   - `CORS_ORIGIN=https://<your-site>.netlify.app`
   - `COOKIE_SECURE=true`
5. Copy your HTTPS backend URL (e.g. `https://re-attendance-api.onrender.com`).

### 2. Deploy Frontend to Netlify (HTTPS)
1. In [Netlify](https://app.netlify.com), import **`Dakshina9319/Re-Attendance-Rust`** (Netlify auto-reads [netlify.toml](netlify.toml)).
2. Uncomment the `/api/*` redirect in [netlify.toml](netlify.toml) and set `to = "https://<your-backend-url>/:splat"` so `/api/*` proxies same-origin (ensures `SameSite=Lax` login cookies work on all browsers including iOS/Safari).
3. Log in as **Super Admin** on your Netlify HTTPS URL, upload your `.xlsx` user database in **Upload User Database (.xlsx)**, and configure **Attendance WiFi Settings**.

---

## Ownership & License

© 2026 **Texiclo - Fine Solution**. All rights reserved.
