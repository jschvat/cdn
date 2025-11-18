import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import "./App.css";

// Materialize CSS types
declare const M: {
  Sidenav: {
    init(elements: NodeListOf<Element> | HTMLElement[], options?: object): void;
  };
  Tabs: {
    init(elements: NodeListOf<Element> | HTMLElement[], options?: object): void;
  };
  Dropdown: {
    init(elements: NodeListOf<Element> | HTMLElement[], options?: object): void;
  };
  toast(options: { html: string; classes?: string }): void;
};

interface ImageVariantSummary {
  file_id: number;
  kind: string;
  label: string;
  filepath: string;
  width: number;
  height: number;
  mime: string;
}

interface UploadResponse {
  inserted: Array<{
    id: number;
    filename: string;
    checksum: string;
    filepath: string;
    thumbnail_filepath?: string | null;
    web_optimized_filepath?: string | null;
    compressed_filepath?: string | null;
  }>;
  deduplicated: Array<{
    id: number;
    filename: string;
    checksum: string;
  }>;
  errors: string[];
  image_variants: ImageVariantSummary[];
}

interface AuthResponse {
  access_token: string;
  refresh_token: string;
}

interface AuthTokens {
  accessToken: string;
  refreshToken: string;
}

interface FileSummary {
  id: number;
  filename: string;
  uploaded_at: string;
  visibility: number;
  thumbnail_filepath?: string | null;
  web_optimized_filepath?: string | null;
  compressed_filepath?: string | null;
}

interface ShortLinkInfo {
  slug: string;
  url: string;
  target_kind: string;
  target_label?: string | null;
  expires_at?: string | null;
}

const VISIBILITY_OPTIONS = [
  { value: 0, label: "Private" },
  { value: 1, label: "Unlisted" },
  { value: 2, label: "Public" },
] as const;

const REFRESH_STORAGE_KEY = "cdn_refresh_token";

const apiBase =
  import.meta.env.VITE_API_BASE_URL?.replace(/\/+$/, "") ??
  "http://127.0.0.1:8080";

const apiUrl = (path: string) => `${apiBase}${path}`;

export function App() {
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  // Navigation - default to account page for non-authenticated users
  const [activePage, setActivePage] = useState<"dashboard" | "library" | "upload" | "account">("account");

  // Upload state
  const [selectedFiles, setSelectedFiles] = useState<FileList | null>(null);
  const [uploading, setUploading] = useState(false);
  const [uploadResult, setUploadResult] = useState<UploadResponse | null>(null);
  const [uploadError, setUploadError] = useState<string | null>(null);

  // Auth state
  const [tokens, setTokens] = useState<AuthTokens | null>(null);
  const [user, setUser] = useState<{ id: number; email: string } | null>(null);
  const [authMode, setAuthMode] = useState<"login" | "register">("login");
  const [authEmail, setAuthEmail] = useState("");
  const [authPassword, setAuthPassword] = useState("");
  const [authError, setAuthError] = useState<string | null>(null);
  const [authLoading, setAuthLoading] = useState(false);
  const [initialRefreshAttempted, setInitialRefreshAttempted] = useState(false);

  // Files state
  const [myFiles, setMyFiles] = useState<FileSummary[]>([]);
  const [myFilesLoading, setMyFilesLoading] = useState(false);
  const [myFilesError, setMyFilesError] = useState<string | null>(null);

  // Short links state
  const [shortLinksCache, setShortLinksCache] = useState<Record<number, ShortLinkInfo[]>>({});
  const [, setShortLinksLoadingId] = useState<number | null>(null);
  const [, setShortLinksError] = useState<string | null>(null);
  const [expandedFileId, setExpandedFileId] = useState<number | null>(null);

  // Variants state
  const [variantsCache, setVariantsCache] = useState<Record<number, ImageVariantSummary[]>>({});
  const [expandedVariantsFileId, setExpandedVariantsFileId] = useState<number | null>(null);

  // Stats state
  const [userStats, setUserStats] = useState<{
    total_files: number;
    public_files: number;
    storage_used: string;
    bandwidth: string;
  } | null>(null);

  // UI state
  const [searchQuery, setSearchQuery] = useState("");
  const [dragOver, setDragOver] = useState(false);

  // Initialize Materialize components
  useEffect(() => {
    const initMaterialize = () => {
      if (typeof M !== "undefined") {
        const sidenavElems = document.querySelectorAll(".sidenav");
        if (sidenavElems.length > 0) {
          M.Sidenav.init(sidenavElems);
        }

        const tabElems = document.querySelectorAll(".tabs");
        if (tabElems.length > 0) {
          M.Tabs.init(tabElems);
        }

        const dropdownElems = document.querySelectorAll(".dropdown-trigger");
        if (dropdownElems.length > 0) {
          M.Dropdown.init(dropdownElems, { coverTrigger: false });
        }
      }
    };

    // Initialize immediately and after a small delay to handle dynamic content
    initMaterialize();
    const timeout = setTimeout(initMaterialize, 100);
    return () => clearTimeout(timeout);
  }, [activePage, authMode]);

  const showToast = useCallback((message: string, isSuccess = true) => {
    if (typeof M !== "undefined") {
      M.toast({
        html: message,
        classes: isSuccess ? "green" : "red",
      });
    }
  }, []);

  const resetUploadState = useCallback(() => {
    setUploadResult(null);
    setUploadError(null);
  }, []);

  const updateTokens = useCallback((next: AuthTokens | null) => {
    setTokens(next);
    if (next) {
      localStorage.setItem(REFRESH_STORAGE_KEY, next.refreshToken);
    } else {
      localStorage.removeItem(REFRESH_STORAGE_KEY);
    }
  }, []);

  const doRefresh = useCallback(
    async (tokenOverride?: string) => {
      const refreshToken =
        tokenOverride ??
        tokens?.refreshToken ??
        localStorage.getItem(REFRESH_STORAGE_KEY);
      if (!refreshToken) {
        return null;
      }

      try {
        const response = await fetch(apiUrl("/auth/refresh"), {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ refresh_token: refreshToken }),
        });

        if (!response.ok) {
          updateTokens(null);
          setUser(null);
          return null;
        }

        const data = (await response.json()) as AuthResponse;
        updateTokens({
          accessToken: data.access_token,
          refreshToken: data.refresh_token,
        });
        return data.access_token;
      } catch {
        updateTokens(null);
        setUser(null);
        return null;
      }
    },
    [tokens?.refreshToken, updateTokens],
  );

  const authorizedFetch = useCallback(
    async (
      path: string,
      options: RequestInit = {},
      retry = true,
    ): Promise<Response> => {
      const init: RequestInit = { ...options };
      const headers = new Headers(options.headers as HeadersInit | undefined);
      if (tokens?.accessToken) {
        headers.set("Authorization", `Bearer ${tokens.accessToken}`);
      }
      // Add CSRF protection header for state-changing requests
      const method = options.method?.toUpperCase() || "GET";
      if (["POST", "PUT", "PATCH", "DELETE"].includes(method)) {
        headers.set("X-Requested-With", "XMLHttpRequest");
      }
      init.headers = headers;

      const response = await fetch(apiUrl(path), init);
      if (
        response.status === 401 &&
        retry &&
        (tokens?.refreshToken || localStorage.getItem(REFRESH_STORAGE_KEY))
      ) {
        const refreshed = await doRefresh();
        if (refreshed) {
          return authorizedFetch(path, options, false);
        }
      }
      return response;
    },
    [tokens?.accessToken, tokens?.refreshToken, doRefresh],
  );

  const loadMyFiles = useCallback(async () => {
    if (!tokens?.accessToken) {
      setMyFiles([]);
      return;
    }

    setMyFilesLoading(true);
    setMyFilesError(null);
    try {
      const response = await authorizedFetch("/files?mine=true");
      if (!response.ok) {
        const text = await response.text();
        throw new Error(text || response.statusText);
      }
      const data = (await response.json()) as FileSummary[];
      setMyFiles(data);
      setShortLinksCache((prev) => {
        const allowed = new Set(data.map((file) => file.id));
        const next: Record<number, ShortLinkInfo[]> = {};
        Object.entries(prev).forEach(([key, value]) => {
          const id = Number(key);
          if (allowed.has(id)) {
            next[id] = value;
          }
        });
        return next;
      });
    } catch (error) {
      if (error instanceof Error) {
        setMyFilesError(error.message);
      } else {
        setMyFilesError("Failed to load files.");
      }
    } finally {
      setMyFilesLoading(false);
    }
  }, [authorizedFetch, tokens?.accessToken]);

  const fetchShortLinksFor = useCallback(
    async (fileId: number) => {
      setShortLinksLoadingId(fileId);
      setShortLinksError(null);
      try {
        const response = await authorizedFetch(`/files/${fileId}/short-links`);
        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || response.statusText);
        }
        const data = (await response.json()) as ShortLinkInfo[];
        setShortLinksCache((prev) => ({ ...prev, [fileId]: data }));
      } catch (error) {
        if (error instanceof Error) {
          setShortLinksError(error.message);
        } else {
          setShortLinksError("Failed to load short links.");
        }
      } finally {
        setShortLinksLoadingId(null);
      }
    },
    [authorizedFetch],
  );

  const fetchVariantsFor = useCallback(
    async (fileId: number) => {
      try {
        const response = await authorizedFetch(`/files/${fileId}/list-variants`);
        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || response.statusText);
        }
        const data = (await response.json()) as ImageVariantSummary[];
        setVariantsCache((prev) => ({ ...prev, [fileId]: data }));
      } catch (error) {
        console.error("Failed to load variants:", error);
      }
    },
    [authorizedFetch],
  );

  const fetchUserStats = useCallback(async () => {
    try {
      const response = await authorizedFetch("/stats");
      if (!response.ok) {
        console.error("Failed to fetch stats");
        return;
      }
      const data = await response.json();
      setUserStats(data);
    } catch (error) {
      console.error("Failed to load user stats:", error);
    }
  }, [authorizedFetch]);

  const fetchMe = useCallback(async () => {
    try {
      const response = await authorizedFetch("/auth/me");
      if (!response.ok) {
        return;
      }
      const data = (await response.json()) as { id: number; email: string };
      setUser({ id: data.id, email: data.email });
    } catch {
      setUser(null);
    }
  }, [authorizedFetch]);

  useEffect(() => {
    if (initialRefreshAttempted) {
      return;
    }
    const stored = localStorage.getItem(REFRESH_STORAGE_KEY);
    if (!stored) {
      setInitialRefreshAttempted(true);
      return;
    }

    (async () => {
      await doRefresh(stored);
      setInitialRefreshAttempted(true);
    })();
  }, [initialRefreshAttempted, doRefresh]);

  useEffect(() => {
    if (!tokens?.accessToken) {
      setUser(null);
      setMyFiles([]);
      setShortLinksCache({});
      return;
    }

    (async () => {
      await fetchMe();
      await loadMyFiles();
      await fetchUserStats();
    })();
  }, [tokens?.accessToken, fetchMe, loadMyFiles, fetchUserStats]);

  const handleFileSelection = useCallback(
    (event: React.ChangeEvent<HTMLInputElement>) => {
      resetUploadState();
      setSelectedFiles(event.target.files);
    },
    [resetUploadState],
  );

  const handleUpload = useCallback(async () => {
    if (!selectedFiles || selectedFiles.length === 0) {
      setUploadError("Please choose at least one file.");
      return;
    }

    const formData = new FormData();
    Array.from(selectedFiles).forEach((file) => {
      formData.append("files", file, file.name);
    });

    setUploading(true);
    setUploadError(null);
    setUploadResult(null);

    try {
      const response = await authorizedFetch("/upload", {
        method: "POST",
        body: formData,
      });

      if (!response.ok) {
        const raw = await response.text();
        throw new Error(raw || response.statusText);
      }

      const data = (await response.json()) as UploadResponse;
      setUploadResult(data);

      if (fileInputRef.current) {
        fileInputRef.current.value = "";
      }
      setSelectedFiles(null);
      if (tokens?.accessToken) {
        await loadMyFiles();
        await fetchUserStats();
      }
      showToast("Files uploaded successfully!", true);

      // Navigate to library after successful upload
      setTimeout(() => {
        setActivePage("library");
      }, 1000);
    } catch (error) {
      if (error instanceof Error) {
        setUploadError(error.message);
      } else {
        setUploadError("Upload failed.");
      }
    } finally {
      setUploading(false);
    }
  }, [selectedFiles, authorizedFetch, tokens?.accessToken, loadMyFiles, fetchUserStats, showToast]);

  const handleAuthSubmit = useCallback(
    async (event: React.FormEvent) => {
      event.preventDefault();
      setAuthError(null);
      setAuthLoading(true);

      const email = authEmail.trim().toLowerCase();
      if (!email || !authPassword) {
        setAuthError("Email and password are required.");
        setAuthLoading(false);
        return;
      }

      try {
        const endpoint = authMode === "register" ? "/auth/register" : "/auth/login";
        const response = await fetch(apiUrl(endpoint), {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ email, password: authPassword }),
        });

        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || response.statusText);
        }

        const data = (await response.json()) as AuthResponse;
        updateTokens({
          accessToken: data.access_token,
          refreshToken: data.refresh_token,
        });
        setAuthPassword("");
        showToast(
          authMode === "register" ? "Registration successful!" : "Logged in successfully!",
          true
        );
        setActivePage("dashboard");
      } catch (error) {
        if (error instanceof Error) {
          setAuthError(error.message);
        } else {
          setAuthError("Authentication failed.");
        }
      } finally {
        setAuthLoading(false);
      }
    },
    [authMode, authEmail, authPassword, updateTokens, showToast],
  );

  const handleLogout = useCallback(async () => {
    if (tokens?.refreshToken) {
      await fetch(apiUrl("/auth/logout"), {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ refresh_token: tokens.refreshToken }),
      }).catch(() => undefined);
    }

    updateTokens(null);
    setUser(null);
    setMyFiles([]);
    setShortLinksCache({});
    showToast("Logged out successfully.", true);
    setActivePage("account");
  }, [tokens, updateTokens, showToast]);

  const handleVisibilityChange = useCallback(
    async (fileId: number, visibility: number) => {
      try {
        const response = await authorizedFetch(`/files/${fileId}`, {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ visibility }),
        });
        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || "Failed to update visibility");
        }
        await loadMyFiles();
        showToast("Visibility updated successfully.", true);
      } catch (error) {
        if (error instanceof Error) {
          showToast(error.message, false);
        } else {
          showToast("Failed to update file.", false);
        }
      }
    },
    [authorizedFetch, loadMyFiles, showToast],
  );

  const handleRename = useCallback(
    async (fileId: number, currentName: string) => {
      const nextName = window.prompt("Enter a new filename", currentName);
      if (!nextName || nextName.trim() === currentName) {
        return;
      }

      try {
        const response = await authorizedFetch(`/files/${fileId}`, {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ filename: nextName.trim() }),
        });
        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || "Failed to rename file");
        }
        await loadMyFiles();
        showToast("File renamed successfully.", true);
      } catch (error) {
        if (error instanceof Error) {
          showToast(error.message, false);
        } else {
          showToast("Failed to rename file.", false);
        }
      }
    },
    [authorizedFetch, loadMyFiles, showToast],
  );

  const handleDeleteFile = useCallback(
    async (fileId: number) => {
      if (!window.confirm("Delete this file and its variants?")) {
        return;
      }

      try {
        const response = await authorizedFetch(`/files/${fileId}`, {
          method: "DELETE",
        });
        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || "Failed to delete file");
        }
        await loadMyFiles();
        await fetchUserStats();
        setShortLinksCache((prev) => {
          const { [fileId]: _omit, ...rest } = prev;
          return rest;
        });
        if (expandedFileId === fileId) {
          setExpandedFileId(null);
        }
        showToast("File deleted successfully.", true);
      } catch (error) {
        if (error instanceof Error) {
          showToast(error.message, false);
        } else {
          showToast("Failed to delete file.", false);
        }
      }
    },
    [authorizedFetch, loadMyFiles, fetchUserStats, expandedFileId, showToast],
  );

  const handleReprocessImage = useCallback(
    async (fileId: number, filename: string) => {
      if (!window.confirm(`Regenerate image variants for "${filename}"?\n\nThis will create thumbnails and optimized versions.`)) {
        return;
      }

      try {
        const response = await authorizedFetch(`/admin/reprocess-image/${fileId}`, {
          method: "POST",
        });
        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || "Failed to reprocess image");
        }
        const result = await response.json();
        showToast(result.message || "Image reprocessing job submitted. Variants will appear shortly.", true);

        // Clear variants cache for this file so it refreshes
        setVariantsCache((prev) => {
          const { [fileId]: _omit, ...rest } = prev;
          return rest;
        });
      } catch (error) {
        if (error instanceof Error) {
          showToast(error.message, false);
        } else {
          showToast("Failed to reprocess image.", false);
        }
      }
    },
    [authorizedFetch, showToast],
  );

  const handleCreateShortLink = useCallback(
    async (fileId: number) => {
      try {
        const response = await authorizedFetch(`/files/${fileId}/short-links`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({}),
        });
        if (!response.ok) {
          const text = await response.text();
          throw new Error(text || "Failed to create short link");
        }
        await fetchShortLinksFor(fileId);
        setExpandedFileId(fileId);
        showToast("Short link created successfully.", true);
      } catch (error) {
        if (error instanceof Error) {
          showToast(error.message, false);
        } else {
          showToast("Failed to create short link.", false);
        }
      }
    },
    [authorizedFetch, fetchShortLinksFor, showToast],
  );

  const handleCopyUrl = useCallback(async (fileId: number) => {
    const url = `${apiBase}/files/${fileId}`;
    try {
      await navigator.clipboard.writeText(url);
      showToast("URL copied to clipboard!", true);
    } catch {
      showToast("Unable to copy URL.", false);
    }
  }, [showToast]);

  // Removed unused handleDownloadFile - images open directly in library

  const handleDragOver = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    setDragOver(true);
  }, []);

  const handleDragLeave = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    setDragOver(false);
  }, []);

  const handleDrop = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    setDragOver(false);
    if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
      resetUploadState();
      setSelectedFiles(e.dataTransfer.files);
    }
  }, [resetUploadState]);

  // Compute stats
  const stats = useMemo(() => {
    if (userStats) {
      return {
        totalFiles: userStats.total_files,
        storageUsed: userStats.storage_used,
        bandwidth: userStats.bandwidth,
        publicFiles: userStats.public_files,
      };
    }
    // Fallback to local calculation if stats haven't loaded yet
    const totalFiles = myFiles.length;
    const publicFiles = myFiles.filter(f => f.visibility === 2).length;
    return {
      totalFiles,
      storageUsed: "Loading...",
      bandwidth: "N/A",
      publicFiles,
    };
  }, [userStats, myFiles]);

  // Filter files by search
  const filteredFiles = useMemo(() => {
    if (!searchQuery.trim()) return myFiles;
    const query = searchQuery.toLowerCase();
    return myFiles.filter(f => f.filename.toLowerCase().includes(query));
  }, [myFiles, searchQuery]);

  // Get recent uploads
  const recentUploads = useMemo(() => {
    return [...myFiles].sort((a, b) =>
      new Date(b.uploaded_at).getTime() - new Date(a.uploaded_at).getTime()
    ).slice(0, 5);
  }, [myFiles]);

  const getVisibilityBadgeClass = (visibility: number) => {
    if (visibility === 0) return "chip grey lighten-3";
    if (visibility === 1) return "chip amber lighten-3";
    return "chip green lighten-3";
  };

  const getVisibilityLabel = (visibility: number) => {
    const option = VISIBILITY_OPTIONS.find(o => o.value === visibility);
    return option?.label || "Unknown";
  };

  const isImage = (filename: string) => {
    const ext = filename.toLowerCase().split(".").pop();
    return ["jpg", "jpeg", "png", "gif", "webp", "avif", "svg"].includes(ext || "");
  };

  // Render Dashboard Page
  const renderDashboard = () => (
    <div className="container" style={{ marginTop: "20px" }}>
      <div className="row">
        <div className="col s12 m6 l3">
          <div className="card hoverable">
            <div className="card-content">
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                <div>
                  <span className="grey-text text-darken-1" style={{ fontSize: "14px" }}>Total Files</span>
                  <h4 style={{ margin: "10px 0 0 0" }}>{stats.totalFiles}</h4>
                </div>
                <i className="material-icons deep-purple-text" style={{ fontSize: "48px" }}>insert_drive_file</i>
              </div>
            </div>
          </div>
        </div>

        <div className="col s12 m6 l3">
          <div className="card hoverable">
            <div className="card-content">
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                <div>
                  <span className="grey-text text-darken-1" style={{ fontSize: "14px" }}>Storage Used</span>
                  <h4 style={{ margin: "10px 0 0 0" }}>{stats.storageUsed}</h4>
                </div>
                <i className="material-icons teal-text" style={{ fontSize: "48px" }}>storage</i>
              </div>
            </div>
          </div>
        </div>

        <div className="col s12 m6 l3">
          <div className="card hoverable">
            <div className="card-content">
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                <div>
                  <span className="grey-text text-darken-1" style={{ fontSize: "14px" }}>Bandwidth</span>
                  <h4 style={{ margin: "10px 0 0 0" }}>{stats.bandwidth}</h4>
                </div>
                <i className="material-icons amber-text text-darken-2" style={{ fontSize: "48px" }}>speed</i>
              </div>
            </div>
          </div>
        </div>

        <div className="col s12 m6 l3">
          <div className="card hoverable">
            <div className="card-content">
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                <div>
                  <span className="grey-text text-darken-1" style={{ fontSize: "14px" }}>Public Files</span>
                  <h4 style={{ margin: "10px 0 0 0" }}>{stats.publicFiles}</h4>
                </div>
                <i className="material-icons green-text" style={{ fontSize: "48px" }}>public</i>
              </div>
            </div>
          </div>
        </div>
      </div>

      <div className="row">
        <div className="col s12 l8">
          <div className="card">
            <div className="card-content">
              <span className="card-title">Recent Uploads</span>
              {recentUploads.length === 0 ? (
                <div style={{ textAlign: "center", padding: "40px 20px" }}>
                  <i className="material-icons grey-text" style={{ fontSize: "64px" }}>cloud_off</i>
                  <p className="grey-text">No files uploaded yet</p>
                </div>
              ) : (
                <ul className="collection">
                  {recentUploads.map(file => (
                    <li className="collection-item avatar" key={file.id}>
                      <i className="material-icons circle deep-purple">insert_drive_file</i>
                      <span className="title">{file.filename}</span>
                      <p>{new Date(file.uploaded_at).toLocaleDateString()}</p>
                      <span className={getVisibilityBadgeClass(file.visibility)}>
                        {getVisibilityLabel(file.visibility)}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </div>
        </div>

        <div className="col s12 l4">
          <div className="card">
            <div className="card-content">
              <span className="card-title">Quick Actions</span>
              <div style={{ display: "flex", flexDirection: "column", gap: "12px", marginTop: "20px" }}>
                <button
                  className="btn waves-effect waves-light deep-purple"
                  onClick={() => setActivePage("upload")}
                  style={{ width: "100%" }}
                >
                  <i className="material-icons left">cloud_upload</i>
                  Upload Files
                </button>
                <button
                  className="btn waves-effect waves-light deep-purple lighten-1"
                  onClick={() => setActivePage("library")}
                  style={{ width: "100%" }}
                >
                  <i className="material-icons left">perm_media</i>
                  Browse Library
                </button>
                <button
                  className="btn waves-effect waves-light deep-purple lighten-2"
                  onClick={loadMyFiles}
                  disabled={myFilesLoading}
                  style={{ width: "100%" }}
                >
                  <i className="material-icons left">refresh</i>
                  {myFilesLoading ? "Refreshing..." : "Refresh Files"}
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );

  // Render Media Library Page
  const renderLibrary = () => (
    <div className="container" style={{ marginTop: "20px" }}>
      <div className="row">
        <div className="col s12">
          <div className="card">
            <div className="card-content">
              <div className="input-field" style={{ margin: 0 }}>
                <i className="material-icons prefix">search</i>
                <input
                  type="text"
                  id="search"
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                />
                <label htmlFor="search">Search files...</label>
              </div>
            </div>
          </div>
        </div>
      </div>

      {myFilesLoading && myFiles.length === 0 && (
        <div style={{ textAlign: "center", padding: "60px 20px" }}>
          <div className="preloader-wrapper big active">
            <div className="spinner-layer spinner-deep-purple-only">
              <div className="circle-clipper left">
                <div className="circle"></div>
              </div>
              <div className="gap-patch">
                <div className="circle"></div>
              </div>
              <div className="circle-clipper right">
                <div className="circle"></div>
              </div>
            </div>
          </div>
          <p style={{ marginTop: "20px" }}>Loading your files...</p>
        </div>
      )}

      {myFilesError && (
        <div className="card-panel red lighten-4 red-text text-darken-4">
          <i className="material-icons left">error</i>
          {myFilesError}
        </div>
      )}

      {!myFilesLoading && filteredFiles.length === 0 && !myFilesError && (
        <div style={{ textAlign: "center", padding: "80px 20px" }}>
          <i className="material-icons grey-text" style={{ fontSize: "96px" }}>folder_open</i>
          <h5 className="grey-text">No files found</h5>
          <p className="grey-text">
            {searchQuery ? "Try a different search query" : "Upload some files to get started!"}
          </p>
        </div>
      )}

      {filteredFiles.length > 0 && (
        <div className="row">
          {filteredFiles.map(file => (
            <div key={file.id} className="col s12 m6 l4">
              <div className="card hoverable">
                <div className="card-image">
                  {isImage(file.filename) ? (
                    <img
                      src={`${apiBase}/files/${file.id}`}
                      alt={file.filename}
                      style={{ height: "200px", objectFit: "cover", width: "100%" }}
                      onError={(e) => {
                        // Fallback to icon if image fails to load
                        e.currentTarget.style.display = 'none';
                        if (e.currentTarget.nextElementSibling) {
                          (e.currentTarget.nextElementSibling as HTMLElement).style.display = 'flex';
                        }
                      }}
                    />
                  ) : null}
                  <div style={{
                    height: "200px",
                    display: isImage(file.filename) ? "none" : "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    backgroundColor: "#f5f5f5"
                  }}>
                    <i className="material-icons grey-text" style={{ fontSize: "80px" }}>
                      {isImage(file.filename) ? "image" :
                       file.filename.match(/\.(mp4|avi|mov|wmv|flv|webm)$/i) ? "videocam" :
                       file.filename.match(/\.(mp3|wav|ogg|m4a|flac)$/i) ? "audiotrack" :
                       file.filename.match(/\.(pdf)$/i) ? "picture_as_pdf" :
                       file.filename.match(/\.(zip|rar|7z|tar|gz)$/i) ? "folder_zip" :
                       "insert_drive_file"}
                    </i>
                  </div>
                </div>
                <div className="card-content">
                  <span className="card-title truncate" title={file.filename}>{file.filename}</span>
                  <p className="grey-text text-darken-1" style={{ fontSize: "12px", marginBottom: "8px" }}>
                    {new Date(file.uploaded_at).toLocaleDateString()}
                  </p>
                  <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
                    <div className={getVisibilityBadgeClass(file.visibility)}>
                      {getVisibilityLabel(file.visibility)}
                    </div>
                    {isImage(file.filename) && (
                      <div className="chip teal lighten-4 teal-text text-darken-2" style={{ fontSize: "11px", height: "24px", lineHeight: "24px" }}>
                        <i className="material-icons tiny" style={{ fontSize: "14px", marginRight: "4px" }}>auto_awesome</i>
                        Optimized
                      </div>
                    )}
                  </div>
                </div>
                <div className="card-action">
                  <button
                    className="btn-flat deep-purple-text waves-effect"
                    onClick={() => handleRename(file.id, file.filename)}
                  >
                    <i className="material-icons left tiny">edit</i>
                    Rename
                  </button>
                  <button
                    className="btn-flat deep-purple-text waves-effect dropdown-trigger"
                    data-target={`dropdown-${file.id}`}
                  >
                    <i className="material-icons left tiny">visibility</i>
                    Visibility
                  </button>
                  <ul id={`dropdown-${file.id}`} className="dropdown-content">
                    {VISIBILITY_OPTIONS.map(option => (
                      <li key={option.value}>
                        <a
                          href="#!"
                          onClick={(e) => {
                            e.preventDefault();
                            handleVisibilityChange(file.id, option.value);
                          }}
                        >
                          {option.label}
                        </a>
                      </li>
                    ))}
                  </ul>
                  <button
                    className="btn-flat deep-purple-text waves-effect"
                    onClick={() => handleCopyUrl(file.id)}
                  >
                    <i className="material-icons left tiny">content_copy</i>
                    Copy URL
                  </button>
                  <button
                    className="btn-flat teal-text waves-effect"
                    onClick={() => {
                      if (expandedFileId === file.id) {
                        setExpandedFileId(null);
                      } else {
                        fetchShortLinksFor(file.id);
                        setExpandedFileId(file.id);
                      }
                    }}
                  >
                    <i className="material-icons left tiny">link</i>
                    Short Links
                  </button>
                  <button
                    className="btn-flat blue-text waves-effect"
                    onClick={() => {
                      if (expandedVariantsFileId === file.id) {
                        setExpandedVariantsFileId(null);
                      } else {
                        fetchVariantsFor(file.id);
                        setExpandedVariantsFileId(file.id);
                      }
                    }}
                  >
                    <i className="material-icons left tiny">photo_library</i>
                    Variants
                  </button>
                  {isImage(file.filename) && (
                    <button
                      className="btn-flat orange-text waves-effect"
                      onClick={() => handleReprocessImage(file.id, file.filename)}
                      title="Regenerate thumbnails and optimized variants"
                    >
                      <i className="material-icons left tiny">refresh</i>
                      Reprocess
                    </button>
                  )}
                  <button
                    className="btn-flat red-text waves-effect"
                    onClick={() => handleDeleteFile(file.id)}
                  >
                    <i className="material-icons left tiny">delete</i>
                    Delete
                  </button>
                </div>
                {/* Short Links Expansion Panel */}
                {expandedFileId === file.id && (
                  <div className="card-content" style={{ paddingTop: 0, borderTop: "1px solid #e0e0e0" }}>
                    <div style={{ marginTop: "10px" }}>
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "10px" }}>
                        <strong>Short Links</strong>
                        <button
                          className="btn-small waves-effect waves-light teal"
                          onClick={() => handleCreateShortLink(file.id)}
                        >
                          <i className="material-icons left">add</i>
                          Create New
                        </button>
                      </div>
                      {shortLinksCache[file.id] && shortLinksCache[file.id].length > 0 ? (
                        <ul style={{ margin: 0 }}>
                          {shortLinksCache[file.id].map((link, idx) => (
                            <li key={idx} style={{
                              padding: "8px 0",
                              borderBottom: idx < shortLinksCache[file.id].length - 1 ? "1px solid #f0f0f0" : "none"
                            }}>
                              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                                <div style={{ flex: 1 }}>
                                  <div style={{ fontSize: "14px", fontFamily: "monospace", color: "#1976d2" }}>
                                    /s/{link.slug}
                                  </div>
                                  {link.target_label && (
                                    <div style={{ fontSize: "12px", color: "#666", marginTop: "2px" }}>
                                      Variant: {link.target_label}
                                    </div>
                                  )}
                                  {link.expires_at && (
                                    <div style={{ fontSize: "12px", color: "#999", marginTop: "2px" }}>
                                      Expires: {new Date(link.expires_at).toLocaleDateString()}
                                    </div>
                                  )}
                                </div>
                                <button
                                  className="btn-small btn-flat waves-effect teal-text"
                                  onClick={async () => {
                                    try {
                                      await navigator.clipboard.writeText(`${apiBase}/s/${link.slug}`);
                                      showToast("Short link copied!", true);
                                    } catch {
                                      showToast("Failed to copy link.", false);
                                    }
                                  }}
                                  title="Copy short link"
                                >
                                  <i className="material-icons">content_copy</i>
                                </button>
                              </div>
                            </li>
                          ))}
                        </ul>
                      ) : (
                        <p className="grey-text" style={{ fontSize: "14px", margin: "10px 0" }}>
                          No short links yet. Click "Create New" to generate one.
                        </p>
                      )}
                    </div>
                  </div>
                )}
                {/* Variants Expansion Panel */}
                {expandedVariantsFileId === file.id && (
                  <div className="card-content" style={{ paddingTop: 0, borderTop: "1px solid #e0e0e0" }}>
                    <div style={{ marginTop: "10px" }}>
                      <strong>Image Variants</strong>
                      {variantsCache[file.id] && variantsCache[file.id].length > 0 ? (
                        <div style={{ marginTop: "10px" }}>
                          <table style={{ width: "100%", fontSize: "13px" }}>
                            <thead>
                              <tr style={{ borderBottom: "2px solid #e0e0e0" }}>
                                <th style={{ padding: "8px", textAlign: "left" }}>Type</th>
                                <th style={{ padding: "8px", textAlign: "left" }}>Label</th>
                                <th style={{ padding: "8px", textAlign: "center" }}>Size</th>
                                <th style={{ padding: "8px", textAlign: "center" }}>Format</th>
                                <th style={{ padding: "8px", textAlign: "center" }}>Action</th>
                              </tr>
                            </thead>
                            <tbody>
                              {variantsCache[file.id].map((variant, idx) => (
                                <tr key={idx} style={{ borderBottom: "1px solid #f0f0f0" }}>
                                  <td style={{ padding: "8px" }}>{variant.kind}</td>
                                  <td style={{ padding: "8px", fontFamily: "monospace", fontSize: "12px" }}>
                                    {variant.label}
                                  </td>
                                  <td style={{ padding: "8px", textAlign: "center" }}>
                                    {variant.width > 0 && variant.height > 0
                                      ? `${variant.width}x${variant.height}`
                                      : "-"}
                                  </td>
                                  <td style={{ padding: "8px", textAlign: "center" }}>
                                    <span style={{
                                      padding: "2px 6px",
                                      borderRadius: "3px",
                                      backgroundColor: "#e3f2fd",
                                      color: "#1976d2",
                                      fontSize: "11px",
                                      fontWeight: "500"
                                    }}>
                                      {variant.mime.split("/")[1]?.toUpperCase() || "UNKNOWN"}
                                    </span>
                                  </td>
                                  <td style={{ padding: "8px", textAlign: "center" }}>
                                    <button
                                      className="btn-small btn-flat waves-effect blue-text"
                                      onClick={() => window.open(`${apiBase}/media/${variant.filepath}`, "_blank")}
                                      title="View variant"
                                    >
                                      <i className="material-icons" style={{ fontSize: "18px" }}>open_in_new</i>
                                    </button>
                                  </td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                        </div>
                      ) : (
                        <p className="grey-text" style={{ fontSize: "14px", margin: "10px 0" }}>
                          No variants available for this file.
                        </p>
                      )}
                    </div>
                  </div>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );

  // Render Upload Page
  const renderUpload = () => (
    <div className="container" style={{ marginTop: "20px" }}>
      <div className="row">
        <div className="col s12 l8 offset-l2">
          <div className="card">
            <div className="card-content">
              <span className="card-title">Upload Files</span>
              <div className="card-panel blue lighten-5 blue-text text-darken-2" style={{ marginBottom: "20px", padding: "12px 16px" }}>
                <i className="material-icons left" style={{ fontSize: "20px", marginRight: "8px" }}>info</i>
                <div style={{ fontSize: "14px" }}>
                  <strong>Automatic Image Optimization Enabled</strong>
                  <div style={{ marginTop: "4px", fontSize: "13px" }}>
                    Images will be automatically processed to generate:
                    <ul style={{ marginLeft: "20px", marginTop: "4px", marginBottom: "0" }}>
                      <li>Thumbnails (128x128 for previews)</li>
                      <li>Web-optimized sizes (1920px, 1280px, 800px)</li>
                      <li>WebP format for better compression</li>
                    </ul>
                  </div>
                </div>
              </div>

              <div
                className={`upload-zone ${dragOver ? "dragover" : ""}`}
                onDragOver={handleDragOver}
                onDragLeave={handleDragLeave}
                onDrop={handleDrop}
                onClick={() => fileInputRef.current?.click()}
                style={{
                  border: "2px dashed #9c27b0",
                  borderRadius: "8px",
                  padding: "60px 20px",
                  textAlign: "center",
                  cursor: "pointer",
                  backgroundColor: dragOver ? "#f3e5f5" : "#fafafa",
                  transition: "all 0.3s ease"
                }}
              >
                <i className="material-icons deep-purple-text" style={{ fontSize: "80px" }}>cloud_upload</i>
                <h5 className="deep-purple-text">Drop files here or click to browse</h5>
                <p className="grey-text">Support for images, videos, and documents</p>
                <input
                  ref={fileInputRef}
                  type="file"
                  multiple
                  onChange={handleFileSelection}
                  style={{ display: "none" }}
                />
              </div>

              {selectedFiles && selectedFiles.length > 0 && (
                <div style={{ marginTop: "20px" }}>
                  <h6>Selected Files ({selectedFiles.length})</h6>
                  <ul className="collection">
                    {Array.from(selectedFiles).map((file, idx) => (
                      <li className="collection-item avatar" key={idx}>
                        <i className="material-icons circle deep-purple">insert_drive_file</i>
                        <span className="title">{file.name}</span>
                        <p>{(file.size / 1024 / 1024).toFixed(2)} MB</p>
                      </li>
                    ))}
                  </ul>
                </div>
              )}

              <div style={{ marginTop: "20px", display: "flex", gap: "12px" }}>
                <button
                  className="btn waves-effect waves-light deep-purple"
                  onClick={handleUpload}
                  disabled={uploading || !selectedFiles || selectedFiles.length === 0}
                >
                  <i className="material-icons left">cloud_upload</i>
                  {uploading ? "Uploading..." : "Upload Files"}
                </button>
                {selectedFiles && (
                  <button
                    className="btn waves-effect waves-light grey"
                    onClick={() => {
                      setSelectedFiles(null);
                      if (fileInputRef.current) fileInputRef.current.value = "";
                    }}
                  >
                    Clear
                  </button>
                )}
              </div>

              {uploadError && (
                <div className="card-panel red lighten-4 red-text text-darken-4" style={{ marginTop: "20px" }}>
                  <i className="material-icons left">error</i>
                  {uploadError}
                </div>
              )}

              {uploadResult && (
                <div style={{ marginTop: "20px" }}>
                  {uploadResult.inserted.length > 0 && (
                    <>
                      <div className="card-panel green lighten-4 green-text text-darken-4">
                        <i className="material-icons left">check_circle</i>
                        <div>
                          <strong>Successfully uploaded {uploadResult.inserted.length} file(s)!</strong>
                          <div style={{ marginTop: "8px", fontSize: "13px" }}>
                            <i className="material-icons left tiny">schedule</i>
                            Image variants are being generated in the background and will appear in the Library shortly.
                          </div>
                        </div>
                      </div>
                    </>
                  )}
                  {uploadResult.deduplicated.length > 0 && (
                    <div className="card-panel blue lighten-4 blue-text text-darken-4">
                      <i className="material-icons left">info</i>
                      {uploadResult.deduplicated.length} duplicate file(s) detected (already exists)
                    </div>
                  )}
                  {uploadResult.errors.length > 0 && (
                    <div className="card-panel red lighten-4 red-text text-darken-4">
                      <i className="material-icons left">error</i>
                      {uploadResult.errors.length} error(s) occurred
                    </div>
                  )}
                </div>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );

  // Render Account Page
  const renderAccount = () => (
    <div className="container" style={{ marginTop: "20px" }}>
      {user ? (
        <div className="row">
          <div className="col s12 l6 offset-l3">
            <div className="card">
              <div className="card-content">
                <span className="card-title">Account Settings</span>
                <p className="grey-text" style={{ marginBottom: "20px" }}>
                  Manage your account details and preferences
                </p>

                <div className="card-panel green lighten-4 green-text text-darken-4">
                  <i className="material-icons left">account_circle</i>
                  <strong>Signed in as:</strong><br />
                  {user.email}
                </div>

                <div style={{ display: "flex", gap: "12px", marginTop: "20px" }}>
                  <button
                    className="btn waves-effect waves-light deep-purple"
                    onClick={loadMyFiles}
                    disabled={myFilesLoading}
                  >
                    <i className="material-icons left">refresh</i>
                    {myFilesLoading ? "Refreshing..." : "Refresh My Files"}
                  </button>
                  <button
                    className="btn waves-effect waves-light red"
                    onClick={handleLogout}
                  >
                    <i className="material-icons left">exit_to_app</i>
                    Log Out
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      ) : (
        <div className="row">
          <div className="col s12 l6 offset-l3">
            <div className="card">
              <div className="card-content">
                <span className="card-title center-align">Welcome</span>

                <ul className="tabs" style={{ marginTop: "20px" }}>
                  <li className="tab col s6">
                    <a
                      href="#login"
                      className={authMode === "login" ? "active deep-purple-text" : ""}
                      onClick={(e) => {
                        e.preventDefault();
                        setAuthMode("login");
                      }}
                    >
                      Log In
                    </a>
                  </li>
                  <li className="tab col s6">
                    <a
                      href="#register"
                      className={authMode === "register" ? "active deep-purple-text" : ""}
                      onClick={(e) => {
                        e.preventDefault();
                        setAuthMode("register");
                      }}
                    >
                      Register
                    </a>
                  </li>
                </ul>

                <form onSubmit={handleAuthSubmit} style={{ marginTop: "30px" }}>
                  <div className="input-field">
                    <i className="material-icons prefix">email</i>
                    <input
                      id="email"
                      type="email"
                      className="validate"
                      value={authEmail}
                      onChange={(e) => setAuthEmail(e.target.value)}
                      autoComplete="email"
                      required
                    />
                    <label htmlFor="email">Email</label>
                  </div>

                  <div className="input-field">
                    <i className="material-icons prefix">lock</i>
                    <input
                      id="password"
                      type="password"
                      className="validate"
                      value={authPassword}
                      onChange={(e) => setAuthPassword(e.target.value)}
                      autoComplete={authMode === "login" ? "current-password" : "new-password"}
                      required
                    />
                    <label htmlFor="password">Password</label>
                  </div>

                  <button
                    type="submit"
                    className="btn waves-effect waves-light deep-purple"
                    style={{ width: "100%", marginTop: "20px" }}
                    disabled={authLoading}
                  >
                    {authLoading ? (
                      <>
                        <span className="spinner-border spinner-border-sm" role="status" aria-hidden="true"></span>
                        Please wait...
                      </>
                    ) : (
                      <>
                        <i className="material-icons left">
                          {authMode === "login" ? "login" : "person_add"}
                        </i>
                        {authMode === "login" ? "Log In" : "Register"}
                      </>
                    )}
                  </button>

                  {authError && (
                    <div className="card-panel red lighten-4 red-text text-darken-4" style={{ marginTop: "20px" }}>
                      <i className="material-icons left">error</i>
                      {authError}
                    </div>
                  )}
                </form>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );

  return (
    <>
      {/* Navbar */}
      <nav className="deep-purple darken-2" style={{ position: "fixed", top: 0, zIndex: 1000 }}>
        <div className="nav-wrapper">
          <a href="#!" onClick={() => setActivePage(user ? "dashboard" : "account")} className="brand-logo" style={{ paddingLeft: "20px" }}>
            <i className="material-icons left">cloud</i>
            Media CDN
          </a>
          <a href="#!" data-target="mobile-nav" className="sidenav-trigger">
            <i className="material-icons">menu</i>
          </a>

          {/* Navigation Links - Desktop */}
          {user && (
            <ul className="left hide-on-med-and-down" style={{ marginLeft: "200px" }}>
              <li className={activePage === "dashboard" ? "active" : ""}>
                <a href="#!" onClick={() => setActivePage("dashboard")} className="waves-effect">
                  <i className="material-icons left">dashboard</i>
                  Dashboard
                </a>
              </li>
              <li className={activePage === "library" ? "active" : ""}>
                <a href="#!" onClick={() => setActivePage("library")} className="waves-effect">
                  <i className="material-icons left">perm_media</i>
                  Library
                </a>
              </li>
              <li className={activePage === "upload" ? "active" : ""}>
                <a href="#!" onClick={() => setActivePage("upload")} className="waves-effect">
                  <i className="material-icons left">cloud_upload</i>
                  Upload
                </a>
              </li>
            </ul>
          )}

          {/* User Menu - Desktop */}
          <ul className="right hide-on-med-and-down" style={{ paddingRight: "20px" }}>
            {user ? (
              <>
                <li className={activePage === "account" ? "active" : ""}>
                  <a href="#!" onClick={() => setActivePage("account")} className="waves-effect">
                    <i className="material-icons left">account_circle</i>
                    {user.email}
                  </a>
                </li>
                <li>
                  <a href="#!" onClick={handleLogout} className="waves-effect">
                    <i className="material-icons">exit_to_app</i>
                  </a>
                </li>
              </>
            ) : (
              <li>
                <a href="#!" onClick={() => setActivePage("account")} className="waves-effect">
                  <i className="material-icons left">login</i>
                  Login
                </a>
              </li>
            )}
          </ul>
        </div>
      </nav>

      {/* Sidenav */}
      <ul className="sidenav" id="mobile-nav">
        <li>
          <div className="user-view" style={{ backgroundColor: "#673ab7" }}>
            <div className="background">
              <img src="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1600 900'%3E%3Cpath fill='%235e35b1' d='M0 0h1600v900H0z'/%3E%3C/svg%3E" alt="background" />
            </div>
            <a href="#!">
              <i className="material-icons white-text large">account_circle</i>
            </a>
            <a href="#!">
              <span className="white-text name">{user?.email || "Guest"}</span>
            </a>
          </div>
        </li>
        <li>
          <a href="#!" onClick={() => setActivePage("dashboard")} className="waves-effect">
            <i className="material-icons">dashboard</i>
            Dashboard
          </a>
        </li>
        <li>
          <a href="#!" onClick={() => setActivePage("library")} className="waves-effect">
            <i className="material-icons">perm_media</i>
            Media Library
          </a>
        </li>
        <li>
          <a href="#!" onClick={() => setActivePage("upload")} className="waves-effect">
            <i className="material-icons">cloud_upload</i>
            Upload
          </a>
        </li>
        <li>
          <a href="#!" onClick={() => setActivePage("account")} className="waves-effect">
            <i className="material-icons">account_circle</i>
            Account
          </a>
        </li>
        <li><div className="divider"></div></li>
        {user && (
          <li>
            <a href="#!" onClick={handleLogout} className="waves-effect">
              <i className="material-icons">exit_to_app</i>
              Log Out
            </a>
          </li>
        )}
      </ul>

      {/* Main Content */}
      <main style={{ paddingTop: "64px", minHeight: "100vh", backgroundColor: "#f5f5f5" }}>
        {activePage === "dashboard" && renderDashboard()}
        {activePage === "library" && renderLibrary()}
        {activePage === "upload" && renderUpload()}
        {activePage === "account" && renderAccount()}
      </main>
    </>
  );
}

export default App;
