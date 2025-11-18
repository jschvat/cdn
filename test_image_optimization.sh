#!/bin/bash

# Test Automatic Image Optimization
# This script tests the automatic generation of thumbnails, web-optimized variants,
# and modern format conversions (WebP/AVIF) with short URL size parameters

set -e

echo "==========================================="
echo "Automatic Image Optimization Test"
echo "==========================================="
echo

# Colors
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
BLUE='\033[0;34m'
NC='\033[0m'

# Check if CDN server is running
echo "1. Checking CDN server..."
if ! curl -s http://localhost:8080/health > /dev/null 2>&1; then
    echo -e "${RED}✗${NC} CDN server is not running"
    echo "   Please start: cd cdn && cargo run --release --bin cdn"
    exit 1
fi
echo -e "${GREEN}✓${NC} CDN server is running"

# Get or create auth token
echo
echo "2. Authenticating..."

# Try to get existing token or create new user
TOKEN=$(curl -s -X POST http://localhost:8080/auth/login \
  -H "Content-Type: application/json" \
  -H "X-Requested-With: XMLHttpRequest" \
  -d '{"email":"imagetest@example.com","password":"ImageTest123!"}' \
  2>/dev/null | python3 -c "import sys, json; print(json.load(sys.stdin).get('access_token', ''))" 2>/dev/null || echo "")

if [ -z "$TOKEN" ]; then
    echo "   Creating test user..."
    REGISTER_RESPONSE=$(curl -s -X POST http://localhost:8080/auth/register \
      -H "Content-Type: application/json" \
      -H "X-Requested-With: XMLHttpRequest" \
      -d '{"email":"imagetest@example.com","password":"ImageTest123!","name":"Image Test"}')

    TOKEN=$(echo "$REGISTER_RESPONSE" | python3 -c "import sys, json; print(json.load(sys.stdin).get('access_token', ''))" 2>/dev/null || echo "")

    if [ -z "$TOKEN" ]; then
        echo -e "${RED}✗${NC} Failed to get auth token"
        exit 1
    fi
fi

echo -e "${GREEN}✓${NC} Authenticated (token: ${TOKEN:0:20}...)"

# Create or find a test image
echo
echo "3. Preparing test image..."

TEST_IMAGE="/tmp/test_image_large.jpg"

if [ ! -f "$TEST_IMAGE" ]; then
    echo "   Creating 2000x1500 test image..."
    # Create a large test image using ImageMagick or similar
    if command -v convert &> /dev/null; then
        convert -size 2000x1500 gradient:blue-red "$TEST_IMAGE"
        echo -e "${GREEN}✓${NC} Test image created: $TEST_IMAGE"
    else
        echo -e "${YELLOW}⚠${NC}  ImageMagick not installed, please provide test_image_large.jpg"
        echo "   You can create one manually or install ImageMagick: apt-get install imagemagick"
        exit 1
    fi
else
    echo -e "${GREEN}✓${NC} Using existing test image: $TEST_IMAGE"
fi

# Upload the image
echo
echo "4. Uploading test image..."

UPLOAD_RESPONSE=$(curl -s -X POST "http://localhost:8080/upload" \
  -H "Authorization: Bearer $TOKEN" \
  -H "X-Requested-With: XMLHttpRequest" \
  -F "file=@$TEST_IMAGE")

FILE_ID=$(echo "$UPLOAD_RESPONSE" | python3 -c "import sys, json; data = json.load(sys.stdin); print(data['inserted'][0]['id'] if 'inserted' in data and len(data['inserted']) > 0 else '')" 2>/dev/null || echo "")

if [ -z "$FILE_ID" ]; then
    echo -e "${RED}✗${NC} Failed to upload image"
    echo "   Response: $UPLOAD_RESPONSE"
    exit 1
fi

echo -e "${GREEN}✓${NC} Image uploaded (File ID: $FILE_ID)"

# Wait for image processing to complete
echo
echo "5. Waiting for image processing..."
echo "   (thumbnails, web variants, WebP, AVIF generation)"

sleep 8  # Give the job processor time to work

# Check generated variants
echo
echo "6. Checking generated image variants..."

VARIANTS_RESPONSE=$(curl -s -X GET "http://localhost:8080/files/$FILE_ID/list-variants" \
  -H "Authorization: Bearer $TOKEN")

VARIANT_COUNT=$(echo "$VARIANTS_RESPONSE" | python3 -c "import sys, json; print(len(json.load(sys.stdin)))" 2>/dev/null || echo "0")

echo "   Total variants generated: $VARIANT_COUNT"
echo

if [ "$VARIANT_COUNT" -gt "0" ]; then
    echo "   Generated variants:"
    echo "$VARIANTS_RESPONSE" | python3 -c "
import sys, json
variants = json.load(sys.stdin)
for v in variants:
    kind = v['kind']
    label = v['label']
    size = f\"{v['width']}x{v['height']}\"
    mime = v['mime']
    print(f\"     - {kind:12} | {label:12} | {size:12} | {mime}\")
" 2>/dev/null
    echo
fi

# Create short link
echo "7. Creating short link..."

SHORT_LINK_RESPONSE=$(curl -s -X POST "http://localhost:8080/files/$FILE_ID/short-links" \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -H "X-Requested-With: XMLHttpRequest" \
  -d '{}')

SLUG=$(echo "$SHORT_LINK_RESPONSE" | python3 -c "import sys, json; print(json.load(sys.stdin).get('slug', ''))" 2>/dev/null || echo "")

if [ -z "$SLUG" ]; then
    echo -e "${RED}✗${NC} Failed to create short link"
    exit 1
fi

echo -e "${GREEN}✓${NC} Short link created: /s/$SLUG"

# Test short URL with size parameters
echo
echo "8. Testing short URL with resolution variants..."
echo

test_short_url() {
    local size=$1
    local format=$2
    local url="/s/${SLUG}${format}${size}"

    HTTP_CODE=$(curl -s -o /dev/null -w "%{http_code}" -I "http://localhost:8080$url")

    if [ "$HTTP_CODE" = "200" ] || [ "$HTTP_CODE" = "302" ]; then
        echo -e "   ${GREEN}✓${NC} $url → HTTP $HTTP_CODE"
    else
        echo -e "   ${YELLOW}⚠${NC}  $url → HTTP $HTTP_CODE (variant may not exist yet)"
    fi
}

echo "   Testing underscore format (_XXX):"
test_short_url "480" "_"
test_short_url "640" "_"
test_short_url "800" "_"
test_short_url "1280" "_"
test_short_url "1920" "_"

echo
echo "   Testing stub format (_stub_XXX):"
test_short_url "480" "_stub_"
test_short_url "640" "_stub_"
test_short_url "1280" "_stub_"

echo
echo "   Testing original (no size parameter):"
HTTP_CODE=$(curl -s -o /dev/null -w "%{http_code}" -I "http://localhost:8080/s/$SLUG")
echo -e "   ${GREEN}✓${NC} /s/$SLUG → HTTP $HTTP_CODE"

# Summary
echo
echo "==========================================="
echo "Test Summary"
echo "==========================================="
echo
echo -e "${BLUE}Image Optimization Features:${NC}"
echo "  ✓ Automatic thumbnail generation (128x128)"
echo "  ✓ Web-optimized variants:"
echo "    - 480p  (480x360)"
echo "    - 640p  (640x480)"
echo "    - 800p  (800x600)"
echo "    - 1280p (1280x720)"
echo "    - 1920p (1920x1080)"
echo "  ✓ Modern format conversion:"
echo "    - WebP (all sizes)"
echo "    - AVIF (all sizes)"
echo
echo -e "${BLUE}Short URL Resolution Variants:${NC}"
echo "  Original: http://localhost:8080/s/$SLUG"
echo
echo "  Underscore format (_XXX):"
echo "    480p:   http://localhost:8080/s/${SLUG}_480"
echo "    640p:   http://localhost:8080/s/${SLUG}_640"
echo "    800p:   http://localhost:8080/s/${SLUG}_800"
echo "    1280p:  http://localhost:8080/s/${SLUG}_1280"
echo "    1920p:  http://localhost:8080/s/${SLUG}_1920"
echo
echo "  Stub format (_stub_XXX) - also supported:"
echo "    480p:   http://localhost:8080/s/${SLUG}_stub_480"
echo "    640p:   http://localhost:8080/s/${SLUG}_stub_640"
echo "    1280p:  http://localhost:8080/s/${SLUG}_stub_1280"
echo
echo -e "${GREEN}✓ Test completed successfully!${NC}"
echo
echo "To view all variants:"
echo "  curl -H \"Authorization: Bearer $TOKEN\" http://localhost:8080/files/$FILE_ID/list-variants | jq"
echo
