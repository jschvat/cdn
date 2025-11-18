const API_BASE_URL = process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8080';

export interface EdgeServer {
  edge_id: string;
  base_url: string;
  geo_location: {
    latitude: number;
    longitude: number;
  } | null;
  last_heartbeat: string;
  cache_hits: number;
  cache_misses: number;
  cache_hit_rate: number;
  uptime_seconds: number;
  status: 'Healthy' | 'Degraded' | 'Offline';
}

export interface EdgeStatusResponse {
  total_edges: number;
  healthy_edges: number;
  edges: EdgeServer[];
}

export interface StorageNode {
  id: number;
  url: string;
  name: string | null;
  is_healthy: boolean;
  last_health_check: string | null;
  disk_total_bytes: number | null;
  disk_available_bytes: number | null;
  disk_usage_percent: number | null;
  created_at: string;
  updated_at: string;
}

// Computed field for UI
export function getDiskUsedBytes(node: StorageNode): number | null {
  if (node.disk_total_bytes !== null && node.disk_available_bytes !== null) {
    return node.disk_total_bytes - node.disk_available_bytes;
  }
  return null;
}

export interface PushFileResponse {
  file_id: number;
  filename: string;
  pushed_to: number;
  errors: string[];
}

export interface GeoLocation {
  latitude: number;
  longitude: number;
}

export interface NearestEdgeResponse {
  edge_id: string;
  base_url: string;
  geo_location?: GeoLocation;
  distance_km?: number;
  fallback?: boolean;
}

// Service Registry Types
export type ServiceType = 'Storage' | 'Edge';

export type ServiceStatus = 'Healthy' | 'Degraded' | 'Unhealthy';

export interface ServiceInfo {
  service_type: ServiceType;
  url: string;
  hostname: string;
  port: number;
  status: ServiceStatus;
  last_heartbeat: string;
  metadata: Record<string, string>;
}

export interface AllServicesResponse {
  services: Record<string, ServiceInfo>;
  count: number;
}

export interface ServicesResponse {
  services: ServiceInfo[];
  count: number;
}

class AdminApiClient {
  getAdminToken(): string | null {
    if (typeof window !== 'undefined') {
      return localStorage.getItem('admin_token') || localStorage.getItem('auth_token');
    }
    return null;
  }

  setAdminToken(token: string) {
    if (typeof window !== 'undefined') {
      localStorage.setItem('admin_token', token);
    }
  }

  clearAdminToken() {
    if (typeof window !== 'undefined') {
      localStorage.removeItem('admin_token');
    }
  }

  private async request<T>(
    endpoint: string,
    options: RequestInit = {}
  ): Promise<T> {
    const token = this.getAdminToken();
    const headers: Record<string, string> = {
      ...(options.headers as Record<string, string>),
    };

    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }

    if (options.body && typeof options.body === 'string') {
      headers['Content-Type'] = 'application/json';
    }

    // Add CSRF protection header for state-changing requests
    if (options.method && ['POST', 'PUT', 'PATCH', 'DELETE'].includes(options.method)) {
      headers['X-Requested-With'] = 'XMLHttpRequest';
    }

    const response = await fetch(`${API_BASE_URL}${endpoint}`, {
      ...options,
      headers,
    });

    if (!response.ok) {
      const error = await response.text();
      throw new Error(error || `HTTP ${response.status}`);
    }

    return response.json();
  }

  // Edge Server Management
  async getEdgeStatus(): Promise<EdgeStatusResponse> {
    return this.request('/admin/edge-status');
  }

  async getNearestEdge(latitude: number, longitude: number): Promise<NearestEdgeResponse> {
    return this.request(`/api/nearest-edge?latitude=${latitude}&longitude=${longitude}`);
  }

  async pushFileToEdge(fileId: number): Promise<PushFileResponse> {
    return this.request(`/admin/push-file/${fileId}`, {
      method: 'POST',
    });
  }

  async getPopularFiles(): Promise<string[]> {
    return this.request('/admin/popular-files');
  }

  // Storage Node Management
  async getStorageNodes(): Promise<StorageNode[]> {
    return this.request('/admin/storage-nodes');
  }

  async addStorageNode(url: string): Promise<StorageNode> {
    return this.request('/admin/storage-nodes', {
      method: 'POST',
      body: JSON.stringify({ url }),
    });
  }

  async updateStorageNode(id: number, updates: Partial<StorageNode>): Promise<StorageNode> {
    return this.request(`/admin/storage-nodes/${id}`, {
      method: 'PUT',
      body: JSON.stringify(updates),
    });
  }

  async deleteStorageNode(id: number): Promise<void> {
    await this.request(`/admin/storage-nodes/${id}`, {
      method: 'DELETE',
    });
  }

  async checkStorageNodeHealth(id: number): Promise<StorageNode> {
    return this.request(`/admin/storage-nodes/${id}/check`, {
      method: 'POST',
    });
  }

  // Cache Management
  async invalidateCache(filePath: string): Promise<{ success: boolean }> {
    return this.request('/admin/invalidate-cache', {
      method: 'POST',
      body: JSON.stringify({ file_path: filePath }),
    });
  }

  async getCacheStats(): Promise<{
    total_files: number;
    total_size_bytes: number;
    cache_hit_rate: number;
  }> {
    return this.request('/admin/cache-stats');
  }

  // Service Registry API
  async getAllServices(): Promise<AllServicesResponse> {
    return this.request('/api/registry/services');
  }

  async getServicesByType(serviceType: 'storage' | 'edge'): Promise<ServicesResponse> {
    return this.request(`/api/registry/services/${serviceType}`);
  }

  async getHealthyServices(serviceType: 'storage' | 'edge'): Promise<ServicesResponse> {
    return this.request(`/api/registry/services/${serviceType}/healthy`);
  }

  async getService(serviceId: string): Promise<ServiceInfo> {
    return this.request(`/api/registry/service/${serviceId}`);
  }
}

export const adminApi = new AdminApiClient();
