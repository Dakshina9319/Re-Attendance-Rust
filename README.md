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

## Deploy Frontend to Netlify (HTTPS)

Netlify automatically serves the frontend over **HTTPS** (`https://<your-site>.netlify.app`) using [netlify.toml](netlify.toml):

1. In [Netlify](https://app.netlify.com), click **Add new site → Import an existing project** and select **`Dakshina9319/Re-Attendance-Rust`**.
2. Netlify reads `netlify.toml` automatically (`base = "frontend"`, `command = "npm run build"`, `publish = "dist"`).
3. Connect the **Rust backend** (running on a persistent server/VPS or campus machine):
   - **Recommended (same-origin proxy):** Uncomment the `/api/*` redirect in `netlify.toml` with your Rust backend's HTTPS URL (for example, a Cloudflare Tunnel or VPS domain) so session cookies work on all browsers including iOS/Safari.
   - Run the Rust backend with `CORS_ORIGIN=https://<your-site>.netlify.app` (and `COOKIE_SECURE=true` if terminating HTTPS directly).
   - Once deployed, log in as **Super Admin** to upload your `.xlsx` user database and configure **Attendance WiFi Settings**.

---

## Ownership & License

© 2026 **Texiclo - Fine Solution**. All rights reserved.
