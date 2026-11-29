import { useEffect, useState } from "react";
import { useAuth } from "./auth";
import { api, AttendanceRecord } from "./api";

export function UserDashboard() {
  const { user } = useAuth();
  const [records, setRecords] = useState<AttendanceRecord[]>([]);
  const [currentStatus, setCurrentStatus] = useState<"IN" | "OUT">("OUT");
  const [loading, setLoading] = useState(true);
  const [statusMsg, setStatusMsg] = useState<{ kind: "info" | "success" | "error"; text: string } | null>(null);
  const [acting, setActing] = useState<"IN" | "OUT" | null>(null);
  const [pendingAction, setPendingAction] = useState<"IN" | "OUT" | null>(null);
  const [verifyPassword, setVerifyPassword] = useState("");
  const [wifiName, setWifiName] = useState("KI Re WiFi");
  const [wifiGateEnabled, setWifiGateEnabled] = useState(true);

  // Active session timer (how long they have been checked in at Ré)
  const [elapsedSeconds, setElapsedSeconds] = useState<number>(0);

  const load = () =>
    api.myAttendance()
      .then((data: any) => {
        const recs = data.records || [];
        setRecords(recs);
        if (data.wifi_name) setWifiName(data.wifi_name);
        if (typeof data.wifi_gate_enabled === "boolean") setWifiGateEnabled(data.wifi_gate_enabled);
        const status = data.current_status || (recs[0]?.action ?? "OUT");
        setCurrentStatus(status);
        if (status === "IN" && recs[0]?.timestamp) {
          const inTime = new Date(recs[0].timestamp).getTime();
          const now = Date.now();
          setElapsedSeconds(Math.max(0, Math.floor((now - inTime) / 1000)));
        } else {
          setElapsedSeconds(0);
        }
      })
      .catch(() => setRecords([]))
      .finally(() => setLoading(false));

  useEffect(() => {
    load();
  }, []);

  // Live timer tick when user is checked IN
  useEffect(() => {
    if (currentStatus !== "IN") return;
    const interval = setInterval(() => {
      setElapsedSeconds((prev) => prev + 1);
    }, 1000);
    return () => clearInterval(interval);
  }, [currentStatus]);

  const formatTimer = (totalSec: number) => {
    const hours = Math.floor(totalSec / 3600);
    const minutes = Math.floor((totalSec % 3600) / 60);
    const seconds = totalSec % 60;
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${pad(hours)}:${pad(minutes)}:${pad(seconds)}`;
  };

  const handleAction = (action: "IN" | "OUT") => {
    setStatusMsg(null);
    setVerifyPassword("");
    setPendingAction(action);
  };

  const handleConfirmAction = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pendingAction) return;
    if (!verifyPassword.trim()) {
      setStatusMsg({ kind: "error", text: "Password is required to confirm attendance." });
      return;
    }
    const action = pendingAction;
    const password = verifyPassword;
    setPendingAction(null);
    setVerifyPassword("");
    setActing(action);
    try {
      await api.attendance(action, password);
      setStatusMsg({
        kind: "success",
        text: `Identity verified! Successfully checked ${action === "IN" ? "IN" : "OUT"}.`,
      });
      await load();
    } catch (err: any) {
      if (err.status === 429) {
        setStatusMsg({ kind: "error", text: err.body?.error || "Cooldown active — please wait before marking again." });
      } else if (err.status === 401) {
        setStatusMsg({ kind: "error", text: err.body?.error || "Incorrect password. Attendance not recorded." });
      } else if (err.status === 403) {
        setStatusMsg({ kind: "error", text: err.body?.error || `${wifiName} is required to check in and check out.` });
      } else if (err.status === 409) {
        setStatusMsg({ kind: "error", text: err.body?.error || "Invalid check-in / check-out sequence." });
      } else {
        setStatusMsg({ kind: "error", text: err.message || "Something went wrong." });
      }
    } finally {
      setActing(null);
    }
  };

  if (loading) return <p className="ast-muted">Loading attendance…</p>;
  if (!user) return null;

  const canCheckIn = currentStatus === "OUT";
  const canCheckOut = currentStatus === "IN";

  return (
    <>
      <div className="ast-page-header">
        <div>
          <h1 className="ast-page-title">Give Attendance</h1>
          <p className="ast-muted" style={{ margin: "4px 0 0" }}>
            {user.research_circle} ·{" "}
            {wifiGateEnabled
              ? `Identity Passcode & ${wifiName} required to check in and check out`
              : "Identity Passcode required to check in and check out (WiFi gate disabled)"}
          </p>
        </div>
        <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
          {currentStatus === "IN" && (
            <span style={{ fontSize: "0.85rem", fontWeight: 700, color: "var(--ast-color-success)", background: "#e7f6ea", padding: "4px 10px", borderRadius: "999px" }}>
              ⏱ Time in Ré: {formatTimer(elapsedSeconds)}
            </span>
          )}
          <span className={`ast-pill ${currentStatus === "IN" ? "ast-pill-in" : "ast-pill-out"}`}>
            Currently {currentStatus}
          </span>
        </div>
      </div>

      {/* Live notification timer card if currently checked IN */}
      {currentStatus === "IN" && (
        <div className="ast-alert ast-alert-success" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: "8px" }}>
          <div>
            <strong>🟢 You are currently checked IN at Ré</strong>
            <div style={{ fontSize: "0.82rem", marginTop: "2px", opacity: 0.9 }}>
              Session elapsed time: {formatTimer(elapsedSeconds)}
            </div>
          </div>
          <span style={{ fontSize: "1.1rem", fontFamily: "monospace", fontWeight: 700 }}>
            {formatTimer(elapsedSeconds)}
          </span>
        </div>
      )}

      {/* Hero Action Buttons */}
      <div className="ast-action-grid">
        <button
          className="ast-action-btn in"
          disabled={!canCheckIn || acting !== null}
          onClick={() => handleAction("IN")}
        >
          <span className="ast-action-btn-title">
            {acting === "IN" ? "Verifying & Checking IN…" : "Check IN"}
          </span>
          <span className="ast-action-btn-sub">
            {canCheckIn ? "🔒 Authenticate to arrive" : "Already checked in"}
          </span>
        </button>

        <button
          className="ast-action-btn out"
          disabled={!canCheckOut || acting !== null}
          onClick={() => handleAction("OUT")}
        >
          <span className="ast-action-btn-title">
            {acting === "OUT" ? "Verifying & Checking OUT…" : "Check OUT"}
          </span>
          <span className="ast-action-btn-sub">
            {canCheckOut ? "🔒 Authenticate to depart" : "Check in first"}
          </span>
        </button>
      </div>

      {statusMsg && (
        <div className={`ast-alert ast-alert-${statusMsg.kind}`}>
          {statusMsg.text}
        </div>
      )}

      {/* Attendance History (IP address removed per user request) */}
      <div className="ast-card">
        <h3 style={{ margin: "0 0 var(--ast-space-md)", fontSize: "var(--ast-font-size-lg)" }}>
          Your Attendance History
        </h3>
        {records.length === 0 ? (
          <div className="ast-empty">No records yet. Check IN when you arrive at Ré.</div>
        ) : (
          <div className="ast-table-wrap">
            <table className="ast-table">
              <thead>
                <tr>
                  <th>Timestamp</th>
                  <th>Action</th>
                  <th>Status</th>
                </tr>
              </thead>
              <tbody>
                {records.slice(0, 50).map((r) => (
                  <tr key={r.id}>
                    <td>{new Date(r.timestamp).toLocaleString()}</td>
                    <td><span className={`ast-pill ast-pill-${r.action === "IN" ? "in" : "out"}`}>{r.action}</span></td>
                    <td><span className={`ast-badge ${r.status === "OK" ? "ast-badge-ok" : "ast-badge-rejected"}`}>{r.status}</span></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      <div style={{ marginTop: "var(--ast-space-lg)", textAlign: "center", fontSize: "0.75rem", color: "var(--ast-color-text-secondary)", opacity: 0.65, userSelect: "none" }}>
        Texiclo - Fine Solution
      </div>

      {pendingAction && (
        <div className="ast-modal-backdrop" onClick={() => setPendingAction(null)}>
          <div className="ast-modal" onClick={(e) => e.stopPropagation()} role="dialog" aria-label="Identity Verification">
            <h3 style={{ margin: "0 0 6px", fontSize: "1.05rem" }}>
              Confirm Check {pendingAction}
            </h3>
            <p className="ast-muted" style={{ margin: "0 0 var(--ast-space-md)" }}>
              Enter your account password for <strong>{user.email}</strong>
            </p>
            <form onSubmit={handleConfirmAction}>
              <div className="ast-field">
                <label htmlFor="verifyPw">Password</label>
                <input
                  id="verifyPw"
                  type="password"
                  className="ast-input"
                  value={verifyPassword}
                  onChange={(e) => setVerifyPassword(e.target.value)}
                  autoFocus
                  required
                />
              </div>
              <div style={{ display: "flex", justifyContent: "flex-end", gap: "var(--ast-space-sm)" }}>
                <button
                  type="button"
                  className="ast-btn ast-btn-outline ast-btn-sm"
                  onClick={() => setPendingAction(null)}
                >
                  Cancel
                </button>
                <button type="submit" className="ast-btn ast-btn-primary ast-btn-sm">
                  Confirm {pendingAction}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </>
  );
}
