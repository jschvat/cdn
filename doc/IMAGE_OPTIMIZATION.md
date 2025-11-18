# Automatic Image Optimization

The CDN automatically generates optimized image variants for all uploaded images, including thumbnails, web-optimized sizes, and modern formats (WebP/AVIF).

## Features

### 1. Automatic Processing

When you upload an image, the CDN automatically:
- ✅ Detects that it's an image by MIME type
- ✅ Submits it to the job processor queue
- ✅ Generates multiple optimized variants
- ✅ Stores all variants with metadata

**No configuration needed** - it just works!

### 2. Generated Variants

For every uploaded image, the system generates:

#### Thumbnail
- **Label**: `thumb-128`
- **Size**: 128x128 (cropped square)
- **Format**: JPEG
- **Quality**: 90%
- **Use case**: Profile pictures, grid thumbnails

#### Web-Optimized Sizes
- **480p**: 480x360 (Quality: 72%)
- **640p**: 640x480 (Quality: 75%)
- **800p**: 800x600 (Quality: 78%)
- **1280p**: 1280x720 (Quality: 80%)
- **1920p**: 1920x1080 (Quality: 82%)

**Smart sizing**: Only generated if original is larger than the target size

#### Modern Formats

For each size variant, the system also generates:
- **WebP**: ~25-35% smaller than JPEG
- **AVIF**: ~50% smaller than JPEG (best compression)

### 3. Short URL Resolution Variants

**Any** public image with a short URL automatically supports resolution variants!

Just append `_XXX` or `_stub_XXX` to the short URL to get a specific resolution:

```
Original:  /s/abc123               → Full resolution
480p:      /s/abc123_480           → 480x360 variant
640p:      /s/abc123_640           → 640x480 variant
800p:      /s/abc123_800           → 800x600 variant
1280p:     /s/abc123_1280          → 1280x720 variant
1920p:     /s/abc123_1920          → 1920x1080 variant

Alternative "stub" format (also supported):
480p:      /s/abc123_stub_480
640p:      /s/abc123_stub_640
1280p:     /s/abc123_stub_1280
```

**How it works**:
1. Upload an image → Variants are automatically generated
2. Create a short link → Get a slug like `x7k9m2`
3. Share with resolution suffix → `/s/x7k9m2_480` serves the mobile version
4. No configuration needed → It just works!

**Example**:
```bash
# 1. Create short link (one time)
curl -X POST http://localhost:8080/files/42/short-links \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{}'

# Response: {"slug": "x7k9m2", "url": "http://localhost:8080/s/x7k9m2", ...}

# 2. Share different resolutions (all work automatically!):
# Original:      http://localhost:8080/s/x7k9m2
# Mobile:        http://localhost:8080/s/x7k9m2_480
# Tablet:        http://localhost:8080/s/x7k9m2_640
# Desktop HD:    http://localhost:8080/s/x7k9m2_1280
# Desktop FHD:   http://localhost:8080/s/x7k9m2_1920

# Alternative stub format:
# Mobile:        http://localhost:8080/s/x7k9m2_stub_480
# Tablet:        http://localhost:8080/s/x7k9m2_stub_640
```

**Important**: The variant must exist (be generated) for the URL to work. Variants are automatically created during upload for images larger than the target size.

## Configuration

### Environment Variables

```bash
# Enable WebP conversion (default: true)
ENABLE_WEBP_LOSSY=true

# WebP quality 1-100 (default: 80)
WEBP_QUALITY=80

# Enable AVIF conversion (default: true)
ENABLE_AVIF=true

# AVIF quality 1-100 (default: 75)
AVIF_QUALITY=75

# Custom presets (optional)
# Format: label:width:height:quality,label:width:height:quality
IMAGE_WEB_PRESETS=mobile:480:360:72,tablet:800:600:78,desktop:1920:1080:82
```

### Default Presets

If `IMAGE_WEB_PRESETS` is not set, the system uses these defaults:

```rust
vec![
    ResizePreset { label: "web-1920", max_width: 1920, max_height: 1080, quality: 82 },
    ResizePreset { label: "web-1280", max_width: 1280, max_height: 720, quality: 80 },
    ResizePreset { label: "web-800",  max_width: 800,  max_height: 600, quality: 78 },
    ResizePreset { label: "web-640",  max_width: 640,  max_height: 480, quality: 75 },
    ResizePreset { label: "web-480",  max_width: 480,  max_height: 360, quality: 72 },
]
```

## API Usage

### Upload Image

```bash
curl -X POST http://localhost:8080/upload \
  -H "Authorization: Bearer $TOKEN" \
  -H "X-Requested-With: XMLHttpRequest" \
  -F "file=@photo.jpg"
```

Response:
```json
{
  "inserted": [{
    "id": 42,
    "filename": "photo.jpg",
    "checksum": "a1b2c3...",
    "content_type": "image/jpeg",
    "file_size": 2456789,
    ...
  }],
  "deduplicated": [],
  "errors": []
}
```

### List Variants

```bash
curl -H "Authorization: Bearer $TOKEN" \
  http://localhost:8080/files/42/list-variants
```

Response:
```json
[
  {
    "id": 1,
    "kind": "thumbnail",
    "label": "thumb-128",
    "filepath": "images/thumbnails/a1/b2/a1b2c3.jpg",
    "width": 128,
    "height": 128,
    "mime": "image/jpeg"
  },
  {
    "id": 2,
    "kind": "web",
    "label": "web-1920",
    "filepath": "images/web/a1/b2/a1b2c3_web-1920.jpg",
    "width": 1920,
    "height": 1080,
    "mime": "image/jpeg"
  },
  {
    "id": 3,
    "kind": "webp",
    "label": "web-1920",
    "filepath": "images/webp/a1/b2/a1b2c3_web-1920.webp",
    "width": 1920,
    "height": 1080,
    "mime": "image/webp"
  },
  ...
]
```

### Download Specific Variant

```bash
# By variant ID
curl -H "Authorization: Bearer $TOKEN" \
  http://localhost:8080/files/42/variants?variant_id=3

# By label
curl -H "Authorization: Bearer $TOKEN" \
  http://localhost:8080/files/42/variants?variant_label=web-640
```

### Create Short Link to Variant

```bash
curl -X POST http://localhost:8080/files/42/short-links \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"variant_label": "web-640"}'
```

## Storage Structure

Variants are stored in organized directories:

```
cdn-storage/storage/
├── images/
│   ├── thumbnails/     # 128x128 thumbnails
│   │   ├── a1/b2/checksum.jpg
│   ├── web/            # JPEG web variants
│   │   ├── a1/b2/checksum_web-480.jpg
│   │   ├── a1/b2/checksum_web-640.jpg
│   │   ├── a1/b2/checksum_web-800.jpg
│   │   ├── a1/b2/checksum_web-1280.jpg
│   │   ├── a1/b2/checksum_web-1920.jpg
│   ├── webp/           # WebP variants
│   │   ├── a1/b2/checksum_web-480.webp
│   │   ├── a1/b2/checksum_web-640.webp
│   │   └── ...
│   └── avif/           # AVIF variants
│       ├── a1/b2/checksum_web-480.avif
│       ├── a1/b2/checksum_web-640.avif
│       └── ...
└── checksum            # Original file
```

## Performance

### Processing Time

Typical processing times for a 2000x1500 JPEG:
- Thumbnail: ~50ms
- Web variants (5 sizes): ~500ms
- WebP conversion (6 variants): ~800ms
- AVIF conversion (6 variants): ~1500ms

**Total**: ~2.8 seconds for 18 optimized variants

### Storage Savings

Example for a 2MB original JPEG (2000x1500):

| Variant | Format | Size | Savings |
|---------|--------|------|---------|
| Original | JPEG | 2.0 MB | - |
| 1920p | JPEG | 450 KB | 77% |
| 1920p | WebP | 310 KB | 84% |
| 1920p | AVIF | 180 KB | 91% |
| 1280p | JPEG | 220 KB | 89% |
| 1280p | WebP | 150 KB | 92% |
| 1280p | AVIF | 95 KB | 95% |
| 640p | JPEG | 65 KB | 97% |
| 640p | WebP | 42 KB | 98% |
| 640p | AVIF | 28 KB | 99% |
| 480p | JPEG | 38 KB | 98% |
| 480p | WebP | 25 KB | 99% |
| 480p | AVIF | 18 KB | 99% |

## Use Cases

### Responsive Images

Serve the right size based on device:

```html
<picture>
  <!-- AVIF (best compression, modern browsers) -->
  <source srcset="http://cdn.example.com/s/abc123_480.avif 480w,
                  http://cdn.example.com/s/abc123_640.avif 640w,
                  http://cdn.example.com/s/abc123_1280.avif 1280w"
          type="image/avif">

  <!-- WebP (good compression, wide support) -->
  <source srcset="http://cdn.example.com/s/abc123_480.webp 480w,
                  http://cdn.example.com/s/abc123_640.webp 640w,
                  http://cdn.example.com/s/abc123_1280.webp 1280w"
          type="image/webp">

  <!-- JPEG (fallback) -->
  <img src="http://cdn.example.com/s/abc123_640"
       srcset="http://cdn.example.com/s/abc123_480 480w,
               http://cdn.example.com/s/abc123_640 640w,
               http://cdn.example.com/s/abc123_1280 1280w"
       sizes="(max-width: 480px) 480px,
              (max-width: 800px) 640px,
              1280px"
       alt="Responsive image">
</picture>
```

### Social Media Sharing

Use appropriate sizes for different platforms:

```javascript
// Twitter Card
<meta property="twitter:image" content="http://cdn.example.com/s/abc123_1280">

// Facebook Open Graph
<meta property="og:image" content="http://cdn.example.com/s/abc123_1920">

// Mobile sharing (smaller, faster load)
<meta property="og:image" content="http://cdn.example.com/s/abc123_640">
```

### Email Images

Use smaller variants to reduce email size:

```html
<!-- Instead of 2MB original, use 65KB 640p variant -->
<img src="http://cdn.example.com/s/abc123_640" alt="Product photo">
```

## Testing

Run the comprehensive test script:

```bash
./test_image_optimization.sh
```

This will:
1. Upload a test image
2. Wait for processing to complete
3. List all generated variants
4. Create a short link
5. Test all size parameters
6. Display a complete summary

## Monitoring

Check job processor logs to monitor image processing:

```bash
# CDN server logs will show:
INFO Processing image: photo.jpg (ID: 42)
INFO Original image size: 2000x1500
INFO Generated thumbnail: images/thumbnails/a1/b2/checksum.jpg
INFO Generated variant: web-1920 (1920x1080)
INFO Generated variant: web-1280 (1280x720)
INFO Generated variant: web-800 (800x600)
INFO Generated variant: web-640 (640x480)
INFO Generated variant: web-480 (480x360)
INFO Successfully processed image: photo.jpg
```

## Troubleshooting

### No Variants Generated

**Problem**: Uploaded image but no variants appear

**Check**:
1. Is it actually an image? (MIME type must be `image/*`)
2. Check job processor logs for errors
3. Verify storage directory permissions
4. Check disk space

### Size Parameter Not Working

**Problem**: `/s/abc123_480` returns 404

**Possible causes**:
1. Variant hasn't been generated yet (wait a few seconds)
2. Original image was smaller than 480p (variant not created)
3. Image processing failed (check logs)

### Slow Processing

**Problem**: Image variants take too long to generate

**Solutions**:
1. Reduce number of variants (disable AVIF if not needed)
2. Lower quality settings
3. Use fewer size presets
4. Add more CPU resources

## Best Practices

1. **Always use short URLs** with size parameters for public sharing
2. **Test with real images** to understand processing time
3. **Monitor storage usage** - variants multiply storage needs
4. **Use AVIF for modern browsers** - best compression
5. **Provide JPEG fallback** - universal compatibility
6. **Cache variant URLs** on the client side
7. **Pre-generate for important images** by uploading them first

## Future Enhancements

Planned improvements:
- [ ] Lazy variant generation (on-demand)
- [ ] Custom preset per file
- [ ] Video thumbnail extraction
- [ ] Progressive JPEG encoding
- [ ] Smart cropping (face detection)
- [ ] Animated WebP/AVIF from GIFs
- [ ] Background removal variants
