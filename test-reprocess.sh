#!/bin/bash
# Script to test image reprocessing endpoint

# Configuration
API_URL="http://localhost:8080"
FILE_ID="${1:-1}"  # Default to file ID 1 if not specified

# Check if JWT token is provided
if [ -z "$JWT_TOKEN" ]; then
    echo "Error: JWT_TOKEN environment variable not set"
    echo "Usage: JWT_TOKEN='your_token_here' ./test-reprocess.sh [file_id]"
    exit 1
fi

echo "Testing reprocess endpoint for file_id: $FILE_ID"
echo "---"

# Make the request
response=$(curl -s -w "\n%{http_code}" \
    -X POST \
    -H "Authorization: Bearer $JWT_TOKEN" \
    "$API_URL/admin/reprocess-image/$FILE_ID")

# Extract HTTP status code (last line)
http_code=$(echo "$response" | tail -n1)

# Extract response body (everything except last line)
body=$(echo "$response" | sed '$d')

echo "HTTP Status: $http_code"
echo "Response:"
echo "$body" | jq '.' 2>/dev/null || echo "$body"

if [ "$http_code" = "200" ]; then
    echo ""
    echo "✓ Reprocessing job submitted successfully!"
    echo "Check the CDN server logs for processing status."
elif [ "$http_code" = "401" ]; then
    echo ""
    echo "✗ Authentication failed. Check your JWT_TOKEN."
elif [ "$http_code" = "403" ]; then
    echo ""
    echo "✗ Forbidden. You don't own this file."
elif [ "$http_code" = "404" ]; then
    echo ""
    echo "✗ File not found."
else
    echo ""
    echo "✗ Unexpected status code."
fi
