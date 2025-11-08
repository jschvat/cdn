#!/bin/bash

# Create Admin Account Script
# This script creates a default admin user account via the API

set -e

# Configuration
API_URL="${API_URL:-http://127.0.0.1:8080}"
ADMIN_EMAIL="${ADMIN_EMAIL:-admin@example.com}"
ADMIN_PASSWORD="${ADMIN_PASSWORD:-Admin12345!@}"

echo "============================================"
echo "Creating Admin Account"
echo "============================================"
echo ""
echo "API URL: $API_URL"
echo "Email: $ADMIN_EMAIL"
echo "Password: $ADMIN_PASSWORD"
echo ""
echo "Note: You can override these with environment variables:"
echo "  API_URL=http://localhost:8080 ADMIN_EMAIL=admin@test.com ADMIN_PASSWORD=MyPass123 ./create_admin.sh"
echo ""

# Wait for API to be ready
echo "Checking if API is available..."
MAX_RETRIES=30
RETRY_COUNT=0

while ! curl -s "$API_URL/metrics" > /dev/null; do
    RETRY_COUNT=$((RETRY_COUNT + 1))
    if [ $RETRY_COUNT -ge $MAX_RETRIES ]; then
        echo "❌ Error: API is not available at $API_URL"
        echo "Please make sure the backend is running:"
        echo "  cd cdn && cargo run --release"
        exit 1
    fi
    echo "Waiting for API... ($RETRY_COUNT/$MAX_RETRIES)"
    sleep 1
done

echo "✅ API is available"
echo ""

# Register the admin user
echo "Registering admin user..."
RESPONSE=$(curl -s -w "\n%{http_code}" -X POST "$API_URL/auth/register" \
    -H "Content-Type: application/json" \
    -d "{\"email\":\"$ADMIN_EMAIL\",\"password\":\"$ADMIN_PASSWORD\"}")

HTTP_CODE=$(echo "$RESPONSE" | tail -n1)
BODY=$(echo "$RESPONSE" | sed '$d')

if [ "$HTTP_CODE" = "200" ]; then
    echo "✅ Admin account created successfully!"
    echo ""
    echo "============================================"
    echo "Login Credentials:"
    echo "============================================"
    echo "Email:    $ADMIN_EMAIL"
    echo "Password: $ADMIN_PASSWORD"
    echo ""
    echo "Access Token Response:"
    echo "$BODY" | jq '.' 2>/dev/null || echo "$BODY"
    echo ""
    echo "You can now log in at: http://localhost:5173"
elif [ "$HTTP_CODE" = "409" ]; then
    echo "⚠️  Admin account already exists"
    echo ""
    echo "============================================"
    echo "Existing Account Credentials:"
    echo "============================================"
    echo "Email:    $ADMIN_EMAIL"
    echo "Password: $ADMIN_PASSWORD"
    echo ""
    echo "If you forgot the password, you'll need to:"
    echo "1. Delete the user from the database, or"
    echo "2. Use a different email address"
else
    echo "❌ Error: Failed to create admin account (HTTP $HTTP_CODE)"
    echo ""
    echo "Response:"
    echo "$BODY"
    exit 1
fi

echo ""
echo "============================================"
echo "Next Steps:"
echo "============================================"
echo "1. Start the frontend (if not already running):"
echo "   cd frontend && npm run dev"
echo ""
echo "2. Open http://localhost:5173 in your browser"
echo ""
echo "3. Click the Login button in the navbar"
echo ""
echo "4. Enter the credentials above"
echo ""
echo "Done! 🎉"
