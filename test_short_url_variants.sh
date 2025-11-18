#!/bin/bash

# Test Short URL Resolution Variants
# Demonstrates how short URLs automatically support resolution variants

set -e

echo "==========================================="
echo "Short URL Resolution Variants Test"
echo "==========================================="
echo

GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
NC='\033[0m'

echo -e "${BLUE}How it works:${NC}"
echo "  If you have a short URL: /s/abc123"
echo "  You can access different resolutions:"
echo "    /s/abc123        → Original image"
echo "    /s/abc123_480    → 480p variant"
echo "    /s/abc123_640    → 640p variant"
echo "    /s/abc123_800    → 800p variant"
echo "    /s/abc123_1280   → 1280p variant"
echo "    /s/abc123_1920   → 1920p variant"
echo
echo "  Alternative 'stub' format also supported:"
echo "    /s/abc123_stub_480"
echo "    /s/abc123_stub_640"
echo
echo "==========================================="
echo

# Check if server is running
if ! curl -s http://localhost:8080/health > /dev/null 2>&1; then
    echo "CDN server is not running. Please start it first."
    exit 1
fi

echo "Example usage:"
echo

# Example with a known file (if one exists)
echo "1. Upload an image and get its ID"
echo "   curl -X POST http://localhost:8080/upload \\"
echo "     -H \"Authorization: Bearer \$TOKEN\" \\"
echo "     -F \"file=@photo.jpg\""
echo

echo "2. Create a short link"
echo "   curl -X POST http://localhost:8080/files/42/short-links \\"
echo "     -H \"Authorization: Bearer \$TOKEN\" \\"
echo "     -H \"Content-Type: application/json\" \\"
echo "     -d '{}'"
echo
echo "   Response: {\"slug\": \"x7k9m2\", ...}"
echo

echo "3. Access different resolutions:"
echo -e "   ${GREEN}Original:${NC} http://localhost:8080/s/x7k9m2"
echo -e "   ${GREEN}Mobile:${NC}   http://localhost:8080/s/x7k9m2_480"
echo -e "   ${GREEN}Tablet:${NC}   http://localhost:8080/s/x7k9m2_640"
echo -e "   ${GREEN}Desktop:${NC}  http://localhost:8080/s/x7k9m2_1280"
echo

echo "==========================================="
echo "Supported Resolution Variants:"
echo "==========================================="
echo "  480  →  480x360   (Mobile)"
echo "  640  →  640x480   (Tablet)"
echo "  800  →  800x600   (Small Desktop)"
echo "  1280 →  1280x720  (HD)"
echo "  1920 →  1920x1080 (Full HD)"
echo

echo -e "${YELLOW}Note:${NC} Variants are automatically generated when you upload an image."
echo "      The system creates JPEG, WebP, and AVIF versions of each size."
echo

echo "To test with a real image, run: ./test_image_optimization.sh"
echo
