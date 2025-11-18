# Frontend Image Management Features

## Overview

The frontend now includes comprehensive controls for managing images, variants, visibility, and short URLs. All features are accessible through a "Details" button on each file in the Library page.

## New Features

### 1. File Details Modal

A comprehensive modal dialog that shows:
- File preview (for images)
- File metadata (type, size)
- Visibility settings
- Short URL management
- Image variant viewer

**Access**: Click the "Details" button on any file card in the Library page.

### 2. Visibility Control

Set the visibility level for each file:

- **Private (0)**: Only you can access the file
- **Unlisted (1)**: Anyone with the link can access
- **Public (2)**: File is publicly accessible

**How to use**:
1. Open file details modal
2. Select visibility from the dropdown
3. Changes are saved automatically

**API Endpoint**: `PATCH /api/files/{id}` with body `{"visibility": 0|1|2}`

### 3. Short URL Creation

Create short, shareable URLs for your files.

**Features**:
- One-click short URL generation
- Copy to clipboard
- Open in new tab
- Automatic resolution variant support for images

**Short URL Format**:
```
Original:  http://cdn.example.com/s/x7k9m2
480p:      http://cdn.example.com/s/x7k9m2_480
640p:      http://cdn.example.com/s/x7k9m2_640
800p:      http://cdn.example.com/s/x7k9m2_800
1280p:     http://cdn.example.com/s/x7k9m2_1280
1920p:     http://cdn.example.com/s/x7k9m2_1920
```

Alternative stub format also supported:
```
480p:      http://cdn.example.com/s/x7k9m2_stub_480
```

**How to use**:
1. Open file details modal
2. Click "Create Short URL" button
3. New short URL appears in the list
4. Copy or share the URL
5. Append `_480`, `_640`, etc. for different resolutions

**API Endpoints**:
- Create: `POST /api/files/{id}/short-links` with optional body `{"variant_label": "web-640"}`
- List: `GET /api/files/{id}/short-links`

### 4. Image Variants Viewer

For image files, see all automatically generated variants:

**Variant Types**:
- **Thumbnail**: 128x128 cropped square
- **Web (JPEG)**: 480p, 640p, 800p, 1280p, 1920p
- **WebP**: All web sizes in WebP format
- **AVIF**: All web sizes in AVIF format

**Display**:
- Grouped by format type
- Shows resolution and MIME type
- Refresh button to check for newly generated variants

**Note**: Variants are generated automatically when you upload an image. The process takes a few seconds. If you don't see variants immediately, wait a moment and click the refresh button.

**API Endpoint**: `GET /api/files/{id}/list-variants`

## Technical Details

### New API Client Methods

Added to `lib/api.ts`:

```typescript
// Update file metadata (filename, visibility)
async updateFile(fileId: number, updates: {
  filename?: string;
  visibility?: number
}): Promise<void>

// Get all variants for an image
async getVariants(fileId: number): Promise<ImageVariant[]>

// Create a short URL for a file
async createShortLink(
  fileId: number,
  options?: {
    variant_label?: string;
    variant_id?: number;
    expires_in_seconds?: number;
  }
): Promise<ShortLink>

// List all short URLs for a file
async getShortLinks(fileId: number): Promise<ShortLink[]>
```

### New Components

1. **components/ui/dialog.tsx**: Modal dialog component
2. **components/ui/select.tsx**: Dropdown select component
3. **components/file-details-modal.tsx**: Main file details modal

### Updated Files

1. **app/library/page.tsx**:
   - Added "Details" button to each file card
   - Integrated file details modal
   - File refresh on update

2. **lib/api.ts**:
   - Added `visibility` field to `FileMetadata` interface
   - Added `ImageVariant` and `ShortLink` interfaces
   - Added new API methods

## Usage Examples

### Uploading and Managing an Image

1. **Upload**: Go to Upload page, drag and drop an image
2. **View**: Go to Library page, see your uploaded image
3. **Details**: Click the "Details" button on the image card
4. **Set Visibility**: Choose "Public" from the visibility dropdown
5. **Create Short URL**: Click "Create Short URL" button
6. **Copy URL**: Click copy icon next to the generated URL
7. **Share**: Share the short URL or specific resolutions:
   - Mobile: `{url}_480`
   - Tablet: `{url}_640`
   - Desktop HD: `{url}_1280`
8. **View Variants**: Scroll down in the modal to see all generated image variants

### Managing File Visibility

To make a file private:
1. Open the file details modal
2. Select "Private" from the visibility dropdown
3. File is now only accessible to you

To make a file public:
1. Open the file details modal
2. Select "Public" from the visibility dropdown
3. File is now accessible to everyone

To share with specific people (unlisted):
1. Open the file details modal
2. Select "Unlisted" from the visibility dropdown
3. Create a short URL
4. Share the short URL with specific people
5. Only people with the link can access the file

## Browser Compatibility

All features work in modern browsers:
- Chrome/Edge 90+
- Firefox 88+
- Safari 14+

## Keyboard Shortcuts

- **Escape**: Close the file details modal
- **Tab**: Navigate between controls

## Accessibility

- All buttons have proper ARIA labels
- Modal can be closed with Escape key
- Focus is trapped within the modal when open
- Color contrast meets WCAG AA standards

## Performance

- Modal content loads on demand
- Variants are lazy-loaded when modal opens
- Short links are cached locally after first load
- File list refreshes only when necessary

## Future Enhancements

Potential improvements:
- Batch operations (create multiple short URLs at once)
- Custom short URL slugs
- Short URL analytics (view count, referrers)
- Variant generation on-demand (request specific sizes)
- Direct variant-to-short-URL creation
- QR code generation for short URLs
- Expiring short URLs (already supported by API, needs UI)
