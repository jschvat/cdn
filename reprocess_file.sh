#!/bin/bash

# Reprocess a specific file by ID
# Usage: ./reprocess_file.sh [file_id]

FILE_ID="${1:-8}"
CDN_URL="http://localhost:8080"

echo "==================================="
echo "File Reprocessing Tool"
echo "==================================="
echo ""
echo "File ID: $FILE_ID"
echo "CDN URL: $CDN_URL"
echo ""

# Prompt for user credentials
read -p "Enter email: " USER_EMAIL
read -sp "Enter password: " USER_PASSWORD
echo ""
echo ""

# Login and get token
echo "1. Logging in as $USER_EMAIL..."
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
echo ""

# Trigger reprocessing
echo "2. Triggering reprocessing for file ID $FILE_ID..."
REPROCESS_RESPONSE=$(curl -s -w "\nHTTP_CODE:%{http_code}" -X POST "$CDN_URL/admin/reprocess-image/$FILE_ID" \
  -H "Authorization: Bearer $TOKEN" \
  -H "X-Requested-With: XMLHttpRequest")

# Extract HTTP code
HTTP_CODE=$(echo "$REPROCESS_RESPONSE" | grep "HTTP_CODE:" | cut -d: -f2)
RESPONSE_BODY=$(echo "$REPROCESS_RESPONSE" | sed '/HTTP_CODE:/d')

echo "   HTTP Status: $HTTP_CODE"
echo "   Response: $RESPONSE_BODY"
echo ""

if [ "$HTTP_CODE" = "200" ] || echo "$RESPONSE_BODY" | grep -q "success\|Reprocessing"; then
  echo "✅ Image reprocessing initiated!"
  echo ""
  echo "Wait a few seconds, then check variants with:"
  echo "  ./check_variants.sh $FILE_ID"
else
  echo "❌ Reprocessing failed"
  echo "This could mean:"
  echo "  - You're not the owner of this file"
  echo "  - The file doesn't exist"
  echo "  - The file is not an image"
fi
