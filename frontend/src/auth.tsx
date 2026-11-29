import { createContext, useContext, useEffect, useState, ReactNode } from "react";
import { api, User } from "./api";

type AuthContextType = {
  user: User | null;
  loading: boolean;
  login: (username: string, password: string) => Promise<void>;
  logout: () => Promise<void>;
  isAdmin: () => boolean;
  isSuperAdmin: () => boolean;
};

const AuthContext = createContext<AuthContextType | undefined>(undefined);

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<User | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    api.me()
      .then((data: any) => setUser(data.user))
      .catch(() => setUser(null))
      .finally(() => setLoading(false));
  }, []);

  const login = async (username: string, password: string) => {
    const data = await api.login(username, password);
    setUser(data.user);
  };

  const logout = async () => {
    await api.logout().catch(() => {});
    setUser(null);
  };

  const isSuperAdmin = () =>
    !!user && user.role === "super_admin";

  const isAdmin = () =>
    !!user && ["super_admin", "mentor", "lead", "manager"].includes(user.role);

  return (
    <AuthContext.Provider
      value={{ user, loading, login, logout, isAdmin, isSuperAdmin }}
    >
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth must be used within AuthProvider");
  return ctx;
}
