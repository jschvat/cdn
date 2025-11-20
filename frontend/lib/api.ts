const API_BASE_URL = process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8080';
const EDGE_BASE_URL = process.env.NEXT_PUBLIC_EDGE_URL || 'http://localhost:8081';

export interface FileMetadata {
  id: number;
  filename: string;
  content_type: string;
  size: number;
  upload_date: string;
  cdn_url: string;
  thumbnail_url?: string;
  visibility: number; // 0 = private, 1 = unlisted, 2 = public
}

export interface UploadResponse {
  file_id: number;
  filename: string;
  cdn_url: string;
  size: number;
}

export interface Stats {
  total_files: number;
  total_size_bytes: number;
  total_bandwidth_bytes: number;
  unique_visitors: number;
}

export interface ImageVariant {
  file_id: number;
  kind: string;
  label: string;
  filepath: string;
  width: number;
  height: number;
  mime: string;
}

export interface ShortLink {
  slug: string;
  url: string;
  target_kind: string;
  target_label?: string;
  expires_at?: string;
}

class ApiClient {
  private token: string | null = null;

  setToken(token: string) {
    this.token = token;
    if (typeof window !== 'undefined') {
      localStorage.setItem('auth_token', token);
    }
  }

  getToken(): string | null {
    if (this.token) return this.token;
    if (typeof window !== 'undefined') {
      this.token = localStorage.getItem('auth_token');
    }
    return this.token;
  }

  clearToken() {
    this.token = null;
    if (typeof window !== 'undefined') {
      localStorage.removeItem('auth_token');
    }
  }

  private async request<T>(
    endpoint: string,
    options: RequestInit = {}
  ): Promise<T> {
    const token = this.getToken();
    const headers: Record<string, string> = {
      ...(options.headers as Record<string, string>),
    };

    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }

    if (options.body && typeof options.body === 'object' && !(options.body instanceof FormData)) {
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

    // Check if response has content before parsing JSON
    const contentLength = response.headers.get('content-length');
    const contentType = response.headers.get('content-type');

    // If no content or empty body, return undefined (will be cast to T)
    if (contentLength === '0' || (!contentType?.includes('application/json') && !contentLength)) {
      const text = await response.text();
      if (!text || text.trim() === '') {
        return undefined as T;
      }
    }

    return response.json();
  }

  async login(email: string, password: string): Promise<{ access_token: string; refresh_token: string }> {
    const response = await this.request<{ access_token: string; refresh_token: string }>('/auth/login', {
      method: 'POST',
      body: JSON.stringify({ email, password }),
      headers: {
        'Content-Type': 'application/json',
        'X-Requested-With': 'XMLHttpRequest', // CSRF protection header
      },
    });
    this.setToken(response.access_token);
    return response;
  }

  async register(username: string, email: string, password: string): Promise<{ user_id: number }> {
    return this.request('/auth/register', {
      method: 'POST',
      body: JSON.stringify({ username, email, password }),
      headers: {
        'Content-Type': 'application/json',
        'X-Requested-With': 'XMLHttpRequest', // CSRF protection header
      },
    });
  }

  async uploadFile(file: File): Promise<UploadResponse> {
    const formData = new FormData();
    formData.append('file', file);

    const token = this.getToken();
    const headers: Record<string, string> = {
      'X-Requested-With': 'XMLHttpRequest', // CSRF protection header
    };

    if (token) {
      headers['Authorization'] = `Bearer ${token}`;
    }

    const response = await fetch(`${API_BASE_URL}/upload`, {
      method: 'POST',
      headers,
      body: formData,
    });

    if (!response.ok) {
      const errorText = await response.text();
      throw new Error(errorText || `Upload failed: ${response.statusText}`);
    }

    return response.json();
  }

  async getFiles(): Promise<FileMetadata[]> {
    return this.request('/api/files?mine=true');
  }

  async getStats(): Promise<Stats> {
    return this.request('/api/stats');
  }

  async deleteFile(fileId: number): Promise<void> {
    await this.request(`/api/files/${fileId}`, {
      method: 'DELETE',
      headers: {
        'X-Requested-With': 'XMLHttpRequest', // CSRF protection header
      },
    });
  }

  async updateFile(fileId: number, updates: { filename?: string; visibility?: number }): Promise<void> {
    await this.request(`/api/files/${fileId}`, {
      method: 'PATCH',
      body: JSON.stringify(updates),
      headers: {
        'Content-Type': 'application/json',
        'X-Requested-With': 'XMLHttpRequest',
      },
    });
  }

  async getVariants(fileId: number): Promise<ImageVariant[]> {
    return this.request(`/files/${fileId}/list-variants`);
  }

  async createShortLink(
    fileId: number,
    options?: { variant_label?: string; variant_id?: number; expires_in_seconds?: number }
  ): Promise<ShortLink> {
    return this.request(`/files/${fileId}/short-links`, {
      method: 'POST',
      body: JSON.stringify(options || {}),
      headers: {
        'Content-Type': 'application/json',
        'X-Requested-With': 'XMLHttpRequest',
      },
    });
  }

  async getShortLinks(fileId: number): Promise<ShortLink[]> {
    return this.request(`/files/${fileId}/short-links`);
  }
}

export const api = new ApiClient();
export { API_BASE_URL, EDGE_BASE_URL };
