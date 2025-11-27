"use client";

import { useEffect, useState, useCallback } from "react";
import { useRouter, useSearchParams } from "next/navigation";
import { AdminLayout } from "@/components/admin-layout";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  adminApi,
  LogEntry,
  LogCounts,
  LogConfig,
  LogLevel,
  LogCategory,
  LogQueryParams,
} from "@/lib/admin-api";
import {
  ScrollText,
  RefreshCw,
  Search,
  Filter,
  Trash2,
  Settings,
  AlertCircle,
  AlertTriangle,
  Info,
  Bug,
  Eye,
  Server,
  HardDrive,
  Shield,
  FileText,
  Database,
  Layers,
  Cpu,
  Network,
} from "lucide-react";

const LOG_LEVELS: LogLevel[] = ["trace", "debug", "info", "warn", "error"];
const LOG_CATEGORIES: LogCategory[] = [
  "all",
  "edge",
  "storage",
  "backend",
  "auth",
  "files",
  "database",
  "cache",
  "jobs",
  "registry",
];

const levelColors: Record<LogLevel, string> = {
  trace: "text-gray-400 bg-gray-100 dark:bg-gray-800",
  debug: "text-blue-600 bg-blue-100 dark:bg-blue-900/30",
  info: "text-green-600 bg-green-100 dark:bg-green-900/30",
  warn: "text-yellow-600 bg-yellow-100 dark:bg-yellow-900/30",
  error: "text-red-600 bg-red-100 dark:bg-red-900/30",
};

const levelIcons: Record<LogLevel, React.ReactNode> = {
  trace: <Eye className="w-3 h-3" />,
  debug: <Bug className="w-3 h-3" />,
  info: <Info className="w-3 h-3" />,
  warn: <AlertTriangle className="w-3 h-3" />,
  error: <AlertCircle className="w-3 h-3" />,
};

const categoryIcons: Record<LogCategory, React.ReactNode> = {
  all: <ScrollText className="w-4 h-4" />,
  edge: <Network className="w-4 h-4" />,
  storage: <HardDrive className="w-4 h-4" />,
  backend: <Server className="w-4 h-4" />,
  auth: <Shield className="w-4 h-4" />,
  files: <FileText className="w-4 h-4" />,
  database: <Database className="w-4 h-4" />,
  cache: <Layers className="w-4 h-4" />,
  jobs: <Cpu className="w-4 h-4" />,
  registry: <Server className="w-4 h-4" />,
};

export default function LogsPage() {
  const router = useRouter();
  const searchParams = useSearchParams();
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [counts, setCounts] = useState<LogCounts | null>(null);
  const [config, setConfig] = useState<LogConfig | null>(null);
  const [loading, setLoading] = useState(true);
  const [autoRefresh, setAutoRefresh] = useState(false);

  // Initialize filters from URL query parameters
  const initialCategory = (searchParams.get("category") as LogCategory) || "all";
  const initialSearch = searchParams.get("search") || "";

  // Filters
  const [selectedLevel, setSelectedLevel] = useState<LogLevel | "">("");
  const [selectedCategory, setSelectedCategory] = useState<LogCategory>(initialCategory);
  const [searchQuery, setSearchQuery] = useState(initialSearch);

  // Config modal
  const [showConfig, setShowConfig] = useState(false);

  const fetchLogs = useCallback(async () => {
    try {
      const params: LogQueryParams = {
        limit: 200,
      };
      if (selectedLevel) params.level = selectedLevel;
      if (selectedCategory !== "all") params.category = selectedCategory;
      if (searchQuery) params.search = searchQuery;

      const response = await adminApi.getLogs(params);
      setLogs(response.logs);
      setCounts(response.counts);
    } catch (error) {
      console.error("Failed to fetch logs:", error);
    } finally {
      setLoading(false);
    }
  }, [selectedLevel, selectedCategory, searchQuery]);

  const fetchConfig = async () => {
    try {
      const cfg = await adminApi.getLogConfig();
      setConfig(cfg);
    } catch (error) {
      console.error("Failed to fetch log config:", error);
    }
  };

  useEffect(() => {
    const token = adminApi.getAdminToken();
    if (!token) {
      router.push("/dashboard");
      return;
    }

    fetchLogs();
    fetchConfig();
  }, [router, fetchLogs]);

  useEffect(() => {
    if (!autoRefresh) return;

    const interval = setInterval(fetchLogs, 2000);
    return () => clearInterval(interval);
  }, [autoRefresh, fetchLogs]);

  const handleClearLogs = async () => {
    if (!confirm("Are you sure you want to clear all logs?")) return;

    try {
      await adminApi.clearLogs();
      await fetchLogs();
    } catch (error) {
      console.error("Failed to clear logs:", error);
    }
  };

  const handleUpdateConfig = async (updates: Partial<LogConfig>) => {
    try {
      const newConfig = await adminApi.updateLogConfig({
        level: updates.min_level,
        verbose: updates.verbose,
        categories: updates.categories,
      });
      setConfig(newConfig);
    } catch (error) {
      console.error("Failed to update config:", error);
    }
  };

  const formatTimestamp = (timestamp: string) => {
    const date = new Date(timestamp);
    return date.toLocaleString();
  };

  return (
    <AdminLayout>
      <div className="space-y-6">
        <div className="flex items-center justify-between">
          <div>
            <h1 className="text-2xl font-bold text-gray-900 dark:text-white flex items-center gap-2">
              <ScrollText className="w-6 h-6" />
              System Logs
            </h1>
            <p className="text-gray-600 dark:text-gray-400">
              View and manage CDN system logs
            </p>
          </div>
          <div className="flex items-center gap-2">
            <Button
              variant={autoRefresh ? "default" : "outline"}
              size="sm"
              onClick={() => setAutoRefresh(!autoRefresh)}
            >
              <RefreshCw className={`w-4 h-4 mr-2 ${autoRefresh ? "animate-spin" : ""}`} />
              {autoRefresh ? "Stop" : "Auto-refresh"}
            </Button>
            <Button variant="outline" size="sm" onClick={fetchLogs} disabled={loading}>
              <RefreshCw className={`w-4 h-4 mr-2 ${loading ? "animate-spin" : ""}`} />
              Refresh
            </Button>
            <Button variant="outline" size="sm" onClick={() => setShowConfig(!showConfig)}>
              <Settings className="w-4 h-4 mr-2" />
              Config
            </Button>
            <Button variant="destructive" size="sm" onClick={handleClearLogs}>
              <Trash2 className="w-4 h-4 mr-2" />
              Clear
            </Button>
          </div>
        </div>

        {/* Summary Cards */}
        {counts && (
          <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-6 gap-4">
            <Card className="border-l-4 border-l-gray-400">
              <CardContent className="p-4">
                <div className="text-sm text-gray-600 dark:text-gray-400">Total</div>
                <div className="text-2xl font-bold">{counts.total}</div>
              </CardContent>
            </Card>
            <Card className="border-l-4 border-l-red-500">
              <CardContent className="p-4">
                <div className="text-sm text-gray-600 dark:text-gray-400">Errors</div>
                <div className="text-2xl font-bold text-red-600">{counts.errors}</div>
              </CardContent>
            </Card>
            <Card className="border-l-4 border-l-yellow-500">
              <CardContent className="p-4">
                <div className="text-sm text-gray-600 dark:text-gray-400">Warnings</div>
                <div className="text-2xl font-bold text-yellow-600">{counts.warnings}</div>
              </CardContent>
            </Card>
            <Card className="border-l-4 border-l-indigo-500">
              <CardContent className="p-4">
                <div className="text-sm text-gray-600 dark:text-gray-400">Edge</div>
                <div className="text-2xl font-bold">{counts.edge}</div>
              </CardContent>
            </Card>
            <Card className="border-l-4 border-l-green-500">
              <CardContent className="p-4">
                <div className="text-sm text-gray-600 dark:text-gray-400">Storage</div>
                <div className="text-2xl font-bold">{counts.storage}</div>
              </CardContent>
            </Card>
            <Card className="border-l-4 border-l-blue-500">
              <CardContent className="p-4">
                <div className="text-sm text-gray-600 dark:text-gray-400">Files</div>
                <div className="text-2xl font-bold">{counts.files}</div>
              </CardContent>
            </Card>
          </div>
        )}

        {/* Config Panel */}
        {showConfig && config && (
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <Settings className="w-5 h-5" />
                Log Configuration
              </CardTitle>
            </CardHeader>
            <CardContent>
              <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
                <div>
                  <label className="block text-sm font-medium mb-2">Minimum Log Level</label>
                  <select
                    className="w-full p-2 border rounded-md bg-background"
                    value={config.min_level}
                    onChange={(e) => handleUpdateConfig({ min_level: e.target.value as LogLevel })}
                  >
                    {LOG_LEVELS.map((level) => (
                      <option key={level} value={level}>
                        {level.toUpperCase()}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="block text-sm font-medium mb-2">Verbose Mode</label>
                  <Button
                    variant={config.verbose ? "default" : "outline"}
                    onClick={() => handleUpdateConfig({ verbose: !config.verbose })}
                    className="w-full"
                  >
                    {config.verbose ? "Enabled" : "Disabled"}
                  </Button>
                </div>
                <div>
                  <label className="block text-sm font-medium mb-2">Max Entries</label>
                  <div className="p-2 border rounded-md bg-muted text-center">
                    {config.max_entries}
                  </div>
                </div>
              </div>
            </CardContent>
          </Card>
        )}

        {/* Filters */}
        <Card>
          <CardContent className="p-4">
            <div className="flex flex-wrap items-center gap-4">
              <div className="flex items-center gap-2">
                <Filter className="w-4 h-4 text-gray-500" />
                <span className="text-sm font-medium">Filters:</span>
              </div>

              {/* Level Filter */}
              <select
                className="px-3 py-1.5 border rounded-md bg-background text-sm"
                value={selectedLevel}
                onChange={(e) => setSelectedLevel(e.target.value as LogLevel | "")}
              >
                <option value="">All Levels</option>
                {LOG_LEVELS.map((level) => (
                  <option key={level} value={level}>
                    {level.toUpperCase()}
                  </option>
                ))}
              </select>

              {/* Category Filter */}
              <div className="flex gap-1">
                {LOG_CATEGORIES.map((cat) => (
                  <Button
                    key={cat}
                    variant={selectedCategory === cat ? "default" : "ghost"}
                    size="sm"
                    onClick={() => setSelectedCategory(cat)}
                    className="flex items-center gap-1"
                  >
                    {categoryIcons[cat]}
                    <span className="hidden sm:inline capitalize">{cat}</span>
                  </Button>
                ))}
              </div>

              {/* Search */}
              <div className="flex-1 min-w-[200px]">
                <div className="relative">
                  <Search className="absolute left-3 top-1/2 -translate-y-1/2 w-4 h-4 text-gray-400" />
                  <Input
                    placeholder="Search logs..."
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    className="pl-9"
                  />
                </div>
              </div>
            </div>
          </CardContent>
        </Card>

        {/* Logs Table */}
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center justify-between">
              <span className="flex items-center gap-2">
                <ScrollText className="w-5 h-5" />
                Log Entries
              </span>
              <span className="text-sm font-normal text-gray-500">
                {logs.length} entries
              </span>
            </CardTitle>
          </CardHeader>
          <CardContent>
            {loading && logs.length === 0 ? (
              <div className="text-center py-12 text-gray-500">
                <RefreshCw className="w-8 h-8 animate-spin mx-auto mb-2" />
                Loading logs...
              </div>
            ) : logs.length === 0 ? (
              <div className="text-center py-12 text-gray-500">
                <ScrollText className="w-12 h-12 mx-auto mb-3 text-gray-400" />
                <p>No log entries found</p>
                <p className="text-sm mt-1">Try adjusting your filters or wait for new logs</p>
              </div>
            ) : (
              <div className="space-y-1 max-h-[600px] overflow-y-auto font-mono text-sm">
                {logs.map((log) => (
                  <div
                    key={log.id}
                    className={`flex items-start gap-3 p-2 rounded hover:bg-muted/50 ${
                      log.level === "error" ? "bg-red-50 dark:bg-red-950/20" :
                      log.level === "warn" ? "bg-yellow-50 dark:bg-yellow-950/20" : ""
                    }`}
                  >
                    {/* Timestamp */}
                    <span className="text-xs text-gray-400 whitespace-nowrap w-[140px] flex-shrink-0">
                      {formatTimestamp(log.timestamp)}
                    </span>

                    {/* Level Badge */}
                    <span className={`px-1.5 py-0.5 rounded text-xs font-medium flex items-center gap-1 w-[70px] flex-shrink-0 ${levelColors[log.level]}`}>
                      {levelIcons[log.level]}
                      {log.level.toUpperCase()}
                    </span>

                    {/* Category */}
                    <span className="text-xs text-gray-500 w-[70px] flex-shrink-0 flex items-center gap-1">
                      {categoryIcons[log.category]}
                      {log.category}
                    </span>

                    {/* Message */}
                    <span className="flex-1 text-gray-800 dark:text-gray-200 break-all">
                      {log.message}
                    </span>

                    {/* User ID if present */}
                    {log.user_id && (
                      <span className="text-xs text-gray-400 flex-shrink-0">
                        user:{log.user_id}
                      </span>
                    )}
                  </div>
                ))}
              </div>
            )}
          </CardContent>
        </Card>
      </div>
    </AdminLayout>
  );
}
