# CDN Codebase Refactoring Guide

## Overview

This guide provides a step-by-step approach to refactor the CDN codebase to improve code organization, testability, and maintainability.

---

## Backend Refactoring (Rust)

### Phase 1: Configuration Extraction

**Goal:** Move AppConfig and ObjectStorageConfig from handlers.rs to a new config.rs module

**Current Location:** `cdn/src/handlers.rs` lines 90-400

**New File:** `cdn/src/config.rs`

**What to Move:**
```rust
// OLD LOCATION: handlers.rs:90-119
#[derive(Clone)]
pub struct AppConfig {
    uploads_root: PathBuf,
    images_path: PathBuf,
    // ... 19 fields total
}

// OLD LOCATION: handlers.rs:121-400
impl AppConfig {
    pub fn from_env() -> Self { /* ... */ }
    pub fn uploads_root(&self) -> &Path { /* ... */ }
    // ... 280 lines of impl
}

// OLD LOCATION: handlers.rs:280-400
#[derive(Clone)]
struct ObjectStorageConfig {
    bucket: String,
    // ... fields
}

impl ObjectStorageConfig {
    fn from_env() -> Option<Self> { /* ... */ }
}
```

**Expected Result:**
- handlers.rs: 2,985 → 2,785 lines (save 200 lines)
- New config.rs: 200 lines
- handlers.rs imports: `use crate::config::AppConfig;`

**Testing:**
```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_app_config_from_env() {
        // Test configuration loading
    }
}
```

---

### Phase 2: Image Processing Module

**Goal:** Extract all image-related functions from handlers.rs

**Current Functions to Move:**
- `generate_image_derivatives()` (~25 lines)
- `create_webp_lossy_variant()` (~40 lines)
- `create_png_variant()` (~25 lines)
- `create_jpeg_variant()` (~20 lines)
- `create_webp_variant()` (~20 lines)
- `ffmpeg_encode_webp_lossy()` (~20 lines)
- `ffmpeg_encode_avif()` (~20 lines)
- `resize_within_bounds()` (~15 lines)
- Image preset parsing functions (~100 lines)
- Related structs: `ResizePreset`, `ImageVariant`, `ImageDerivatives`, `DerivativeArtifacts`

**New File:** `cdn/src/processors/image.rs`

**Module Structure:**
```rust
// src/processors/mod.rs
pub mod image;
pub mod video;
pub mod audio;

pub use image::ImageProcessor;

// src/processors/image.rs
pub struct ImageProcessor {
    ffmpeg_path: PathBuf,
    enable_webp_lossy: bool,
    webp_quality: u8,
    enable_avif: bool,
    avif_quality: u8,
    presets: Vec<ResizePreset>,
}

impl ImageProcessor {
    pub fn new(config: &AppConfig) -> Self { /* ... */ }
    
    pub async fn generate_derivatives(
        &self,
        image: &DynamicImage,
        output_dir: &Path,
    ) -> Result<ImageDerivatives, Box<dyn Error>> {
        // Previously: generate_image_derivatives()
    }
    
    fn create_webp_lossy_variant(
        &self,
        image: &DynamicImage,
        quality: u8,
    ) -> Result<ImageVariant, Box<dyn Error>> {
        // Previously: create_webp_lossy_variant()
    }
}
```

**Expected Result:**
- handlers.rs: 2,785 → 2,385 lines (save 400 lines)
- New processors/image.rs: 400 lines
- Improved testability: Can test image processing independently

**Usage in handlers.rs:**
```rust
use crate::processors::ImageProcessor;

pub async fn upload_file(...) -> impl Responder {
    let image_processor = ImageProcessor::new(&config);
    let derivatives = image_processor.generate_derivatives(&image, &output_dir).await?;
}
```

---

### Phase 3: Video Processing Module

**Goal:** Extract FFmpeg video functions

**Current Functions to Move:**
- `generate_video_derivatives()` (~25 lines)
- `process_video_derivatives()` (~100 lines)
- `run_ffmpeg()` (~35 lines)
- Video preset parsing (~100 lines)
- Related structs: `VideoPreset`

**New File:** `cdn/src/processors/video.rs`

**Module Structure:**
```rust
// src/processors/video.rs
pub struct VideoProcessor {
    ffmpeg_path: PathBuf,
    presets: Vec<VideoPreset>,
}

impl VideoProcessor {
    pub fn new(config: &AppConfig) -> Self { /* ... */ }
    
    pub async fn generate_variants(
        &self,
        input_path: &Path,
        output_dir: &Path,
    ) -> Result<Vec<Variant>, Box<dyn Error>> {
        // Previously: generate_video_derivatives() + process_video_derivatives()
    }
}
```

**Expected Result:**
- handlers.rs: 2,385 → 2,085 lines (save 300 lines)
- New processors/video.rs: 300 lines

---

### Phase 4: Extract Handler Modules

**Goal:** Create separate handler modules for logical grouping

**Phase 4a: Authentication Handlers**

**New File:** `cdn/src/handlers/auth.rs`

```rust
// src/handlers/auth.rs
use super::*;

#[instrument(skip(pool))]
pub async fn register(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<RegisterRequest>,
) -> impl Responder {
    // Move from handlers.rs:442-527
}

pub async fn login(...) -> impl Responder { /* ... */ }
pub async fn refresh_token(...) -> impl Responder { /* ... */ }
pub async fn logout(...) -> impl Responder { /* ... */ }
pub async fn me(...) -> impl Responder { /* ... */ }
```

**Phase 4b: File Operations Handlers**

**New File:** `cdn/src/handlers/files.rs`

```rust
// src/handlers/files.rs
pub async fn list_files(...) -> impl Responder { /* ... */ }
pub async fn download_file(...) -> impl Responder { /* ... */ }
pub async fn update_file(...) -> impl Responder { /* ... */ }
pub async fn delete_file(...) -> impl Responder { /* ... */ }
pub async fn list_variants(...) -> impl Responder { /* ... */ }
pub async fn resolve_best_variant(...) -> impl Responder { /* ... */ }
```

**Phase 4c: Short Link Handlers**

**New File:** `cdn/src/handlers/short_links.rs`

```rust
// src/handlers/short_links.rs
pub async fn create_short_link(...) -> impl Responder { /* ... */ }
pub async fn resolve_short_link(...) -> impl Responder { /* ... */ }
pub async fn list_short_links(...) -> impl Responder { /* ... */ }
```

**New Structure:**
```
src/
├── handlers/
│   ├── mod.rs (re-exports + utilities)
│   ├── auth.rs (~150 lines)
│   ├── files.rs (~400 lines)
│   ├── short_links.rs (~200 lines)
│   └── admin.rs (~200 lines)
├── handlers.rs → handlers_old.rs (to be deleted after migration)
```

---

## Frontend Refactoring (React/TypeScript)

### Phase 1: Custom Hooks Extraction

**Goal:** Extract state management and API logic into reusable hooks

#### Hook 1: useAuth.ts

**Current Location:** `frontend/src/App.tsx` lines 102-520

**New File:** `frontend/src/hooks/useAuth.ts`

```typescript
// src/hooks/useAuth.ts
export interface UseAuthReturn {
  tokens: AuthTokens | null;
  user: { id: number; email: string } | null;
  authMode: "login" | "register";
  authEmail: string;
  authPassword: string;
  authError: string | null;
  authLoading: boolean;
  setAuthMode: (mode: "login" | "register") => void;
  setAuthEmail: (email: string) => void;
  setAuthPassword: (password: string) => void;
  handleAuthSubmit: (e: React.FormEvent) => Promise<void>;
  handleLogout: () => Promise<void>;
  initialize: () => Promise<void>;
}

export function useAuth(): UseAuthReturn {
  const [tokens, setTokens] = useState<AuthTokens | null>(null);
  const [user, setUser] = useState<{ id: number; email: string } | null>(null);
  const [authMode, setAuthMode] = useState<"login" | "register">("login");
  const [authEmail, setAuthEmail] = useState("");
  const [authPassword, setAuthPassword] = useState("");
  const [authError, setAuthError] = useState<string | null>(null);
  const [authLoading, setAuthLoading] = useState(false);
  
  const doRefresh = useCallback(async () => {
    // Previously in App.tsx
  }, []);
  
  const handleAuthSubmit = useCallback(async (e: React.FormEvent) => {
    // Previously in App.tsx
  }, [authMode, authEmail, authPassword]);
  
  const handleLogout = useCallback(async () => {
    // Previously in App.tsx
  }, [tokens]);
  
  const initialize = useCallback(async () => {
    // Token refresh logic on app mount
  }, []);
  
  useEffect(() => {
    initialize();
  }, [initialize]);
  
  return {
    tokens,
    user,
    authMode,
    authEmail,
    authPassword,
    authError,
    authLoading,
    setAuthMode,
    setAuthEmail,
    setAuthPassword,
    handleAuthSubmit,
    handleLogout,
    initialize,
  };
}
```

#### Hook 2: useFileManager.ts

**Current Location:** `frontend/src/App.tsx` lines 255-612

**New File:** `frontend/src/hooks/useFileManager.ts`

```typescript
// src/hooks/useFileManager.ts
export interface UseFileManagerReturn {
  myFiles: FileSummary[];
  myFilesLoading: boolean;
  myFilesError: string | null;
  loadMyFiles: () => Promise<void>;
  handleVisibilityChange: (fileId: number, newVisibility: number) => Promise<void>;
  handleRename: (fileId: number, newName: string) => Promise<void>;
  handleDeleteFile: (fileId: number) => Promise<void>;
}

export function useFileManager(
  tokens: AuthTokens | null,
  authorizedFetch: (input: RequestInfo, init?: RequestInit) => Promise<Response>,
): UseFileManagerReturn {
  const [myFiles, setMyFiles] = useState<FileSummary[]>([]);
  const [myFilesLoading, setMyFilesLoading] = useState(false);
  const [myFilesError, setMyFilesError] = useState<string | null>(null);
  
  const loadMyFiles = useCallback(async () => {
    if (!tokens) return;
    // Previously in App.tsx: loadMyFiles()
  }, [tokens, authorizedFetch]);
  
  const handleVisibilityChange = useCallback(
    async (fileId: number, newVisibility: number) => {
      // Previously in App.tsx
    },
    [tokens, authorizedFetch, myFiles],
  );
  
  return {
    myFiles,
    myFilesLoading,
    myFilesError,
    loadMyFiles,
    handleVisibilityChange,
    handleRename,
    handleDeleteFile,
  };
}
```

#### Hook 3: useUpload.ts

**Current Location:** `frontend/src/App.tsx` lines 393-453

**New File:** `frontend/src/hooks/useUpload.ts`

```typescript
// src/hooks/useUpload.ts
export function useUpload(
  tokens: AuthTokens | null,
  authorizedFetch: (input: RequestInfo, init?: RequestInit) => Promise<Response>,
  onSuccess?: (result: UploadResponse) => void,
): UseUploadReturn {
  const [selectedFiles, setSelectedFiles] = useState<FileList | null>(null);
  const [uploading, setUploading] = useState(false);
  const [uploadResult, setUploadResult] = useState<UploadResponse | null>(null);
  const [uploadError, setUploadError] = useState<string | null>(null);
  
  const handleFileSelection = useCallback((e: React.ChangeEvent<HTMLInputElement>) => {
    // Previously in App.tsx
  }, []);
  
  const handleUpload = useCallback(async () => {
    // Previously in App.tsx: lines 401-453
  }, [selectedFiles, tokens, authorizedFetch, onSuccess]);
  
  return {
    selectedFiles,
    setSelectedFiles,
    uploading,
    uploadResult,
    uploadError,
    handleFileSelection,
    handleUpload,
    resetUploadState: () => {
      setSelectedFiles(null);
      setUploadResult(null);
      setUploadError(null);
    },
  };
}
```

**Expected Result:**
- App.tsx: 1,536 → 1,200 lines (save 336 lines for hooks)
- New hooks: useAuth.ts (180 lines), useFileManager.ts (150 lines), useUpload.ts (120 lines)
- Improved reusability: Hooks can be used in other components

---

### Phase 2: Component Extraction

**Goal:** Extract render functions into separate React components

#### Component 1: Dashboard.tsx

**Current Location:** `frontend/src/App.tsx` lines 721-845

**New File:** `frontend/src/components/Dashboard.tsx`

```typescript
// src/components/Dashboard.tsx
interface DashboardProps {
  stats: {
    totalFiles: number;
    publicFiles: number;
    storageUsed: string;
    bandwidth: string;
  };
  recentUploads: FileSummary[];
  onUploadClick: () => void;
  onLibraryClick: () => void;
  onRefresh: () => void;
  refreshLoading: boolean;
}

export function Dashboard({
  stats,
  recentUploads,
  onUploadClick,
  onLibraryClick,
  onRefresh,
  refreshLoading,
}: DashboardProps) {
  return (
    <div className="container" style={{ marginTop: "20px" }}>
      {/* Previously renderDashboard() content */}
    </div>
  );
}
```

#### Component 2: Library.tsx

**Current Location:** `frontend/src/App.tsx` lines 848-1158

**New File:** `frontend/src/components/Library.tsx`

```typescript
// src/components/Library.tsx
interface LibraryProps {
  files: FileSummary[];
  loading: boolean;
  error: string | null;
  searchQuery: string;
  onSearchChange: (query: string) => void;
  onVisibilityChange: (fileId: number, visibility: number) => Promise<void>;
  onRename: (fileId: number, name: string) => Promise<void>;
  onDelete: (fileId: number) => Promise<void>;
  onCreateShortLink: (fileId: number, variant?: any) => Promise<void>;
}

export function Library({
  files,
  loading,
  error,
  searchQuery,
  onSearchChange,
  onVisibilityChange,
  onRename,
  onDelete,
  onCreateShortLink,
}: LibraryProps) {
  return (
    <div className="container" style={{ marginTop: "20px" }}>
      {/* Previously renderLibrary() content */}
    </div>
  );
}
```

#### Component 3: Upload.tsx

**Current Location:** `frontend/src/App.tsx` lines 1159-1270

**New File:** `frontend/src/components/Upload.tsx`

```typescript
// src/components/Upload.tsx
interface UploadProps {
  selectedFiles: FileList | null;
  uploading: boolean;
  uploadResult: UploadResponse | null;
  uploadError: string | null;
  onFileSelect: (e: React.ChangeEvent<HTMLInputElement>) => void;
  onUpload: () => Promise<void>;
  onClear: () => void;
  onDragOver: (e: React.DragEvent) => void;
  onDragLeave: (e: React.DragEvent) => void;
  onDrop: (e: React.DragEvent) => void;
}

export function Upload({
  selectedFiles,
  uploading,
  uploadResult,
  uploadError,
  onFileSelect,
  onUpload,
  onClear,
  onDragOver,
  onDragLeave,
  onDrop,
}: UploadProps) {
  return (
    <div className="container" style={{ marginTop: "20px" }}>
      {/* Previously renderUpload() content */}
    </div>
  );
}
```

#### Component 4: Account.tsx

**Current Location:** `frontend/src/App.tsx` lines 1272-1400

**New File:** `frontend/src/components/Account.tsx`

```typescript
// src/components/Account.tsx
interface AccountProps {
  user: { id: number; email: string } | null;
  onLoginRegister: (mode: "login" | "register") => void;
  onLogout: () => Promise<void>;
  refreshLoading: boolean;
  onRefresh: () => Promise<void>;
  // Auth form props
  authMode: "login" | "register";
  authEmail: string;
  authPassword: string;
  authError: string | null;
  authLoading: boolean;
  onAuthEmailChange: (email: string) => void;
  onAuthPasswordChange: (password: string) => void;
  onAuthModeChange: (mode: "login" | "register") => void;
  onAuthSubmit: (e: React.FormEvent) => Promise<void>;
}

export function Account({
  user,
  onLoginRegister,
  onLogout,
  // ... rest of props
}: AccountProps) {
  return (
    <div className="container" style={{ marginTop: "20px" }}>
      {/* Previously renderAccount() content */}
    </div>
  );
}
```

**Expected Result:**
- App.tsx: 1,200 → 250-300 lines (just layout and routing)
- New components: Dashboard.tsx (~250 lines), Library.tsx (~350 lines), Upload.tsx (~200 lines), Account.tsx (~150 lines)
- Improved testability: Can test components independently

---

### Phase 3: Utilities Extraction

**Goal:** Separate API and utility functions

**New File:** `frontend/src/utils/api.ts`

```typescript
// src/utils/api.ts
const apiBase =
  import.meta.env.VITE_API_BASE_URL?.replace(/\/+$/, "") ?? "http://127.0.0.1:8080";

export function apiUrl(path: string): string {
  return `${apiBase}${path}`;
}

export function createAuthorizedFetch(tokens: AuthTokens | null) {
  return async (input: RequestInfo, init?: RequestInit): Promise<Response> => {
    const headers = new Headers(init?.headers);
    if (tokens?.accessToken) {
      headers.set("Authorization", `Bearer ${tokens.accessToken}`);
    }
    return fetch(input, { ...init, headers });
  };
}

export async function fetchUserStats(
  authorizedFetch: (input: RequestInfo, init?: RequestInit) => Promise<Response>,
): Promise<UserStats> {
  const response = await authorizedFetch(apiUrl("/stats"));
  if (!response.ok) throw new Error("Failed to fetch stats");
  return response.json();
}

export async function fetchUser(
  authorizedFetch: (input: RequestInfo, init?: RequestInit) => Promise<Response>,
): Promise<{ id: number; email: string }> {
  const response = await authorizedFetch(apiUrl("/auth/me"));
  if (!response.ok) throw new Error("Failed to fetch user");
  return response.json();
}
```

**New File:** `frontend/src/utils/format.ts`

```typescript
// src/utils/format.ts
export function getVisibilityBadgeClass(visibility: number): string {
  if (visibility === 0) return "chip grey lighten-3";
  if (visibility === 1) return "chip amber lighten-3";
  return "chip green lighten-3";
}

export function getVisibilityLabel(visibility: number): string {
  const options = [
    { value: 0, label: "Private" },
    { value: 1, label: "Unlisted" },
    { value: 2, label: "Public" },
  ];
  return options.find(o => o.value === visibility)?.label || "Unknown";
}

export function isImage(filename: string): boolean {
  const ext = filename.toLowerCase().split(".").pop();
  return ["jpg", "jpeg", "png", "gif", "webp", "avif", "svg"].includes(ext || "");
}
```

---

## Post-Refactoring Structure

### Backend Final Structure

```
src/
├── main.rs (180 lines - unchanged)
├── auth.rs (157 lines - unchanged)
├── models.rs (139 lines - unchanged)
├── cache.rs (120 lines - unchanged)
├── schema.rs (86 lines - unchanged)
├── job_processor.rs (76 lines - unchanged)
├── notification.rs (48 lines - unchanged)
├── db.rs (17 lines - unchanged)
├── config.rs (200 lines - NEW)
├── presets.rs (150 lines - NEW)
├── handlers.rs (500-600 lines - REFACTORED - HTTP routing only)
├── handlers/
│   ├── mod.rs (100 lines - NEW)
│   ├── auth.rs (150 lines - NEW)
│   ├── files.rs (400 lines - NEW)
│   ├── short_links.rs (200 lines - NEW)
│   └── admin.rs (200 lines - NEW)
└── processors/
    ├── mod.rs (50 lines - NEW)
    ├── image.rs (400 lines - NEW)
    ├── video.rs (300 lines - NEW)
    └── audio.rs (200 lines - NEW)
```

### Frontend Final Structure

```
src/
├── App.tsx (250-300 lines - REFACTORED - layout only)
├── main.tsx (230 lines - unchanged)
├── App.css (unchanged)
├── hooks/
│   ├── useAuth.ts (180 lines - NEW)
│   ├── useFileManager.ts (150 lines - NEW)
│   ├── useUpload.ts (120 lines - NEW)
│   ├── useVariants.ts (80 lines - NEW)
│   └── useApi.ts (100 lines - NEW)
├── components/
│   ├── Dashboard.tsx (250 lines - NEW)
│   ├── Library.tsx (350 lines - NEW)
│   ├── Upload.tsx (200 lines - NEW)
│   ├── Account.tsx (150 lines - NEW)
│   └── (UI subcomponents as needed)
└── utils/
    ├── api.ts (80 lines - NEW)
    └── format.ts (50 lines - NEW)
```

---

## Migration Checklist

### Backend

- [ ] Create config.rs with AppConfig and ObjectStorageConfig
- [ ] Create processors/image.rs with image processing logic
- [ ] Create processors/video.rs with video processing logic
- [ ] Create processors/audio.rs with audio processing logic
- [ ] Create handlers/auth.rs with authentication endpoints
- [ ] Create handlers/files.rs with file CRUD operations
- [ ] Create handlers/short_links.rs with short link functions
- [ ] Create handlers/admin.rs with admin functions
- [ ] Update main.rs imports
- [ ] Update handlers.rs to delegate to submodules
- [ ] Run tests for each module
- [ ] Delete old monolithic sections
- [ ] Update documentation

### Frontend

- [ ] Create hooks/useAuth.ts with auth logic
- [ ] Create hooks/useFileManager.ts with file logic
- [ ] Create hooks/useUpload.ts with upload logic
- [ ] Create hooks/useVariants.ts with variant logic
- [ ] Create hooks/useApi.ts with API utilities
- [ ] Create components/Dashboard.tsx
- [ ] Create components/Library.tsx
- [ ] Create components/Upload.tsx
- [ ] Create components/Account.tsx
- [ ] Create utils/api.ts with API functions
- [ ] Create utils/format.ts with formatting utilities
- [ ] Refactor App.tsx to use components and hooks
- [ ] Test all components
- [ ] Update component documentation

---

## Validation Steps

### Backend Validation

```bash
# 1. Compile check
cargo build

# 2. Run tests
cargo test

# 3. Check clippy
cargo clippy

# 4. Verify all modules import correctly
grep -r "use crate::" src/ | head -20

# 5. Count lines to verify reduction
wc -l src/*.rs src/*/*.rs | tail -1
```

### Frontend Validation

```bash
# 1. Type check
npm run type-check

# 2. Run tests (if applicable)
npm test

# 3. Build check
npm run build

# 4. Verify no breaking changes
npm run preview
```

---

## Testing Strategy

### Backend Unit Tests

Create test modules in each file:

```rust
// In src/processors/image.rs
#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_image_processor_creation() {
        // Test ImageProcessor::new()
    }
    
    #[tokio::test]
    async fn test_generate_image_derivatives() {
        // Test generate_derivatives()
    }
}
```

### Frontend Component Tests

Create test files for each component:

```typescript
// src/components/__tests__/Dashboard.test.tsx
import { render, screen } from '@testing-library/react';
import { Dashboard } from '../Dashboard';

describe('Dashboard', () => {
  it('displays total files stat', () => {
    const props = {
      stats: {
        totalFiles: 42,
        publicFiles: 10,
        storageUsed: '100 GB',
        bandwidth: '10 GB',
      },
      recentUploads: [],
      onUploadClick: jest.fn(),
      onLibraryClick: jest.fn(),
      onRefresh: jest.fn(),
      refreshLoading: false,
    };
    
    render(<Dashboard {...props} />);
    expect(screen.getByText('42')).toBeInTheDocument();
  });
});
```

---

## Timeline Estimate

- **Phase 1 (Config & Image):** 2-3 days
- **Phase 2 (Video & Hooks):** 2-3 days
- **Phase 3 (Handler Modules & Components):** 2-3 days
- **Testing & Validation:** 1-2 days
- **Total:** 7-11 days (1.5-2 weeks)

---

## Risk Mitigation

1. **Use git branches:** Create feature branch for each phase
2. **Incremental migration:** Complete one module at a time
3. **Keep old code temporarily:** Don't delete until fully migrated
4. **Frequent testing:** Test after each extraction
5. **Documentation:** Update as you go

---

## Success Criteria

- All tests pass (both unit and integration)
- No compiler/type errors
- File size reduction achieved (handlers.rs: 2,985 → 600 lines)
- Code coverage maintained or improved
- Performance metrics unchanged or improved
- Team understands new structure

