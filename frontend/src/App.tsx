import { useState } from "react";
import { AuthProvider, useAuth } from "./auth";
import { LoginPage } from "./LoginPage";
import { UserDashboard } from "./UserDashboard";
import { AdminDashboard } from "./AdminDashboard";
import { SuperAdminDashboard } from "./SuperAdminDashboard";

type Tab = "attendance" | "report" | "super_admin";

function getInitials(name: string) {
  return name
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((p) => p[0]?.toUpperCase() || "")
    .join("") || "U";
}

function App() {
  const { user, loading, logout, isAdmin, isSuperAdmin } = useAuth();
  // "Give Attendance" is always first place (default landing view for all users)
  const [tab, setTab] = useState<Tab>("attendance");
  const [showProfile, setShowProfile] = useState(false);

  if (loading) {
    return (
      <div className="ast-auth-wrap">
        <p className="ast-muted">Loading Ré Attendance Portal…</p>
      </div>
    );
  }

  if (!user) return <LoginPage />;

  return (
    <div className="ast-shell">
      <aside className="ast-sidebar">
        <div>
          <div className="ast-brand">
            <div className="ast-brand-mark">Ré</div>
            <div>
              <div className="ast-brand-name">Ré Portal</div>
              <div className="ast-brand-sub">KCT Exploratory Research</div>
            </div>
          </div>

          <nav className="ast-nav" aria-label="Main navigation">
            {/* 1. Give Attendance in first place */}
            <button
              type="button"
              className={`ast-nav-item ${tab === "attendance" ? "active" : ""}`}
              onClick={() => setTab("attendance")}
            >
              Give Attendance
            </button>

            {/* 2. Attendance Report (Admin & Super Admin) */}
            {isAdmin() && (
              <button
                type="button"
                className={`ast-nav-item ${tab === "report" ? "active" : ""}`}
                onClick={() => setTab("report")}
              >
                Attendance Report
              </button>
            )}

            {/* 3. Super Admin Management tab */}
            {isSuperAdmin() && (
              <button
                type="button"
                className={`ast-nav-item ${tab === "super_admin" ? "active" : ""}`}
                onClick={() => setTab("super_admin")}
              >
                Super Admin
              </button>
            )}
          </nav>
        </div>

        <div className="ast-sidebar-footer">
          <button
            type="button"
            className="ast-user-meta-btn"
            onClick={() => setShowProfile(true)}
            title="View profile"
          >
            <div className="ast-avatar">{getInitials(user.name)}</div>
            <div style={{ minWidth: 0 }}>
              <div className="ast-user-name" style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {user.name}
              </div>
              <div className="ast-user-sub">
                <span className={`ast-badge ${isSuperAdmin() || isAdmin() ? "ast-badge-admin" : "ast-badge-user"}`}>
                  {user.role}
                </span>
              </div>
            </div>
          </button>
          <button
            type="button"
            className="ast-btn ast-btn-outline ast-btn-sm"
            onClick={logout}
          >
            Sign out
          </button>
        </div>
      </aside>

      {showProfile && (
        <div className="ast-modal-backdrop" onClick={() => setShowProfile(false)}>
          <div className="ast-modal" onClick={(e) => e.stopPropagation()} role="dialog" aria-label="User Profile">
            <div style={{ display: "flex", alignItems: "center", gap: 12, marginBottom: "var(--ast-space-md)" }}>
              <div className="ast-avatar" style={{ width: 44, height: 44, fontSize: "1rem" }}>
                {getInitials(user.name)}
              </div>
              <div>
                <div style={{ fontWeight: 700, fontSize: "1.05rem" }}>{user.name}</div>
                <span className={`ast-badge ${isSuperAdmin() || isAdmin() ? "ast-badge-admin" : "ast-badge-user"}`}>
                  {user.role}
                </span>
              </div>
            </div>

            <div style={{ marginBottom: "var(--ast-space-md)" }}>
              <div className="ast-profile-row">
                <span className="ast-muted">User ID</span>
                <span style={{ fontWeight: 600 }}>{user.id}</span>
              </div>
              <div className="ast-profile-row">
                <span className="ast-muted">Email</span>
                <span style={{ fontWeight: 500, wordBreak: "break-all", textAlign: "right" }}>{user.email}</span>
              </div>
              <div className="ast-profile-row">
                <span className="ast-muted">Domain / Circle</span>
                <span style={{ fontWeight: 600, textAlign: "right" }}>{user.research_circle || "—"}</span>
              </div>
              <div className="ast-profile-row">
                <span className="ast-muted">Report Access</span>
                <span style={{ fontWeight: 600, textAlign: "right" }}>
                  {isSuperAdmin() || user.role === "manager" || (isAdmin() && user.research_circle.toLowerCase().includes("management"))
                    ? "Overall (All Teams)"
                    : isAdmin()
                    ? `${user.research_circle} Only`
                    : "Personal Only"}
                </span>
              </div>
            </div>

            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "var(--ast-space-sm)" }}>
              <span style={{ fontSize: "0.72rem", color: "var(--ast-color-text-secondary)", opacity: 0.75, letterSpacing: "0.02em" }}>
                Texiclo - Fine Solution
              </span>
              <div style={{ display: "flex", gap: "var(--ast-space-sm)" }}>
                <button
                  type="button"
                  className="ast-btn ast-btn-outline ast-btn-sm"
                  onClick={() => setShowProfile(false)}
                >
                  Close
                </button>
                <button
                  type="button"
                  className="ast-btn ast-btn-primary ast-btn-sm"
                  onClick={logout}
                >
                  Sign out
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      <main className="ast-main">
        <div className="ast-main-inner">
          {tab === "super_admin" && isSuperAdmin() ? (
            <SuperAdminDashboard />
          ) : tab === "report" && isAdmin() ? (
            <AdminDashboard />
          ) : (
            <UserDashboard />
          )}
        </div>
      </main>
    </div>
  );
}

export default function Main() {
  return (
    <AuthProvider>
      <App />
    </AuthProvider>
  );
}
