import { useState, useEffect } from "react";
import { useAuth } from "./auth";
import { api } from "./api";

export function LoginPage() {
  const { login } = useAuth();
  const [mode, setMode] = useState<"login" | "forgot">("login");

  // Login form state
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [error, setError] = useState("");
  const [success, setSuccess] = useState("");
  const [sending, setSending] = useState(false);

  // Forgot password form state
  const [forgotEmail, setForgotEmail] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [captchaToken, setCaptchaToken] = useState("");
  const [captchaSvg, setCaptchaSvg] = useState("");
  const [captchaInput, setCaptchaInput] = useState("");

  const refreshCaptcha = () => {
    setCaptchaInput("");
    api.getCaptcha()
      .then((res) => {
        setCaptchaToken(res.token);
        setCaptchaSvg(res.svg);
      })
      .catch(() => {
        setCaptchaToken("");
        setCaptchaSvg("");
      });
  };

  useEffect(() => {
    setError("");
    setSuccess("");
    if (mode === "forgot") {
      refreshCaptcha();
    }
  }, [mode]);

  const handleSubmitLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setError("");
    setSuccess("");
    if (!username.trim() || !password) {
      setError("Please enter your college email (or user ID) and password.");
      return;
    }
    setSending(true);
    try {
      await login(username.trim(), password);
    } catch (err: any) {
      setError(err.message || "Invalid credentials.");
    } finally {
      setSending(false);
    }
  };

  const handleSubmitForgot = async (e: React.FormEvent) => {
    e.preventDefault();
    setError("");
    setSuccess("");

    if (!forgotEmail.trim()) {
      setError("Please enter your college email or User ID.");
      return;
    }
    if (!newPassword || newPassword.length < 6) {
      setError("New password must be at least 6 characters.");
      return;
    }
    if (newPassword !== confirmPassword) {
      setError("Passwords do not match.");
      return;
    }
    if (!captchaToken || !captchaInput.trim()) {
      setError("Please enter the captcha code.");
      return;
    }

    setSending(true);
    try {
      await api.forgotPassword({
        username: forgotEmail.trim(),
        new_password: newPassword,
        captcha_token: captchaToken,
        captcha_answer: captchaInput.trim(),
      });
      setSuccess("Password updated successfully! You can now log in with your new password.");
      setUsername(forgotEmail.trim());
      setPassword("");
      setTimeout(() => {
        setMode("login");
      }, 1500);
    } catch (err: any) {
      setError(err.message || "Failed to reset password.");
      refreshCaptcha();
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="ast-auth-wrap">
      <div className="ast-card" style={{ width: "100%", maxWidth: 440 }}>
        <div className="ast-brand" style={{ paddingLeft: 0, paddingRight: 0 }}>
          <div className="ast-brand-mark">Ré</div>
          <div>
            <div className="ast-brand-name">Ré — Centre for Exploratory Research</div>
            <div className="ast-brand-sub">Kumaraguru Institutions · KCT, Coimbatore</div>
          </div>
        </div>

        {mode === "login" ? (
          <>
            <h1 style={{ fontSize: "1.15rem", fontWeight: 600, margin: "0 0 4px" }}>
              Sign in to Attendance Portal
            </h1>
            <p className="ast-muted" style={{ margin: "0 0 var(--ast-space-lg)" }}>
              Student-driven research &amp; exploration ecosystem
            </p>

            {success && <div className="ast-alert ast-alert-success">{success}</div>}

            <form onSubmit={handleSubmitLogin} noValidate>
              <div className="ast-field">
                <label htmlFor="username">College email or User ID</label>
                <input
                  id="username"
                  className="ast-input"
                  placeholder="name@kct.ac.in or 24bec116@kct.ac.in"
                  autoComplete="username"
                  required
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                />
              </div>

              <div className="ast-field">
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <label htmlFor="password" style={{ margin: 0 }}>Password</label>
                  <button
                    type="button"
                    onClick={() => {
                      setForgotEmail(username);
                      refreshCaptcha();
                      setMode("forgot");
                    }}
                    style={{
                      background: "none",
                      border: "none",
                      color: "var(--ast-color-accent)",
                      fontSize: "0.82rem",
                      cursor: "pointer",
                      padding: 0,
                      fontWeight: 600,
                    }}
                  >
                    Forgot password?
                  </button>
                </div>
                <div style={{ position: "relative", display: "flex", alignItems: "center", marginTop: "6px" }}>
                  <input
                    id="password"
                    type={showPassword ? "text" : "password"}
                    className="ast-input"
                    style={{ paddingRight: "40px" }}
                    placeholder="Enter password"
                    autoComplete="current-password"
                    required
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                  />
                  <button
                    type="button"
                    onClick={() => setShowPassword(!showPassword)}
                    style={{
                      position: "absolute",
                      right: "8px",
                      background: "none",
                      border: "none",
                      cursor: "pointer",
                      padding: "4px",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      color: "var(--ast-color-text-secondary)",
                    }}
                    title={showPassword ? "Hide password" : "Show password"}
                    aria-label={showPassword ? "Hide password" : "Show password"}
                  >
                    {showPassword ? (
                      <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                        <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"></path>
                        <line x1="1" y1="1" x2="23" y2="23"></line>
                      </svg>
                    ) : (
                      <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                        <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"></path>
                        <circle cx="12" cy="12" r="3"></circle>
                      </svg>
                    )}
                  </button>
                </div>
              </div>

              {error && <div className="ast-alert ast-alert-error">{error}</div>}

              <button
                type="submit"
                className="ast-btn ast-btn-primary ast-btn-block"
                disabled={sending}
              >
                {sending ? "Signing in…" : "Sign in"}
              </button>
            </form>
          </>
        ) : (
          <>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", marginBottom: "4px" }}>
              <button
                type="button"
                onClick={() => setMode("login")}
                style={{
                  background: "none",
                  border: "none",
                  cursor: "pointer",
                  color: "var(--ast-color-accent)",
                  padding: "4px 0",
                  fontSize: "0.88rem",
                  fontWeight: 600,
                  display: "flex",
                  alignItems: "center",
                  gap: "4px",
                }}
              >
                ← Back to Login
              </button>
            </div>
            <h1 style={{ fontSize: "1.15rem", fontWeight: 600, margin: "4px 0 4px" }}>
              Reset Member Password
            </h1>
            <p className="ast-muted" style={{ margin: "0 0 var(--ast-space-md)", fontSize: "0.85rem" }}>
              Verify security captcha to set a new password for your account.
            </p>

            <form onSubmit={handleSubmitForgot} noValidate>
              <div className="ast-field">
                <label htmlFor="forgotEmail">College Email or Roll Number</label>
                <input
                  id="forgotEmail"
                  className="ast-input"
                  placeholder="e.g. 24bec116@kct.ac.in or name@kct.ac.in"
                  required
                  value={forgotEmail}
                  onChange={(e) => setForgotEmail(e.target.value)}
                />
              </div>

              <div className="ast-field">
                <label htmlFor="newPassword">New Password</label>
                <input
                  id="newPassword"
                  type="password"
                  className="ast-input"
                  placeholder="At least 6 characters"
                  required
                  value={newPassword}
                  onChange={(e) => setNewPassword(e.target.value)}
                />
              </div>

              <div className="ast-field">
                <label htmlFor="confirmPassword">Confirm New Password</label>
                <input
                  id="confirmPassword"
                  type="password"
                  className="ast-input"
                  placeholder="Re-type new password"
                  required
                  value={confirmPassword}
                  onChange={(e) => setConfirmPassword(e.target.value)}
                />
              </div>

              {/* Captcha Box */}
              <div className="ast-field">
                <label>Security Captcha</label>
                <div style={{ display: "flex", gap: "10px", alignItems: "center", marginBottom: "8px" }}>
                  {captchaSvg ? (
                    <img
                      src={`data:image/svg+xml;utf8,${encodeURIComponent(captchaSvg)}`}
                      alt="Security Captcha"
                      style={{ height: 42, borderRadius: "6px", border: "1px solid #94a3b8" }}
                    />
                  ) : (
                    <div className="ast-muted" style={{ padding: "8px 12px" }}>Loading…</div>
                  )}
                  <button
                    type="button"
                    onClick={refreshCaptcha}
                    className="ast-btn ast-btn-secondary"
                    style={{ padding: "6px 12px", fontSize: "0.82rem" }}
                    title="Generate new captcha code"
                  >
                    ↻ Refresh
                  </button>
                </div>
                <input
                  className="ast-input"
                  placeholder="Enter the 5 characters above"
                  required
                  value={captchaInput}
                  onChange={(e) => setCaptchaInput(e.target.value)}
                />
              </div>

              {error && <div className="ast-alert ast-alert-error">{error}</div>}
              {success && <div className="ast-alert ast-alert-success">{success}</div>}

              <button
                type="submit"
                className="ast-btn ast-btn-primary ast-btn-block"
                disabled={sending}
              >
                {sending ? "Updating Password…" : "Reset & Save Password"}
              </button>
            </form>
          </>
        )}

        <p className="ast-muted" style={{ marginTop: "var(--ast-space-lg)", marginBottom: 0, fontSize: "0.78rem" }}>
          Protected by Ré Access Gate · KCT Coimbatore
        </p>
      </div>
    </div>
  );
}
