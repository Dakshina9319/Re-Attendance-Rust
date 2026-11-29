/// <reference types="vite/client" />

export type User = {
  id: string;
  name: string;
  email: string;
  role: string;
  research_circle: string;
  active?: boolean;
};

export type AttendanceRecord = {
  id: number | string;
  timestamp: string;
  user_id: string;
  name: string;
  role: string;
  research_circle: string;
  action: "IN" | "OUT";
  ip_address: string;
  status: string;
};

export type PresentUser = {
  user_id: string;
  name: string;
  role: string;
  last_in: string;
};

export type StatusResponse = {
  present_per_circle: Record<string, PresentUser[]>;
};

export type ConfigResponse = {
  wifi_gate_enabled: boolean;
  wifi_name: string;
  wifi_subnets: string[];
  detected_subnet?: string;
  circles: string[];
  roles: string[];
};

const API_BASE = import.meta.env.VITE_API_BASE || "/api";

async function request<T = any>(path: string, opts: RequestInit = {}): Promise<T> {
  const res = await fetch(`${API_BASE}${path}`, {
    headers: {
      "Content-Type": "application/json",
      ...opts.headers,
    },
    credentials: "include",
    ...opts,
  });

  if (res.status === 401 || res.status === 403) {
    const body = (await res.json().catch(() => ({}))) as { error?: string };
    const err: any = new Error(body.error || `HTTP ${res.status}`);
    err.status = res.status;
    err.body = body;
    throw err;
  }

  if (!res.ok) {
    const body = (await res.json().catch(() => ({}))) as { error?: string };
    const err: any = new Error(body.error || `HTTP ${res.status}`);
    err.status = res.status;
    err.body = body;
    throw err;
  }

  if (res.status === 204) return null as T;
  return res.json();
}

export const api = {
  login: (username: string, password: string) =>
    request("/auth/login", {
      method: "POST",
      body: JSON.stringify({ username, password }),
    }),
  logout: () => request("/auth/logout", { method: "POST" }),
  me: () => request("/me"),
  changePassword: (old_password: string, new_password: string) =>
    request("/auth/change-password", {
      method: "POST",
      body: JSON.stringify({ old_password, new_password }),
    }),
  attendance: (action: "IN" | "OUT", password: string) =>
    request("/attendance", {
      method: "POST",
      body: JSON.stringify({ action, password }),
    }),
  myAttendance: () => request<{ records: AttendanceRecord[]; current_status?: "IN" | "OUT"; wifi_name?: string; wifi_gate_enabled?: boolean }>("/attendance/my"),
  allAttendance: () => request<{ records: AttendanceRecord[] }>("/attendance/all"),
  exportAttendance: () => `${API_BASE}/attendance/export`,
  status: () => request<StatusResponse>("/attendance/status"),

  // Management & Config
  getConfig: () => request<ConfigResponse>("/config"),
  toggleWifi: (payload: boolean | { enabled?: boolean; wifi_name?: string; wifi_subnets?: string[] }) =>
    request("/config/wifi", {
      method: "POST",
      body: JSON.stringify(typeof payload === "boolean" ? { enabled: payload } : payload),
    }),
  getUsers: () => request<{ users: User[] }>("/users"),
  importUsers: async (file: File) => {
    const res = await fetch(`${API_BASE}/users/import`, {
      method: "POST",
      headers: { "Content-Type": "application/octet-stream" },
      credentials: "include",
      body: file,
    });
    const body = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(body.error || `HTTP ${res.status}`);
    return body as { ok: boolean; added: number; updated: number; skipped: number; total: number };
  },
  addUser: (userData: Partial<User> & { password?: string }) =>
    request("/users", {
      method: "POST",
      body: JSON.stringify(userData),
    }),
  editUser: (uid: string, userData: Partial<User>) =>
    request(`/users/${encodeURIComponent(uid)}`, {
      method: "PATCH",
      body: JSON.stringify(userData),
    }),
  deactivateUser: (uid: string) =>
    request(`/users/${encodeURIComponent(uid)}`, {
      method: "DELETE",
    }),
  adminResetPassword: (uid: string, password?: string) =>
    request(`/users/${encodeURIComponent(uid)}/reset-password`, {
      method: "POST",
      body: JSON.stringify({ password }),
    }),
  getCaptcha: () => request<{ token: string; svg: string }>("/auth/captcha"),
  forgotPassword: (data: {
    username: string;
    new_password: string;
    captcha_token: string;
    captcha_answer: string;
  }) =>
    request("/auth/forgot-password", {
      method: "POST",
      body: JSON.stringify(data),
    }),
};
