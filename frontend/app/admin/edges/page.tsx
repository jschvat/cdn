"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { AdminLayout } from "@/components/admin-layout";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { adminApi, EdgeServer } from "@/lib/admin-api";
import { api, FileMetadata } from "@/lib/api";
import {
  Server,
  CheckCircle,
  XCircle,
  AlertTriangle,
  Globe,
  Activity,
  Clock,
  RefreshCw,
  Send,
  MapPin,
  ScrollText,
} from "lucide-react";

export default function EdgeServersPage() {
  const router = useRouter();
  const [edges, setEdges] = useState<EdgeServer[]>([]);
  const [files, setFiles] = useState<FileMetadata[]>([]);
  const [selectedFile, setSelectedFile] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);
  const [pushing, setPushing] = useState(false);
  const [pushResult, setPushResult] = useState<string | null>(null);
  const [searchLat, setSearchLat] = useState("");
  const [searchLon, setSearchLon] = useState("");
  const [nearestEdge, setNearestEdge] = useState<string | null>(null);
  const [detectingLocation, setDetectingLocation] = useState(false);

  useEffect(() => {
    const token = adminApi.getAdminToken();
    if (!token) {
      router.push("/dashboard");
      return;
    }

    fetchData();
    const interval = setInterval(fetchData, 15000); // Refresh every 15s

    return () => clearInterval(interval);
  }, [router]);

  const fetchData = async () => {
    try {
      const [servicesResponse, filesList] = await Promise.all([
        adminApi.getServicesByType('edge'),
        api.getFiles(),
      ]);

      // Convert service registry format to edge server format
      const edgeServers: EdgeServer[] = servicesResponse.services.map((service) => ({
        edge_id: service.metadata.edge_id || service.hostname,
        base_url: service.url,
        geo_location: service.metadata.geo_location
          ? {
              latitude: parseFloat(service.metadata.geo_location.split(',')[0] || '0'),
              longitude: parseFloat(service.metadata.geo_location.split(',')[1] || '0'),
            }
          : null,
        last_heartbeat: service.last_heartbeat,
        cache_hits: 0, // Not available in registry yet
        cache_misses: 0, // Not available in registry yet
        cache_hit_rate: 0, // Not available in registry yet
        uptime_seconds: 0, // Not available in registry yet
        status: service.status as 'Healthy' | 'Degraded' | 'Offline',
      }));

      setEdges(edgeServers);
      setFiles(filesList);
    } catch (error) {
      console.error("Failed to fetch data:", error);
    } finally {
      setLoading(false);
    }
  };

  const handlePushFile = async () => {
    if (!selectedFile) return;

    setPushing(true);
    setPushResult(null);

    try {
      const result = await adminApi.pushFileToEdge(selectedFile);
      setPushResult(
        `✓ Successfully pushed to ${result.pushed_to} edge server(s)${
          result.errors.length > 0 ? `. Errors: ${result.errors.join(", ")}` : ""
        }`
      );
    } catch (error) {
      setPushResult(`✗ Failed to push file: ${error instanceof Error ? error.message : "Unknown error"}`);
    } finally {
      setPushing(false);
    }
  };

  const handleDetectLocation = () => {
    if (!navigator.geolocation) {
      setNearestEdge("Geolocation is not supported by your browser");
      return;
    }

    setDetectingLocation(true);
    setNearestEdge(null);

    navigator.geolocation.getCurrentPosition(
      (position) => {
        const lat = position.coords.latitude;
        const lon = position.coords.longitude;
        setSearchLat(lat.toString());
        setSearchLon(lon.toString());
        setDetectingLocation(false);
        setNearestEdge(`Location detected: ${lat.toFixed(4)}, ${lon.toFixed(4)}`);
      },
      (error) => {
        setDetectingLocation(false);
        setNearestEdge(`Location detection failed: ${error.message}`);
      }
    );
  };

  const handleFindNearest = async () => {
    const lat = parseFloat(searchLat);
    const lon = parseFloat(searchLon);

    if (isNaN(lat) || isNaN(lon)) {
      setNearestEdge("Invalid coordinates");
      return;
    }

    try {
      const result = await adminApi.getNearestEdge(lat, lon);
      setNearestEdge(
        `Nearest: ${result.edge_id} (${result.base_url})${
          result.distance_km ? ` - ${result.distance_km.toFixed(2)} km away` : ""
        }`
      );
    } catch (error) {
      setNearestEdge(`Error: ${error instanceof Error ? error.message : "Unknown error"}`);
    }
  };

  const getStatusIcon = (status: string) => {
    switch (status) {
      case "Healthy":
        return <CheckCircle className="w-5 h-5 text-green-600" />;
      case "Degraded":
        return <AlertTriangle className="w-5 h-5 text-orange-600" />;
      case "Offline":
        return <XCircle className="w-5 h-5 text-red-600" />;
      default:
        return <AlertTriangle className="w-5 h-5 text-gray-600" />;
    }
  };

  const formatUptime = (seconds: number): string => {
    const days = Math.floor(seconds / 86400);
    const hours = Math.floor((seconds % 86400) / 3600);
    const mins = Math.floor((seconds % 3600) / 60);

    if (days > 0) return `${days}d ${hours}h`;
    if (hours > 0) return `${hours}h ${mins}m`;
    return `${mins}m`;
  };

  if (loading) {
    return (
      <AdminLayout>
        <div className="flex items-center justify-center h-64">
          <div className="text-muted-foreground">Loading edge servers...</div>
        </div>
      </AdminLayout>
    );
  }

  return (
    <AdminLayout>
      <div className="space-y-6">
        <div className="flex items-center justify-between">
          <div>
            <h1 className="text-4xl font-bold text-gray-900 dark:text-white">Edge Servers</h1>
            <p className="mt-2 text-gray-600 dark:text-gray-400">
              {edges.length} server{edges.length !== 1 ? "s" : ""} configured
            </p>
          </div>
          <Button onClick={fetchData}>
            <RefreshCw className="w-4 h-4 mr-2" />
            Refresh
          </Button>
        </div>

        {/* Geographic Search */}
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <MapPin className="w-5 h-5" />
              Find Nearest Edge Server
            </CardTitle>
          </CardHeader>
          <CardContent>
            <div className="flex gap-4 items-end">
              <div className="flex-1">
                <label className="text-sm font-medium mb-2 block">Latitude</label>
                <Input
                  type="number"
                  step="any"
                  placeholder="e.g., 40.7128"
                  value={searchLat}
                  onChange={(e) => setSearchLat(e.target.value)}
                />
              </div>
              <div className="flex-1">
                <label className="text-sm font-medium mb-2 block">Longitude</label>
                <Input
                  type="number"
                  step="any"
                  placeholder="e.g., -74.0060"
                  value={searchLon}
                  onChange={(e) => setSearchLon(e.target.value)}
                />
              </div>
              <Button onClick={handleDetectLocation} disabled={detectingLocation} variant="outline">
                <MapPin className="w-4 h-4 mr-2" />
                {detectingLocation ? "Detecting..." : "Detect My Location"}
              </Button>
              <Button onClick={handleFindNearest}>
                <Globe className="w-4 h-4 mr-2" />
                Find Nearest
              </Button>
            </div>
            {nearestEdge && (
              <div className="mt-4 p-3 bg-gray-50 dark:bg-gray-800 rounded-lg">
                <p className="text-sm text-gray-900 dark:text-white">{nearestEdge}</p>
              </div>
            )}
          </CardContent>
        </Card>

        {/* Push File to Edges */}
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Send className="w-5 h-5" />
              Push File to All Edges
            </CardTitle>
          </CardHeader>
          <CardContent>
            <div className="flex gap-4 items-end">
              <div className="flex-1">
                <label className="text-sm font-medium mb-2 block">Select File</label>
                <select
                  className="w-full h-10 px-3 rounded-md border border-input bg-background"
                  value={selectedFile || ""}
                  onChange={(e) => setSelectedFile(Number(e.target.value))}
                >
                  <option value="">Choose a file...</option>
                  {files.map((file) => (
                    <option key={file.id} value={file.id}>
                      {file.filename} ({(file.size / 1024).toFixed(2)} KB)
                    </option>
                  ))}
                </select>
              </div>
              <Button onClick={handlePushFile} disabled={!selectedFile || pushing}>
                <Send className="w-4 h-4 mr-2" />
                {pushing ? "Pushing..." : "Push to All Edges"}
              </Button>
            </div>
            {pushResult && (
              <div
                className={`mt-4 p-3 rounded-lg ${
                  pushResult.startsWith("✓")
                    ? "bg-green-50 dark:bg-green-900/20 text-green-800 dark:text-green-200"
                    : "bg-red-50 dark:bg-red-900/20 text-red-800 dark:text-red-200"
                }`}
              >
                <p className="text-sm">{pushResult}</p>
              </div>
            )}
          </CardContent>
        </Card>

        {/* Edge Server List */}
        <div className="grid grid-cols-1 gap-6">
          {edges.length === 0 ? (
            <Card className="p-12 text-center">
              <Server className="w-16 h-16 mx-auto text-gray-400 mb-4" />
              <h3 className="text-lg font-semibold text-gray-900 dark:text-white mb-2">
                No edge servers configured
              </h3>
              <p className="text-gray-600 dark:text-gray-400">
                Configure edge servers in your backend configuration
              </p>
            </Card>
          ) : (
            edges.map((edge) => (
              <Card key={edge.edge_id} className="hover:shadow-lg transition-shadow">
                <CardContent className="p-6">
                  <div className="flex items-start justify-between">
                    <div className="flex items-start gap-4 flex-1">
                      <div className="p-3 bg-gray-100 dark:bg-gray-800 rounded-lg">
                        <Server className="w-8 h-8 text-indigo-600" />
                      </div>
                      <div className="flex-1">
                        <div className="flex items-center gap-3 mb-2">
                          {getStatusIcon(edge.status)}
                          <h3 className="text-xl font-bold text-gray-900 dark:text-white">
                            {edge.edge_id}
                          </h3>
                          <span
                            className={`px-2 py-1 text-xs font-semibold rounded-full ${
                              edge.status === "Healthy"
                                ? "bg-green-100 text-green-800 dark:bg-green-900 dark:text-green-200"
                                : edge.status === "Degraded"
                                ? "bg-orange-100 text-orange-800 dark:bg-orange-900 dark:text-orange-200"
                                : "bg-red-100 text-red-800 dark:bg-red-900 dark:text-red-200"
                            }`}
                          >
                            {edge.status}
                          </span>
                        </div>
                        <p className="text-gray-600 dark:text-gray-400 mb-4">{edge.base_url}</p>

                        <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
                          <div>
                            <p className="text-sm text-gray-600 dark:text-gray-400 flex items-center gap-1">
                              <Activity className="w-4 h-4" />
                              Cache Hit Rate
                            </p>
                            <p className="text-lg font-semibold text-gray-900 dark:text-white">
                              {edge.cache_hit_rate.toFixed(1)}%
                            </p>
                          </div>
                          <div>
                            <p className="text-sm text-gray-600 dark:text-gray-400">Cache Hits</p>
                            <p className="text-lg font-semibold text-gray-900 dark:text-white">
                              {edge.cache_hits.toLocaleString()}
                            </p>
                          </div>
                          <div>
                            <p className="text-sm text-gray-600 dark:text-gray-400">Cache Misses</p>
                            <p className="text-lg font-semibold text-gray-900 dark:text-white">
                              {edge.cache_misses.toLocaleString()}
                            </p>
                          </div>
                          <div>
                            <p className="text-sm text-gray-600 dark:text-gray-400 flex items-center gap-1">
                              <Clock className="w-4 h-4" />
                              Uptime
                            </p>
                            <p className="text-lg font-semibold text-gray-900 dark:text-white">
                              {formatUptime(edge.uptime_seconds)}
                            </p>
                          </div>
                        </div>

                        {edge.geo_location && (
                          <div className="mt-4 p-3 bg-gray-50 dark:bg-gray-800 rounded-lg">
                            <p className="text-sm font-medium text-gray-900 dark:text-white flex items-center gap-2">
                              <Globe className="w-4 h-4" />
                              Location: {edge.geo_location.latitude.toFixed(4)}, {edge.geo_location.longitude.toFixed(4)}
                            </p>
                          </div>
                        )}

                        <div className="mt-4">
                          <Button
                            variant="outline"
                            size="sm"
                            onClick={() => router.push(`/admin/logs?category=edge&search=${encodeURIComponent(edge.base_url)}`)}
                            className="w-full"
                          >
                            <ScrollText className="w-4 h-4 mr-2" />
                            View Server Logs
                          </Button>
                        </div>
                      </div>
                    </div>
                  </div>
                </CardContent>
              </Card>
            ))
          )}
        </div>
      </div>
    </AdminLayout>
  );
}
