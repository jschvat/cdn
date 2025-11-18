"use client";

import { useRouter, usePathname } from "next/navigation";
import Link from "next/link";
import { adminApi } from "@/lib/admin-api";
import { Button } from "@/components/ui/button";
import { Shield, Server, HardDrive, LayoutDashboard, LogOut, ArrowLeft } from "lucide-react";

export function AdminLayout({ children }: { children: React.ReactNode }) {
  const router = useRouter();
  const pathname = usePathname();

  const handleLogout = () => {
    adminApi.clearAdminToken();
    router.push("/dashboard");
  };

  const navItems = [
    { href: "/admin", label: "Overview", icon: LayoutDashboard },
    { href: "/admin/edges", label: "Edge Servers", icon: Server },
    { href: "/admin/storage", label: "Storage Nodes", icon: HardDrive },
  ];

  return (
    <div className="min-h-screen bg-gray-50 dark:bg-gray-900">
      {/* Sidebar */}
      <aside className="fixed left-0 top-0 h-full w-64 bg-gradient-to-b from-indigo-600 to-indigo-800 dark:from-indigo-900 dark:to-indigo-950 border-r border-indigo-700">
        <div className="p-6">
          <div className="flex items-center gap-2 text-white">
            <Shield className="w-8 h-8" />
            <div>
              <h1 className="text-xl font-bold">Admin Panel</h1>
              <p className="text-xs text-indigo-200">CDN Management</p>
            </div>
          </div>
        </div>
        <nav className="px-4 space-y-1">
          {navItems.map((item) => {
            const Icon = item.icon;
            const isActive = pathname === item.href;
            return (
              <Link
                key={item.href}
                href={item.href}
                className={`flex items-center gap-3 px-4 py-3 rounded-lg transition-colors ${
                  isActive
                    ? "bg-white/20 text-white shadow-lg"
                    : "text-indigo-100 hover:bg-white/10"
                }`}
              >
                <Icon className="w-5 h-5" />
                {item.label}
              </Link>
            );
          })}
        </nav>
        <div className="absolute bottom-6 left-4 right-4 space-y-2">
          <Button
            variant="outline"
            className="w-full justify-start bg-white/10 border-white/20 text-white hover:bg-white/20"
            onClick={() => router.push("/dashboard")}
          >
            <ArrowLeft className="w-5 h-5 mr-3" />
            Back to Dashboard
          </Button>
          <Button
            variant="outline"
            className="w-full justify-start bg-white/10 border-white/20 text-white hover:bg-white/20"
            onClick={handleLogout}
          >
            <LogOut className="w-5 h-5 mr-3" />
            Logout
          </Button>
        </div>
      </aside>

      {/* Main content */}
      <main className="ml-64 p-8">{children}</main>
    </div>
  );
}
