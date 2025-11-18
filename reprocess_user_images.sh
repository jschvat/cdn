#!/bin/bash

# Reprocess all images for a specific user
# This will trigger variant generation for images that don't have variants yet

CDN_URL="${1:-http://localhost:8080}"

echo "==================================="
echo "Image Reprocessing Tool"
echo "==================================="
echo ""

# Prompt for user credentials
if [ -z "$USER_EMAIL" ]; then
  read -p "Enter email: " USER_EMAIL
fi

if [ -z "$USER_PASSWORD" ]; then
  read -sp "Enter password: " USER_PASSWORD
  echo ""
fi

echo ""
echo "CDN URL: $CDN_URL"
echo "User: $USER_EMAIL"
echo ""

# Login and get token
echo "1. Logging in..."
TOKEN_RESPONSE=$(curl -s -X POST "$CDN_URL/auth/login" \
  -H "Content-Type: application/json" \
  -H "X-Requested-With: XMLHttpRequest" \
  -d "{\"email\":\"$USER_EMAIL\",\"password\":\"$USER_PASSWORD\"}")

TOKEN=$(echo "$TOKEN_RESPONSE" | python3 -c "import sys, json; print(json.load(sys.stdin).get('access_token', ''))" 2>/dev/null)

if [ -z "$TOKEN" ]; then
  echo "❌ Failed to login"
  echo "Response: $TOKEN_RESPONSE"
  exit 1
fi

echo "✅ Logged in successfully"
echo "   Token (first 20 chars): ${TOKEN:0:20}..."
echo ""

# Get all files for user
echo "2. Fetching user files..."
echo "   URL: $CDN_URL/api/files?mine=true"

# Test with verbose curl to see what's happening
HTTP_CODE=$(curl -s -w "%{http_code}" -o /tmp/files_response.txt "$CDN_URL/api/files?mine=true" \
  -H "Authorization: Bearer $TOKEN" \
  -H "X-Requested-With: XMLHttpRequest")

FILES_RESPONSE=$(cat /tmp/files_response.txt)
echo "   HTTP Status: $HTTP_CODE"

if [ "$HTTP_CODE" != "200" ]; then
  echo "❌ API request failed with status $HTTP_CODE"
  echo "Response: $FILES_RESPONSE"
  exit 1
fi

# Debug: Show response if it looks like an error
if echo "$FILES_RESPONSE" | grep -q "error\|Error\|BadRequest"; then
  echo "⚠️  API Response: $FILES_RESPONSE"
fi

# Clean up temp file if it exists
rm -f /tmp/reprocess_images.txt

# Parse response
echo "$FILES_RESPONSE" | python3 << 'EOF'
import sys, json

try:
    data = json.load(sys.stdin)

    # Check if it's an error response
    if isinstance(data, dict) and 'error' in data:
        print(f"❌ API Error: {data.get('error')}")
        sys.exit(1)

    if not isinstance(data, list):
        print(f"❌ Unexpected response format. Got: {type(data).__name__}")
        print(f"Response: {data}")
        sys.exit(1)

    print(f"Found {len(data)} files")
    print("")

    for f in data:
        file_id = f['id']
        filename = f['filename']
        content_type = f.get('content_type', 'unknown')

        # Check if it's an image
        is_image = content_type.startswith('image/')

        print(f"  [{file_id}] {filename}")
        print(f"      Type: {content_type} {'(IMAGE)' if is_image else ''}")

        # Save file ID for images
        if is_image:
            with open('/tmp/reprocess_images.txt', 'a') as fp:
                fp.write(f"{file_id}\n")
except json.JSONDecodeError as e:
    print(f"❌ Failed to parse JSON response: {e}")
    print("Raw response:", file=sys.stderr)
    for line in sys.stdin:
        print(line, file=sys.stderr, end='')
    sys.exit(1)
EOF

# Check if we have any images to reprocess
if [ ! -f "/tmp/reprocess_images.txt" ]; then
  echo ""
  echo "❌ No images found for this user"
  exit 0
fi

echo ""
echo "3. Reprocessing images..."
echo ""

while read file_id; do
  echo "  Reprocessing file ID: $file_id"

  REPROCESS_RESPONSE=$(curl -s -X POST "$CDN_URL/admin/reprocess-image/$file_id" \
    -H "Authorization: Bearer $TOKEN" \
    -H "X-Requested-With: XMLHttpRequest")

  # Check response
  if echo "$REPROCESS_RESPONSE" | grep -q "success\|Reprocessing"; then
    echo "    ✅ Submitted for reprocessing"
  else
    echo "    ⚠️  Response: $REPROCESS_RESPONSE"
  fi

  # Small delay to avoid overwhelming the server
  sleep 0.5
done < /tmp/reprocess_images.txt

rm /tmp/reprocess_images.txt

echo ""
echo "==================================="
echo "✅ Reprocessing complete!"
echo "==================================="
echo ""
echo "Wait a few seconds, then check the file details in the UI."
echo "Variants should appear after processing completes."
