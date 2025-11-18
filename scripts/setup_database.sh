#!/bin/bash

# ================================================
# CDN Database Setup Script
# ================================================
# This script creates the database and applies the unified schema
# for a fresh installation of the CDN system.
# ================================================

set -e  # Exit on error

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Default values (can be overridden with environment variables)
DB_NAME="${DB_NAME:-cdn_db}"
DB_USER="${DB_USER:-cdn_user}"
DB_PASSWORD="${DB_PASSWORD:-}"
DB_HOST="${DB_HOST:-localhost}"
DB_PORT="${DB_PORT:-5432}"
POSTGRES_USER="${POSTGRES_USER:-postgres}"

echo -e "${GREEN}==================================="
echo "CDN Database Setup"
echo -e "===================================${NC}"

# Check if running as postgres user or with sudo
if [ -z "$DB_PASSWORD" ]; then
    echo -e "${YELLOW}Note: DB_PASSWORD not set. You may be prompted for passwords.${NC}"
fi

# Check if psql is installed
if ! command -v psql &> /dev/null; then
    echo -e "${RED}Error: psql is not installed. Please install PostgreSQL client tools.${NC}"
    exit 1
fi

# Step 1: Create database and user
echo -e "\n${GREEN}Step 1: Creating database and user...${NC}"

if [ -n "$DB_PASSWORD" ]; then
    # Use provided password
    PGPASSWORD="${PGPASSWORD:-}" psql -h "$DB_HOST" -p "$DB_PORT" -U "$POSTGRES_USER" -c "CREATE DATABASE $DB_NAME;" || echo "Database may already exist"
    PGPASSWORD="${PGPASSWORD:-}" psql -h "$DB_HOST" -p "$DB_PORT" -U "$POSTGRES_USER" -c "CREATE USER $DB_USER WITH ENCRYPTED PASSWORD '$DB_PASSWORD';" || echo "User may already exist"
    PGPASSWORD="${PGPASSWORD:-}" psql -h "$DB_HOST" -p "$DB_PORT" -U "$POSTGRES_USER" -c "GRANT ALL PRIVILEGES ON DATABASE $DB_NAME TO $DB_USER;"
    PGPASSWORD="${PGPASSWORD:-}" psql -h "$DB_HOST" -p "$DB_PORT" -U "$POSTGRES_USER" -d "$DB_NAME" -c "GRANT ALL ON SCHEMA public TO $DB_USER;"
    PGPASSWORD="${PGPASSWORD:-}" psql -h "$DB_HOST" -p "$DB_PORT" -U "$POSTGRES_USER" -d "$DB_NAME" -c "ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON TABLES TO $DB_USER;"
    PGPASSWORD="${PGPASSWORD:-}" psql -h "$DB_HOST" -p "$DB_PORT" -U "$POSTGRES_USER" -d "$DB_NAME" -c "ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON SEQUENCES TO $DB_USER;"
else
    # Interactive mode
    psql -h "$DB_HOST" -p "$DB_PORT" -U "$POSTGRES_USER" <<EOF
CREATE DATABASE $DB_NAME;
CREATE USER $DB_USER WITH ENCRYPTED PASSWORD '$(read -sp "Enter password for $DB_USER: " pwd; echo $pwd)';
GRANT ALL PRIVILEGES ON DATABASE $DB_NAME TO $DB_USER;
\c $DB_NAME
GRANT ALL ON SCHEMA public TO $DB_USER;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON TABLES TO $DB_USER;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON SEQUENCES TO $DB_USER;
EOF
fi

echo -e "${GREEN}✓ Database and user created${NC}"

# Step 2: Apply unified schema
echo -e "\n${GREEN}Step 2: Applying unified schema...${NC}"

# Get the directory where this script is located
SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
SCHEMA_FILE="$PROJECT_ROOT/cdn/migrations/unified_schema.sql"

if [ ! -f "$SCHEMA_FILE" ]; then
    echo -e "${RED}Error: Schema file not found at $SCHEMA_FILE${NC}"
    exit 1
fi

if [ -n "$DB_PASSWORD" ]; then
    PGPASSWORD="$DB_PASSWORD" psql -h "$DB_HOST" -p "$DB_PORT" -U "$DB_USER" -d "$DB_NAME" -f "$SCHEMA_FILE"
else
    psql -h "$DB_HOST" -p "$DB_PORT" -U "$DB_USER" -d "$DB_NAME" -f "$SCHEMA_FILE"
fi

echo -e "${GREEN}✓ Schema applied successfully${NC}"

# Step 3: Verify installation
echo -e "\n${GREEN}Step 3: Verifying installation...${NC}"

TABLE_COUNT=$(PGPASSWORD="${DB_PASSWORD:-}" psql -h "$DB_HOST" -p "$DB_PORT" -U "$DB_USER" -d "$DB_NAME" -t -c "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_type = 'BASE TABLE';" | tr -d ' ')

if [ "$TABLE_COUNT" -eq 10 ]; then
    echo -e "${GREEN}✓ All 10 tables created successfully${NC}"
else
    echo -e "${YELLOW}Warning: Expected 10 tables, found $TABLE_COUNT${NC}"
fi

# Step 4: Update .env file
echo -e "\n${GREEN}Step 4: Updating .env file...${NC}"

ENV_FILE="$PROJECT_ROOT/cdn/.env"

if [ -n "$DB_PASSWORD" ]; then
    DATABASE_URL="postgresql://$DB_USER:$DB_PASSWORD@$DB_HOST:$DB_PORT/$DB_NAME"
else
    DATABASE_URL="postgresql://$DB_USER:<password>@$DB_HOST:$DB_PORT/$DB_NAME"
fi

if [ -f "$ENV_FILE" ]; then
    if grep -q "^DATABASE_URL=" "$ENV_FILE"; then
        echo -e "${YELLOW}DATABASE_URL already exists in .env file${NC}"
        echo -e "Please update it manually to: ${GREEN}$DATABASE_URL${NC}"
    else
        echo "DATABASE_URL=$DATABASE_URL" >> "$ENV_FILE"
        echo -e "${GREEN}✓ DATABASE_URL added to .env file${NC}"
    fi
else
    echo "DATABASE_URL=$DATABASE_URL" > "$ENV_FILE"
    echo -e "${GREEN}✓ .env file created with DATABASE_URL${NC}"
fi

# Success message
echo -e "\n${GREEN}==================================="
echo "Database setup complete!"
echo -e "===================================${NC}"
echo -e "Database: ${GREEN}$DB_NAME${NC}"
echo -e "User: ${GREEN}$DB_USER${NC}"
echo -e "Host: ${GREEN}$DB_HOST:$DB_PORT${NC}"
echo ""
echo -e "${YELLOW}Next steps:${NC}"
echo "1. Update your .env file with the correct DATABASE_URL"
echo "2. Create an admin user: ./scripts/create_admin.sh"
echo "3. Start the CDN server: cargo run --release --bin cdn"
echo ""
