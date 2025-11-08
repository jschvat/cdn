#!/bin/bash

# Create Admin Account via SQL
# This script creates an admin user directly in the database
# Useful if the API is not running

set -e

# Configuration
DB_URL="${DATABASE_URL:-postgresql://localhost/cdn_db}"
ADMIN_EMAIL="${ADMIN_EMAIL:-admin@example.com}"
ADMIN_PASSWORD="${ADMIN_PASSWORD:-Admin12345}"

echo "============================================"
echo "Creating Admin Account (via SQL)"
echo "============================================"
echo ""
echo "Database: $DB_URL"
echo "Email: $ADMIN_EMAIL"
echo "Password: $ADMIN_PASSWORD"
echo ""

# Generate password hash using Rust
echo "Generating password hash..."
HASH=$(cat <<EOF | cargo run --manifest-path=../cdn/Cargo.toml --bin hash_password 2>/dev/null || echo ""
$ADMIN_PASSWORD
EOF
)

if [ -z "$HASH" ]; then
    echo "❌ Error: Could not generate password hash"
    echo ""
    echo "Creating a helper Rust program to hash the password..."

    # Create temporary hash program
    TEMP_DIR=$(mktemp -d)
    cat > "$TEMP_DIR/hash.rs" <<'RUST'
use argon2::{Argon2, PasswordHasher};
use argon2::password_hash::SaltString;
use rand::rngs::OsRng;
use base64::Engine;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: hash <password>");
        std::process::exit(1);
    }

    let password = &args[1];
    let mut salt = [0u8; 16];
    rand::RngCore::fill_bytes(&mut OsRng, &mut salt);
    let salt_b64 = base64::engine::general_purpose::STANDARD.encode(salt);

    let argon = Argon2::default();
    let salt_str = SaltString::b64_encode(&salt).unwrap();
    let hash = argon.hash_password(password.as_bytes(), &salt_str).unwrap().to_string();

    println!("{}:{}", salt_b64, hash);
}
RUST

    # Compile and run
    rustc "$TEMP_DIR/hash.rs" -o "$TEMP_DIR/hash" 2>/dev/null || {
        echo "❌ Error: Could not compile password hasher"
        echo "Please use the API script instead: ./create_admin.sh"
        rm -rf "$TEMP_DIR"
        exit 1
    }

    HASH=$("$TEMP_DIR/hash" "$ADMIN_PASSWORD")
    rm -rf "$TEMP_DIR"
fi

echo "✅ Password hash generated"
echo ""

# Insert into database
echo "Inserting admin user into database..."
psql "$DB_URL" <<SQL
INSERT INTO users (email, password_hash, created_at)
VALUES ('$ADMIN_EMAIL', '$HASH', NOW())
ON CONFLICT (email) DO UPDATE
SET password_hash = EXCLUDED.password_hash;
SQL

if [ $? -eq 0 ]; then
    echo ""
    echo "✅ Admin account created/updated successfully!"
    echo ""
    echo "============================================"
    echo "Login Credentials:"
    echo "============================================"
    echo "Email:    $ADMIN_EMAIL"
    echo "Password: $ADMIN_PASSWORD"
    echo ""
    echo "You can now log in at: http://localhost:5173"
else
    echo ""
    echo "❌ Error: Failed to insert user into database"
    echo ""
    echo "Please check:"
    echo "1. PostgreSQL is running"
    echo "2. Database exists: $DB_URL"
    echo "3. Migrations have been run: diesel migration run"
    exit 1
fi

echo ""
echo "Done! 🎉"
