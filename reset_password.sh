#!/bin/bash

# Reset password for a user
# Usage: ./reset_password.sh [email] [new_password]

EMAIL="${1}"
NEW_PASSWORD="${2}"

if [ -z "$EMAIL" ]; then
  read -p "Enter email: " EMAIL
fi

if [ -z "$NEW_PASSWORD" ]; then
  read -sp "Enter new password: " NEW_PASSWORD
  echo ""
fi

echo ""
echo "Resetting password for: $EMAIL"

# Hash the password using Argon2
# We'll use a simple approach - call the register endpoint to see the hash format
# But actually, let's use Python with argon2-cffi to generate the hash

python3 << EOF
import sys
from argon2 import PasswordHasher

try:
    ph = PasswordHasher()
    password_hash = ph.hash("$NEW_PASSWORD")
    print(f"Generated hash: {password_hash}")

    # Now update the database
    import subprocess
    result = subprocess.run([
        'psql',
        '-h', 'localhost',
        '-p', '5433',
        '-U', 'postgres',
        '-d', 'media_cdn',
        '-c', f"UPDATE users SET password_hash = '{password_hash}' WHERE email = '$EMAIL' RETURNING id, email;"
    ], env={'PGPASSWORD': 'postgres'}, capture_output=True, text=True)

    if result.returncode == 0:
        print("✅ Password updated successfully!")
        print(result.stdout)
    else:
        print("❌ Failed to update password")
        print(result.stderr)
        sys.exit(1)

except ImportError:
    print("❌ argon2-cffi not installed. Installing...")
    subprocess.run([sys.executable, '-m', 'pip', 'install', 'argon2-cffi'], check=True)
    print("Please run the script again.")
    sys.exit(1)
EOF
