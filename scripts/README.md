# Admin Scripts

This directory contains utility scripts for managing the CDN application.

## Create Admin Account

### Method 1: Via API (Recommended)

The easiest way to create an admin account is using the API registration endpoint:

**Linux/macOS:**
```bash
cd scripts
./create_admin.sh
```

**Windows:**
```cmd
cd scripts
create_admin.bat
```

**Default Credentials:**
- Email: `admin@example.com`
- Password: `Admin12345`

**Custom Credentials:**
```bash
# Linux/macOS
API_URL=http://localhost:8080 \
ADMIN_EMAIL=admin@mycompany.com \
ADMIN_PASSWORD=MySecurePass123! \
./create_admin.sh

# Windows
set ADMIN_EMAIL=admin@mycompany.com
set ADMIN_PASSWORD=MySecurePass123!
create_admin.bat
```

### Method 2: Via SQL (Alternative)

If the API is not running, you can create the admin account directly in the database:

```bash
cd scripts
DATABASE_URL=postgresql://user:pass@localhost/cdn_db \
ADMIN_EMAIL=admin@example.com \
ADMIN_PASSWORD=Admin123! \
./create_admin_sql.sh
```

### Method 3: Via Frontend

You can also register through the web interface:

1. Start the backend: `cd cdn && cargo run --release`
2. Start the frontend: `cd frontend && npm run dev`
3. Open http://localhost:5173
4. Click "Login" button in the navbar
5. Switch to "Register" tab
6. Enter your email and password
7. Click "Register"

## Password Requirements

The backend enforces the following password requirements:

- Minimum 8 characters
- At least one letter
- At least one number

Valid examples:
- `Admin12345`
- `Password1`
- `MyPass99`

Invalid examples:
- `admin` (too short, no number)
- `12345678` (no letter)
- `password` (no number)

## Troubleshooting

### API not available
If you get "API is not available" error:
1. Make sure the backend is running: `cd cdn && cargo run --release`
2. Check that JWT secrets are set in `.env` file
3. Wait a few seconds for the server to fully start

### Email already exists
If you get "Email already exists" error:
- The account is already created, use the existing password
- Or use a different email address
- Or delete the user from database: `psql $DATABASE_URL -c "DELETE FROM users WHERE email='admin@example.com'"`

### Database connection failed
If SQL method fails:
1. Make sure PostgreSQL is running
2. Check the DATABASE_URL is correct
3. Verify migrations have been run: `cd cdn && diesel migration run`

## Security Notes

⚠️ **Important:** Change the default admin password after first login!

The default credentials (`admin@example.com` / `Admin12345`) are publicly known and should only be used for development/testing.

For production:
1. Use a strong, unique password
2. Use a real email address
3. Set secure JWT secrets in `.env`
4. Enable HTTPS
5. Consider implementing 2FA

## Admin Token

The CDN also supports an `ADMIN_TOKEN` for admin-only endpoints like `/admin/cleanup`.

Set it in your `.env` file:
```bash
ADMIN_TOKEN=your-secure-random-token-here
```

Generate a secure token:
```bash
openssl rand -hex 32
```

Use it in API requests:
```bash
curl -X POST http://localhost:8080/admin/cleanup \
  -H "Authorization: Bearer $ADMIN_TOKEN"
```
