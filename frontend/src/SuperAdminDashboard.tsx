import { useEffect, useState } from "react";
import { api, User, ConfigResponse } from "./api";

export function SuperAdminDashboard() {
  const [users, setUsers] = useState<User[]>([]);
  const [config, setConfig] = useState<ConfigResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [statusMsg, setStatusMsg] = useState<{ kind: "success" | "error"; text: string } | null>(null);

  // New user form state
  const [newEmail, setNewEmail] = useState("");
  const [newName, setNewName] = useState("");
  const [newRole, setNewRole] = useState("research intern");
  const [newCircle, setNewCircle] = useState("");
  const [newPassword, setNewPassword] = useState("Re@2026");
  const [customTeam, setCustomTeam] = useState("");

  // Edit modal / inline edit state
  const [editingUid, setEditingUid] = useState<string | null>(null);
  const [editRole, setEditRole] = useState("");
  const [editCircle, setEditCircle] = useState("");
  const [search, setSearch] = useState("");
  const [importFile, setImportFile] = useState<File | null>(null);
  const [importing, setImporting] = useState(false);
  const [wifiNameInput, setWifiNameInput] = useState("KI Re WiFi");
  const [wifiSubnetsInput, setWifiSubnetsInput] = useState("");
  const [savingWifi, setSavingWifi] = useState(false);

  const refresh = async () => {
    try {
      const [uRes, cRes] = await Promise.all([api.getUsers(), api.getConfig()]);
      setUsers(uRes.users || []);
      setConfig(cRes);
      if (cRes.wifi_name) setWifiNameInput(cRes.wifi_name);
      if (cRes.wifi_subnets?.length) setWifiSubnetsInput(cRes.wifi_subnets.join(", "));
      if (cRes.circles?.length && !newCircle) {
        setNewCircle(cRes.circles[0]);
      }
    } catch (e: any) {
      setStatusMsg({ kind: "error", text: e.message || "Failed to load management data." });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    refresh();
  }, []);

  const handleToggleWifi = async () => {
    if (!config) return;
    const target = !config.wifi_gate_enabled;
    try {
      const res: any = await api.toggleWifi({ enabled: target });
      setConfig({ ...config, wifi_gate_enabled: res.wifi_gate_enabled ?? target });
      setStatusMsg({
        kind: "success",
        text: `WiFi attendance gate is now ${target ? `ENABLED (${wifiNameInput})` : "DISABLED (any network allowed)"}.`,
      });
    } catch (e: any) {
      setStatusMsg({ kind: "error", text: e.message || "Failed to toggle WiFi gate." });
    }
  };

  const handleSaveWifiSettings = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!wifiNameInput.trim()) {
      setStatusMsg({ kind: "error", text: "Please enter a WiFi name." });
      return;
    }
    const subnets = wifiSubnetsInput
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    setSavingWifi(true);
    try {
      const res: any = await api.toggleWifi({
        wifi_name: wifiNameInput.trim(),
        wifi_subnets: subnets,
      });
      if (config) {
        setConfig({
          ...config,
          wifi_name: res.wifi_name,
          wifi_subnets: res.wifi_subnets,
          wifi_gate_enabled: res.wifi_gate_enabled,
        });
      }
      setStatusMsg({
        kind: "success",
        text: `Saved WiFi settings: "${res.wifi_name}" (${(res.wifi_subnets || []).join(", ") || "default"}).`,
      });
    } catch (e: any) {
      setStatusMsg({ kind: "error", text: e.message || "Failed to save WiFi settings." });
    } finally {
      setSavingWifi(false);
    }
  };

  const handleAddUser = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newEmail.trim() || !newName.trim()) {
      setStatusMsg({ kind: "error", text: "Name and email are required." });
      return;
    }
    const finalCircle = customTeam.trim() ? customTeam.trim() : newCircle;
    try {
      await api.addUser({
        email: newEmail.trim().toLowerCase(),
        name: newName.trim(),
        role: newRole,
        research_circle: finalCircle,
        password: newPassword || "Re@2026",
      });
      setStatusMsg({ kind: "success", text: `Added member ${newName.trim()} (${newRole}) to ${finalCircle}.` });
      setNewEmail("");
      setNewName("");
      setCustomTeam("");
      refresh();
    } catch (e: any) {
      setStatusMsg({ kind: "error", text: e.message || "Failed to add member." });
    }
  };

  const handleSaveEdit = async (uid: string) => {
    try {
      await api.editUser(uid, {
        role: editRole,
        research_circle: editCircle,
      });
      setStatusMsg({ kind: "success", text: "Member updated successfully." });
      setEditingUid(null);
      refresh();
    } catch (e: any) {
      setStatusMsg({ kind: "error", text: e.message || "Failed to update member." });
    }
  };

  const handleResetPassword = async (uid: string, name: string) => {
    if (!confirm(`Reset password for ${name} to default 'Re@2026'?`)) return;
    try {
      await api.adminResetPassword(uid, "Re@2026");
      setStatusMsg({ kind: "success", text: `Password for ${name} reset to 'Re@2026'.` });
    } catch (e: any) {
      setStatusMsg({ kind: "error", text: e.message || "Failed to reset password." });
    }
  };

  const handleImportUsers = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!importFile) {
      setStatusMsg({ kind: "error", text: "Please choose an .xlsx file first." });
      return;
    }
    setImporting(true);
    try {
      const res = await api.importUsers(importFile);
      setStatusMsg({
        kind: "success",
        text: `Database imported: ${res.added} added, ${res.updated} updated, ${res.skipped} skipped (total ${res.total} users).`,
      });
      setImportFile(null);
      refresh();
    } catch (err: any) {
      setStatusMsg({ kind: "error", text: err.message || "Failed to import user database." });
    } finally {
      setImporting(false);
    }
  };

  const handleToggleActive = async (user: User) => {
    const isDeactivating = user.active !== false;
    const actionText = isDeactivating ? "deactivate" : "reactivate";
    if (!confirm(`Are you sure you want to ${actionText} ${user.name}?`)) return;
    try {
      if (isDeactivating) {
        await api.deactivateUser(user.id);
      } else {
        await api.editUser(user.id, { active: true });
      }
      setStatusMsg({ kind: "success", text: `User ${user.name} ${actionText}d.` });
      refresh();
    } catch (e: any) {
      setStatusMsg({ kind: "error", text: e.message || `Failed to ${actionText} user.` });
    }
  };

  const filteredUsers = users.filter((u) => {
    const q = search.toLowerCase();
    return (
      (u.name || "").toLowerCase().includes(q) ||
      (u.email || "").toLowerCase().includes(q) ||
      (u.id || "").toLowerCase().includes(q) ||
      (u.research_circle || "").toLowerCase().includes(q) ||
      (u.role || "").toLowerCase().includes(q)
    );
  });

  if (loading) return <p className="ast-muted">Loading management portal…</p>;

  return (
    <>
      <div className="ast-page-header">
        <div>
          <h1 className="ast-page-title">Super Admin Portal</h1>
          <p className="ast-muted" style={{ margin: "4px 0 0" }}>
            Full system control · WiFi gate switch · Team &amp; Member roster management
          </p>
        </div>
        <span className="ast-badge ast-badge-admin" style={{ padding: "6px 12px", fontSize: "0.85rem" }}>
          Super Admin Privileges
        </span>
      </div>

      {statusMsg && (
        <div className={`ast-alert ast-alert-${statusMsg.kind}`}>
          {statusMsg.text}
        </div>
      )}

      {/* WiFi Gate & Network Configuration Card */}
      <div className="ast-card" style={{ marginBottom: "var(--ast-space-lg)" }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: "12px", marginBottom: "var(--ast-space-md)" }}>
          <div>
            <h3 style={{ margin: "0 0 4px", fontSize: "1.1rem" }}>
              Attendance WiFi Settings ({config?.wifi_name || wifiNameInput})
            </h3>
            <p className="ast-muted" style={{ margin: 0 }}>
              {config?.wifi_gate_enabled
                ? `Active: Only devices connected to ${config?.wifi_name || wifiNameInput} can check in/out.`
                : "Disabled: Backup mode enabled — members can mark attendance from any network."}
            </p>
          </div>
          <button
            type="button"
            className={`ast-btn ${config?.wifi_gate_enabled ? "ast-btn-danger" : "ast-btn-success"}`}
            onClick={handleToggleWifi}
          >
            {config?.wifi_gate_enabled ? "Disable WiFi Gate (Backup Mode)" : "Enable WiFi Gate"}
          </button>
        </div>

        <form onSubmit={handleSaveWifiSettings} style={{ borderTop: "1px solid var(--ast-color-border)", paddingTop: "var(--ast-space-md)" }}>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: "12px" }}>
            <div className="ast-field" style={{ marginBottom: 0 }}>
              <label htmlFor="wifiNameInput">Allowed WiFi Name (shown to members)</label>
              <input
                id="wifiNameInput"
                className="ast-input"
                placeholder="e.g. KI Re WiFi"
                value={wifiNameInput}
                onChange={(e) => setWifiNameInput(e.target.value)}
                required
              />
            </div>
            <div className="ast-field" style={{ marginBottom: 0 }}>
              <label htmlFor="wifiSubnetsInput">Allowed Network CIDRs (comma-separated)</label>
              <input
                id="wifiSubnetsInput"
                className="ast-input"
                placeholder="e.g. 10.1.1.0/24"
                value={wifiSubnetsInput}
                onChange={(e) => setWifiSubnetsInput(e.target.value)}
              />
            </div>
          </div>

          <div style={{ display: "flex", gap: "8px", flexWrap: "wrap", alignItems: "center", marginTop: "12px" }}>
            <button type="submit" className="ast-btn ast-btn-primary ast-btn-sm" disabled={savingWifi}>
              {savingWifi ? "Saving…" : "Save WiFi Settings"}
            </button>
            {config?.detected_subnet && (
              <button
                type="button"
                className="ast-btn ast-btn-outline ast-btn-sm"
                onClick={() => setWifiSubnetsInput(config.detected_subnet || "")}
              >
                Use My Current WiFi
              </button>
            )}
            <button
              type="button"
              className="ast-btn ast-btn-outline ast-btn-sm"
              onClick={() => setWifiSubnetsInput("10.0.0.0/8, 192.168.0.0/16")}
            >
              Campus / Private LAN Preset
            </button>
          </div>
        </form>
      </div>

      {/* Upload User Database (.xlsx) Card */}
      <div className="ast-card" style={{ marginBottom: "var(--ast-space-lg)" }}>
        <h3 style={{ margin: "0 0 6px", fontSize: "1.1rem" }}>
          Upload User Database (.xlsx)
        </h3>
        <p className="ast-muted" style={{ margin: "0 0 12px" }}>
          Upload an Excel workbook (<code>Users</code> sheet or first sheet) to extract and upsert member accounts.
          Required columns: <strong>email</strong>, <strong>name</strong>.
          Optional: <strong>id</strong>, <strong>role</strong> (<code>super_admin</code>, <code>manager</code>, <code>lead</code>, <code>mentor</code>, <code>research associate</code>, <code>research intern</code>, <code>member</code>), <strong>research_circle</strong>, <strong>active</strong> (<code>True</code>/<code>False</code>), <strong>password</strong> (defaults to <code>Re@2026</code>) or <strong>password_hash</strong>.
        </p>
        <form onSubmit={handleImportUsers} style={{ display: "flex", gap: "10px", alignItems: "center", flexWrap: "wrap" }}>
          <input
            type="file"
            accept=".xlsx"
            onChange={(e) => setImportFile(e.target.files?.[0] || null)}
          />
          <button type="submit" className="ast-btn ast-btn-primary ast-btn-sm" disabled={importing || !importFile}>
            {importing ? "Importing…" : "Upload & Extract Users"}
          </button>
        </form>
      </div>

      {/* Add New Member Form */}
      <div className="ast-card" style={{ marginBottom: "var(--ast-space-lg)" }}>
        <h3 style={{ margin: "0 0 var(--ast-space-md)", fontSize: "1.1rem" }}>
          Add Member / Team
        </h3>
        <form onSubmit={handleAddUser}>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(200px, 1fr))", gap: "12px" }}>
            <div className="ast-field">
              <label>Full Name</label>
              <input
                className="ast-input"
                placeholder="e.g. John Doe"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                required
              />
            </div>
            <div className="ast-field">
              <label>College Email</label>
              <input
                type="email"
                className="ast-input"
                placeholder="e.g. user.24cs@kct.ac.in"
                value={newEmail}
                onChange={(e) => setNewEmail(e.target.value)}
                required
              />
            </div>
            <div className="ast-field">
              <label>Role</label>
              <select
                className="ast-input"
                value={newRole}
                onChange={(e) => setNewRole(e.target.value)}
              >
                <option value="research intern">Research Intern</option>
                <option value="research associate">Research Associate</option>
                <option value="lead">Lead</option>
                <option value="mentor">Mentor</option>
                <option value="manager">Manager</option>
                <option value="super_admin">Super Admin</option>
              </select>
            </div>
            <div className="ast-field">
              <label>Research Circle / Team</label>
              <select
                className="ast-input"
                value={newCircle}
                onChange={(e) => setNewCircle(e.target.value)}
              >
                {(config?.circles || ["Bioscience Research Circle", "Textile Research Circle", "Management Team"]).map((c) => (
                  <option key={c} value={c}>{c}</option>
                ))}
              </select>
            </div>
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "12px", marginTop: "4px" }}>
            <div className="ast-field">
              <label>Or create new Custom Team / Focus Area (optional)</label>
              <input
                className="ast-input"
                placeholder="e.g. Robotics & Automation Team"
                value={customTeam}
                onChange={(e) => setCustomTeam(e.target.value)}
              />
            </div>
            <div className="ast-field">
              <label>Default Initial Password</label>
              <input
                className="ast-input"
                value={newPassword}
                onChange={(e) => setNewPassword(e.target.value)}
                placeholder="Default: Re@2026"
              />
            </div>
          </div>

          <button type="submit" className="ast-btn ast-btn-primary" style={{ marginTop: "8px" }}>
            + Add Member
          </button>
        </form>
      </div>

      {/* Member Roster List & Controls */}
      <div className="ast-card">
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "var(--ast-space-md)", flexWrap: "wrap", gap: "10px" }}>
          <h3 style={{ margin: 0, fontSize: "1.1rem" }}>
            All Registered Members ({users.length})
          </h3>
          <input
            className="ast-input"
            style={{ maxWidth: 280 }}
            placeholder="Search by name, email, roll, team..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>

        <div className="ast-table-wrap">
          <table className="ast-table">
            <thead>
              <tr>
                <th>User / Roll ID</th>
                <th>Name</th>
                <th>Email</th>
                <th>Team / Circle</th>
                <th>Role</th>
                <th>Status</th>
                <th>Actions</th>
              </tr>
            </thead>
            <tbody>
              {filteredUsers.map((u) => {
                const isEditing = editingUid === u.id;
                const isActive = u.active !== false && String(u.active).toLowerCase() !== "false";
                return (
                  <tr key={u.id} style={{ opacity: isActive ? 1 : 0.55 }}>
                    <td style={{ fontWeight: 600, fontSize: "0.8rem" }}>{u.id}</td>
                    <td style={{ fontWeight: 500 }}>{u.name}</td>
                    <td className="ast-muted">{u.email}</td>
                    <td>
                      {isEditing ? (
                        <input
                          className="ast-input"
                          style={{ padding: "4px 8px", fontSize: "0.85rem" }}
                          value={editCircle}
                          onChange={(e) => setEditCircle(e.target.value)}
                        />
                      ) : (
                        <span>{u.research_circle}</span>
                      )}
                    </td>
                    <td>
                      {isEditing ? (
                        <select
                          className="ast-input"
                          style={{ padding: "4px 8px", fontSize: "0.85rem" }}
                          value={editRole}
                          onChange={(e) => setEditRole(e.target.value)}
                        >
                          <option value="research intern">research intern</option>
                          <option value="research associate">research associate</option>
                          <option value="lead">lead</option>
                          <option value="mentor">mentor</option>
                          <option value="manager">manager</option>
                          <option value="super_admin">super_admin</option>
                        </select>
                      ) : (
                        <span className={`ast-badge ${u.role === "super_admin" || u.role === "mentor" ? "ast-badge-admin" : "ast-badge-user"}`}>
                          {u.role}
                        </span>
                      )}
                    </td>
                    <td>
                      <span className={`ast-badge ${isActive ? "ast-badge-ok" : "ast-badge-rejected"}`}>
                        {isActive ? "Active" : "Inactive"}
                      </span>
                    </td>
                    <td>
                      <div style={{ display: "flex", gap: "6px", flexWrap: "wrap" }}>
                        {isEditing ? (
                          <>
                            <button
                              type="button"
                              className="ast-btn ast-btn-primary ast-btn-sm"
                              onClick={() => handleSaveEdit(u.id)}
                            >
                              Save
                            </button>
                            <button
                              type="button"
                              className="ast-btn ast-btn-outline ast-btn-sm"
                              onClick={() => setEditingUid(null)}
                            >
                              Cancel
                            </button>
                          </>
                        ) : (
                          <>
                            <button
                              type="button"
                              className="ast-btn ast-btn-outline ast-btn-sm"
                              title="Edit role and circle"
                              onClick={() => {
                                setEditingUid(u.id);
                                setEditRole(u.role);
                                setEditCircle(u.research_circle);
                              }}
                            >
                              Edit
                            </button>
                            <button
                              type="button"
                              className="ast-btn ast-btn-outline ast-btn-sm"
                              title="Reset password to Re@2026"
                              onClick={() => handleResetPassword(u.id, u.name)}
                            >
                              Reset PW
                            </button>
                            <button
                              type="button"
                              className={`ast-btn ast-btn-sm ${isActive ? "ast-btn-outline" : "ast-btn-primary"}`}
                              style={isActive ? { color: "var(--ast-color-danger)" } : {}}
                              title={isActive ? "Deactivate user" : "Reactivate user"}
                              onClick={() => handleToggleActive(u)}
                            >
                              {isActive ? "Disable" : "Enable"}
                            </button>
                          </>
                        )}
                      </div>
                    </td>
                  </tr>
                );
              })}
              {filteredUsers.length === 0 && (
                <tr>
                  <td colSpan={7} className="ast-empty">No matching members found.</td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
    </>
  );
}
