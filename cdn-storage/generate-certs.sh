#!/bin/bash
#
# Generate self-signed TLS certificates for storage node
#
# This script creates a self-signed certificate for development/testing.
# For production, use certificates from a trusted CA like Let's Encrypt.

set -e

SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
CERT_DIR="$SCRIPT_DIR/certs"

echo "Generating self-signed TLS certificates..."
echo "Certificate directory: $CERT_DIR"

# Create certs directory if it doesn't exist
mkdir -p "$CERT_DIR"

# Generate private key and certificate
# - RSA 4096-bit key for strong security
# - Valid for 365 days
# - Subject set to localhost for local development
openssl req -x509 -newkey rsa:4096 -nodes \
    -keyout "$CERT_DIR/key.pem" \
    -out "$CERT_DIR/cert.pem" \
    -days 365 \
    -subj "/CN=localhost/O=CDN Storage/C=US" \
    -addext "subjectAltName=DNS:localhost,IP:127.0.0.1"

echo ""
echo "✓ Certificates generated successfully!"
echo ""
echo "Certificate: $CERT_DIR/cert.pem"
echo "Private key: $CERT_DIR/key.pem"
echo ""
echo "To use these certificates:"
echo "1. Set USE_TLS=true in your .env file"
echo "2. Set TLS_CERT_PATH=$CERT_DIR/cert.pem"
echo "3. Set TLS_KEY_PATH=$CERT_DIR/key.pem"
echo ""
echo "Note: These are self-signed certificates for development only."
echo "For production, use certificates from a trusted CA (e.g., Let's Encrypt)."
echo ""
echo "The CDN origin will need to accept self-signed certificates in development."
echo "Set ACCEPT_INVALID_TLS_CERTS=true in the CDN .env for testing."
