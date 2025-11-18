#!/bin/bash

# Simple script to check variant status
# Usage: ./check_variants.sh [file_id] [cdn_url]

FILE_ID="$1"
CDN_URL="${2:-http://localhost:8080}"

echo "==================================="
echo "Image Variants Checker"
echo "==================================="
echo ""

if [ -z "$FILE_ID" ]; then
  read -p "Enter file ID: " FILE_ID
fi

if [ -z "$FILE_ID" ]; then
  echo "Error: File ID is required"
  exit 1
fi

echo "CDN URL: $CDN_URL"
echo "File ID: $FILE_ID"
echo ""

# Ask if user wants to authenticate
read -p "Do you want to check with authentication? (y/n): " USE_AUTH

if [ "$USE_AUTH" = "y" ] || [ "$USE_AUTH" = "Y" ]; then
  read -p "Enter email: " USER_EMAIL
  read -sp "Enter password: " USER_PASSWORD
  echo ""
  echo ""

  # Login and get token
  echo "Logging in..."
  TOKEN_RESPONSE=$(curl -s -X POST "$CDN_URL/auth/login" \
    -H "Content-Type: application/json" \
    -H "X-Requested-With: XMLHttpRequest" \
    -d "{\"email\":\"$USER_EMAIL\",\"password\":\"$USER_PASSWORD\"}")

  TOKEN=$(echo "$TOKEN_RESPONSE" | python3 -c "import sys, json; print(json.load(sys.stdin).get('access_token', ''))" 2>/dev/null)

  if [ -z "$TOKEN" ]; then
    echo "❌ Login failed"
    echo "Falling back to unauthenticated check..."
    echo ""
    RESPONSE=$(curl -s "$CDN_URL/files/$FILE_ID/list-variants")
  else
    echo "✅ Logged in successfully"
    echo ""
    echo "Checking variants with authentication..."
    RESPONSE=$(curl -s "$CDN_URL/files/$FILE_ID/list-variants" \
      -H "Authorization: Bearer $TOKEN")
  fi
else
  echo "Checking without authentication..."
  RESPONSE=$(curl -s "$CDN_URL/files/$FILE_ID/list-variants")
fi

echo "Response:"
echo "$RESPONSE" | python3 -m json.tool 2>/dev/null || echo "$RESPONSE"
echo ""

# Count variants
VARIANT_COUNT=$(echo "$RESPONSE" | python3 -c "import sys, json; print(len(json.load(sys.stdin)))" 2>/dev/null || echo "0")

echo "Total variants: $VARIANT_COUNT"

if [ "$VARIANT_COUNT" = "0" ]; then
  echo ""
  echo "No variants found. Possible reasons:"
  echo "  1. File is not an image"
  echo "  2. Image processing hasn't completed yet"
  echo "  3. Image processing failed"
  echo "  4. Job processor not running"
  echo ""
  echo "To trigger reprocessing (requires admin/owner token):"
  echo "  curl -X POST $CDN_URL/admin/reprocess-image/$FILE_ID \\"
  echo "    -H \"Authorization: Bearer \$TOKEN\" \\"
  echo "    -H \"X-Requested-With: XMLHttpRequest\""
fi
