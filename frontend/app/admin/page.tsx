"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { AdminLayout } from "@/components/admin-layout";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { adminApi, ServicesResponse, StorageNode } from "@/lib/admin-api";
import { Server, HardDrive, Activity, CheckCircle, XCircle, AlertTriangle } from "lucide-react";

export default function AdminOverviewPage() {
  const router = useRouter();
  const [edgeServices, setEdgeServices] = useState<ServicesResponse | null>(null);
  const [storageNodes, setStorageNodes] = useState<StorageNode[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const token = adminApi.getAdminToken();
    if (!token) {
      // For now, just use regular auth token - in production you'd have separate admin auth
      router.push("/dashboard");
      return;
    }

    const fetchData = async () => {
      try {
        const [edges, storage] = await Promise.all([
          adminApi.getServicesByType('edge'),
          adminApi.getStorageNodes(),
        ]);
        setEdgeServices(edges);
        setStorageNodes(storage);
      } catch (error) {
        console.error("Failed to fetch admin data:", error);
      } finally {
        setLoading(false);
      }
    };

    fetchData();
    const interval = setInterval(fetchData, 30000); // Refresh every 30s

    return () => clearInterval(interval);
  }, [router]);

  if (loading) {
    return (
      <AdminLayout>
        <div className="flex items-center justify-center h-64">
          <div className="text-muted-foreground">Loading admin dashboard...</div>
        </div>
      </AdminLayout>
    );
  }

  const totalEdges = edgeServices?.count || 0;
  const healthyEdges = edgeServices?.services.filter(s => s.status === 'Healthy').length || 0;
  const totalStorage = storageNodes.length;
  const healthyStorage = storageNodes.filter(n => n.is_healthy).length;

  const overviewCards = [
    {
      title: "Total Edge Servers",
      value: totalEdges,
      icon: Server,
      color: "text-blue-600",
      bgColor: "bg-blue-100 dark:bg-blue-900",
    },
    {
      title: "Healthy Edges",
      value: healthyEdges,
      icon: CheckCircle,
      color: "text-green-600",
      bgColor: "bg-green-100 dark:bg-green-900",
    },
    {
      title: "Total Storage Nodes",
      value: totalStorage,
      icon: HardDrive,
      color: "text-purple-600",
      bgColor: "bg-purple-100 dark:bg-purple-900",
    },
    {
      title: "Healthy Storage",
      value: healthyStorage,
      icon: healthyStorage === totalStorage ? CheckCircle : AlertTriangle,
      color: healthyStorage === totalStorage ? "text-green-600" : "text-orange-600",
      bgColor: healthyStorage === totalStorage ? "bg-green-100 dark:bg-green-900" : "bg-orange-100 dark:bg-orange-900",
    },
  ];

  return (
    <AdminLayout>
      <div className="space-y-8">
        <div>
          <h1 className="text-4xl font-bold text-gray-900 dark:text-white">Admin Overview</h1>
          <p className="mt-2 text-gray-600 dark:text-gray-400">
            Manage edge servers, storage nodes, and CDN infrastructure
          </p>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-6">
          {overviewCards.map((stat) => {
            const Icon = stat.icon;
            return (
              <Card key={stat.title} className="hover:shadow-lg transition-shadow">
                <CardHeader className="flex flex-row items-center justify-between pb-2">
                  <CardTitle className="text-sm font-medium text-gray-600 dark:text-gray-400">
                    {stat.title}
                  </CardTitle>
                  <div className={`p-2 rounded-lg ${stat.bgColor}`}>
                    <Icon className={`w-5 h-5 ${stat.color}`} />
                  </div>
                </CardHeader>
                <CardContent>
                  <div className="text-3xl font-bold text-gray-900 dark:text-white">
                    {stat.value}
                  </div>
                </CardContent>
              </Card>
            );
          })}
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <Card>
            <CardHeader>
              <CardTitle>Edge Servers</CardTitle>
            </CardHeader>
            <CardContent>
              <div className="space-y-4">
                {edgeServices?.services.length === 0 ? (
                  <p className="text-sm text-gray-600 dark:text-gray-400">No edge servers registered</p>
                ) : (
                  edgeServices?.services.map((service) => {
                    const isHealthy = service.status === 'Healthy';
                    return (
                      <div key={service.url} className="flex items-center justify-between p-3 bg-gray-50 dark:bg-gray-800 rounded-lg">
                        <div className="flex items-center gap-3">
                          {isHealthy ? (
                            <CheckCircle className="w-5 h-5 text-green-600" />
                          ) : (
                            <XCircle className="w-5 h-5 text-red-600" />
                          )}
                          <div>
                            <p className="font-medium text-gray-900 dark:text-white">{service.hostname}</p>
                            <p className="text-sm text-gray-600 dark:text-gray-400">{service.url}</p>
                          </div>
                        </div>
                        <div className="text-right">
                          <p className="text-sm font-medium text-gray-900 dark:text-white">
                            {service.status}
                          </p>
                          <p className="text-xs text-gray-600 dark:text-gray-400">
                            Port {service.port}
                          </p>
                        </div>
                      </div>
                    );
                  })
                )}
              </div>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Quick Actions</CardTitle>
            </CardHeader>
            <CardContent>
              <div className="grid grid-cols-1 gap-4">
                <a
                  href="/admin/edges"
                  className="p-6 border-2 border-dashed border-gray-300 dark:border-gray-600 rounded-lg hover:border-indigo-500 hover:bg-gray-50 dark:hover:bg-gray-800 transition-colors"
                >
                  <Server className="w-8 h-8 mx-auto mb-2 text-indigo-600" />
                  <h3 className="font-semibold text-gray-900 dark:text-white text-center">
                    Manage Edge Servers
                  </h3>
                  <p className="text-sm text-gray-600 dark:text-gray-400 mt-1 text-center">
                    View health, push files, monitor performance
                  </p>
                </a>
                <a
                  href="/admin/storage"
                  className="p-6 border-2 border-dashed border-gray-300 dark:border-gray-600 rounded-lg hover:border-indigo-500 hover:bg-gray-50 dark:hover:bg-gray-800 transition-colors"
                >
                  <HardDrive className="w-8 h-8 mx-auto mb-2 text-indigo-600" />
                  <h3 className="font-semibold text-gray-900 dark:text-white text-center">
                    Manage Storage Nodes
                  </h3>
                  <p className="text-sm text-gray-600 dark:text-gray-400 mt-1 text-center">
                    Monitor disk space, health checks
                  </p>
                </a>
              </div>
            </CardContent>
          </Card>
        </div>
      </div>
    </AdminLayout>
  );
}
