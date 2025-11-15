# Image Processing Debugging Guide

## Overview

The CDN now includes automatic image processing that generates:
- **Thumbnails**: 128x128 cropped squares for previews
- **Web-optimized variants**: 1920px, 1280px, and 800px (maintaining aspect ratio)
- **WebP versions**: Modern format for better compression

## How It Works

1. When an image is uploaded via `/upload`, a background job is submitted
2. The `JobProcessor` worker picks up the job
3. Image processing happens in a blocking task (CPU-intensive work)
4. Generated variants are saved to disk and database (`image_variants` table)
5. Variants can be queried via `/files/{file_id}/list-variants`

## Troubleshooting: No Variants Generated

If you uploaded an image but don't see any variants, follow these steps:

### Step 1: Check Server Logs

Look for these log messages when the server starts:
```
Job worker started
```

When you upload an image, you should see:
```
Submitting job to processor: ProcessImage { file: File { ... } }
Job successfully submitted to queue
Processing job: ProcessImage { file: File { ... } }
Processing image: filename.jpg (ID: X)
Original image size: 1920x1080
Generated thumbnail: images/thumbnails/ab/cd/...
Generated web variant web-1280: images/web_optimized/ab/cd/...
...
Saving 4 variants to database for file_id X
Successfully saved all variants to database
Successfully processed image: filename.jpg
```

If you DON'T see these messages:
- The job worker may not be running
- The job may not have been submitted
- An error occurred (check for error logs)

### Step 2: Check Database

Query the `image_variants` table:

```sql
SELECT * FROM image_variants WHERE file_id = YOUR_FILE_ID;
```

If empty, the variants were never created or insertion failed.

### Step 3: Check File System

Variants are stored in:
```
UPLOADS_ROOT/
  images/
    thumbnails/{checksum[0..2]}/{checksum[2..4]}/{checksum}.jpg
    web_optimized/{checksum[0..2]}/{checksum[2..4]}/{checksum}_web-1280.jpg
    webp/{checksum[0..2]}/{checksum[2..4]}/{checksum}.webp
```

Example for checksum `abc123...`:
```
uploads/images/thumbnails/ab/c1/abc123....jpg
```

### Step 4: Manual Reprocessing

For images uploaded before the feature was implemented, or if processing failed, you can manually trigger reprocessing:

#### Using the Test Script

```bash
# First, get your JWT token by logging in
JWT_TOKEN='your_access_token_here' ./test-reprocess.sh FILE_ID
```

Example:
```bash
JWT_TOKEN='eyJhbGc...' ./test-reprocess.sh 1
```

#### Using curl directly

```bash
curl -X POST \
  -H "Authorization: Bearer YOUR_TOKEN" \
  http://localhost:8080/admin/reprocess-image/FILE_ID
```

#### Expected Response

Success (200):
```json
{
  "message": "Image reprocessing job submitted",
  "file_id": 1,
  "filename": "example.jpg"
}
```

Errors:
- **401**: Invalid or missing authentication token
- **403**: You don't own this file
- **404**: File doesn't exist
- **400**: File is not an image

### Step 5: Common Issues

#### Issue: "File not found" in logs
**Cause**: The file path in the database doesn't point to a valid file
**Solution**: Check that `files.filepath` exists on disk

#### Issue: "Failed to decode image"
**Cause**: The file is corrupted or not a valid image format
**Solution**: Re-upload the file

#### Issue: No logs at all
**Cause**: Job worker isn't running
**Solution**: Check that `JobProcessor::new()` is called in `main.rs` and the worker task spawned

#### Issue: "Failed to create directory"
**Cause**: Permission issues or invalid path
**Solution**: Check UPLOADS_ROOT permissions and ensure the directory is writable

#### Issue: Variants created but not showing in frontend
**Cause**: Frontend not querying the variants endpoint
**Solution**: Check that `/files/{file_id}/list-variants` returns data

## Logging Configuration

To see debug-level logs (more verbose):

```bash
# In your .env file or environment
RUST_LOG=debug

# Or for specific modules
RUST_LOG=cdn::job_processor=debug,cdn::handlers::files=debug
```

## Database Schema

The `image_variants` table:

```sql
CREATE TABLE image_variants (
    id SERIAL PRIMARY KEY,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    kind VARCHAR(50) NOT NULL,  -- 'thumbnail', 'web_optimized', 'webp'
    label VARCHAR(50) NOT NULL, -- 'thumb-128', 'web-1280', 'webp-original'
    filepath TEXT NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    mime VARCHAR(100) NOT NULL,
    created_at TIMESTAMP NOT NULL DEFAULT NOW()
);
```

## API Endpoints

### List Variants
```
GET /files/{file_id}/list-variants
Authorization: Bearer {token}
```

### Get Best Variant
```
GET /files/{file_id}/variants?width=800&format=webp
Authorization: Bearer {token}
```

### Reprocess Image (Admin)
```
POST /admin/reprocess-image/{file_id}
Authorization: Bearer {token}
```

## Next Steps

If variants are still not appearing after following this guide:

1. Check that the image file actually exists on disk
2. Verify PostgreSQL is running and accessible
3. Look for any panic messages in the logs
4. Try uploading a new test image and watch the logs in real-time
5. Query the database directly to see if variants are being inserted

For additional help, check the server logs with:
```bash
RUST_LOG=debug cargo run --bin cdn
```
