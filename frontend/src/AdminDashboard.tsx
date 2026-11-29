import { useEffect, useState } from "react";
import { useAuth } from "./auth";
import { api, AttendanceRecord, PresentUser } from "./api";

export function AdminDashboard() {
  const { user } = useAuth();
  const [records, setRecords] = useState<AttendanceRecord[]>([]);
  const [status, setStatus] = useState<Record<string, PresentUser[]>>({});
  const [loading, setLoading] = useState(true);

  // Shrink/expanding state for research circle sections
  const [expandedCircles, setExpandedCircles] = useState<Record<string, boolean>>({});
  const [selectedDomain, setSelectedDomain] = useState<string>("ALL");

  useEffect(() => {
    Promise.all([
      api.allAttendance().then((d: any) => setRecords(d.records || [])),
      api.status().then((d: any) => {
        const s = d.present_per_circle || {};
        setStatus(s);
        // Default: expand circles that have people checked in
        const initialExp: Record<string, boolean> = {};
        Object.keys(s).forEach((c) => {
          initialExp[c] = (s[c]?.length || 0) > 0;
        });
        setExpandedCircles(initialExp);
      }),
    ]).catch(() => {
      setRecords([]);
      setStatus({});
    }).finally(() => setLoading(false));
  }, []);

  const circles = Object.keys(status).sort((a, b) => {
    const diff = (status[b]?.length || 0) - (status[a]?.length || 0);
    return diff !== 0 ? diff : a.localeCompare(b);
  });
  const totalIn = circles.reduce((sum, c) => sum + (status[c]?.length || 0), 0);

  const filteredRecords =
    selectedDomain === "ALL"
      ? records
      : records.filter(
          (r) => r.research_circle?.trim().toLowerCase() === selectedDomain.trim().toLowerCase()
        );

  const handleExport = () => {
    window.location.href = api.exportAttendance();
  };

  const toggleCircle = (circleName: string) => {
    setExpandedCircles((prev) => ({
      ...prev,
      [circleName]: !prev[circleName],
    }));
  };

  if (loading) return <p className="ast-muted">Loading attendance report…</p>;
  if (!user) return null;

  const hasGlobalAccess =
    user?.role === "super_admin" ||
    user?.role === "admin" ||
    user?.role === "manager" ||
    !!user?.research_circle?.toLowerCase().includes("management");

  return (
    <>
      <div className="ast-page-header">
        <div>
          <h1 className="ast-page-title">Attendance Report</h1>
          <p className="ast-muted" style={{ margin: "4px 0 0" }}>
            {hasGlobalAccess
              ? "Ré — Centre for Exploratory Research · Overall presence & log"
              : `${user.research_circle} · Team presence & log`}
          </p>
        </div>
        <button className="ast-btn ast-btn-primary" onClick={handleExport}>
          Export Excel (.xlsx)
        </button>
      </div>

      <div className="ast-stats-grid">
        <div className="ast-card">
          <div className="ast-stat-label">Currently Present</div>
          <div className="ast-stat-value">{totalIn}</div>
        </div>
        <div className="ast-card">
          <div className="ast-stat-label">Total Logged Events</div>
          <div className="ast-stat-value">{records.length}</div>
        </div>
      </div>

      {/* Currently Present Accordion / Expandable sections */}
      <div className="ast-card" style={{ marginBottom: "var(--ast-space-lg)" }}>
        <h3 style={{ margin: "0 0 var(--ast-space-md)", fontSize: "var(--ast-font-size-lg)" }}>
          Currently Present ({totalIn})
        </h3>
        {circles.length === 0 ? (
          <div className="ast-empty">No one is currently checked in.</div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: "var(--ast-space-sm)" }}>
            {circles.map((circle) => {
              const people = status[circle] || [];
              const isExpanded = expandedCircles[circle] !== false;
              return (
                <div key={circle} style={{ border: "1px solid var(--ast-color-border)", borderRadius: "var(--ast-radius-sm)", overflow: "hidden" }}>
                  <button
                    type="button"
                    onClick={() => toggleCircle(circle)}
                    style={{
                      width: "100%",
                      padding: "10px 14px",
                      background: "var(--ast-color-surface-subtle)",
                      fontWeight: 600,
                      fontSize: "var(--ast-font-size-sm)",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      border: "none",
                      cursor: "pointer",
                      textAlign: "left",
                    }}
                  >
                    <span>
                      {circle} ({people.length})
                    </span>
                    <span style={{ fontSize: "0.8rem", color: "var(--ast-color-text-secondary)" }}>
                      {isExpanded ? "▲ Collapse" : "▼ Expand"}
                    </span>
                  </button>

                  {isExpanded && (
                    <div className="ast-table-wrap">
                      <table className="ast-table" style={{ marginBottom: 0 }}>
                        <tbody>
                          {people.map((p) => (
                            <tr key={p.user_id}>
                              <td style={{ fontWeight: 500 }}>{p.name}</td>
                              <td><span className="ast-badge ast-badge-user">{p.role}</span></td>
                              <td className="ast-muted">{new Date(p.last_in).toLocaleString()}</td>
                            </tr>
                          ))}
                          {people.length === 0 && (
                            <tr>
                              <td colSpan={3} className="ast-muted" style={{ padding: "12px 14px" }}>
                                No active members checked in for this team.
                              </td>
                            </tr>
                          )}
                        </tbody>
                      </table>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Attendance log table (IP address removed per user request) */}
      <div className="ast-card">
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "var(--ast-space-md)", marginBottom: "var(--ast-space-md)", flexWrap: "wrap" }}>
          <h3 style={{ margin: 0, fontSize: "var(--ast-font-size-lg)" }}>
            All Attendance Records ({filteredRecords.length})
          </h3>
          {hasGlobalAccess && circles.length > 1 && (
            <select
              className="ast-input"
              style={{ width: "auto", minWidth: 220, padding: "6px 10px", fontSize: "var(--ast-font-size-sm)" }}
              value={selectedDomain}
              onChange={(e) => setSelectedDomain(e.target.value)}
              aria-label="Filter by domain"
            >
              <option value="ALL">All Domains</option>
              {circles.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
          )}
        </div>
        {filteredRecords.length === 0 ? (
          <div className="ast-empty">No records yet.</div>
        ) : (
          <>
            <div className="ast-table-wrap">
              <table className="ast-table">
                <thead>
                  <tr>
                    <th>Timestamp</th>
                    <th>User</th>
                    <th>Circle / Team</th>
                    <th>Role</th>
                    <th>Action</th>
                    <th>Status</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredRecords.slice(0, 200).map((r) => (
                    <tr key={r.id}>
                      <td>{new Date(r.timestamp).toLocaleString()}</td>
                      <td style={{ fontWeight: 500 }}>{r.name}</td>
                      <td>{r.research_circle}</td>
                      <td><span className="ast-badge ast-badge-user">{r.role}</span></td>
                      <td><span className={`ast-pill ast-pill-${r.action === "IN" ? "in" : "out"}`}>{r.action}</span></td>
                      <td><span className={`ast-badge ${r.status === "OK" ? "ast-badge-ok" : "ast-badge-rejected"}`}>{r.status}</span></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            {filteredRecords.length > 200 && (
              <p className="ast-muted" style={{ marginTop: "var(--ast-space-md)", marginBottom: 0 }}>
                Showing the 200 most recent records. Use Export Excel for the full log.
              </p>
            )}
          </>
        )}
      </div>
    </>
  );
}
