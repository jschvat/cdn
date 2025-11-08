@echo off
REM Create Admin Account Script for Windows
REM This script creates a default admin user account via the API

setlocal enabledelayedexpansion

REM Configuration
if "%API_URL%"=="" set API_URL=http://127.0.0.1:8080
if "%ADMIN_EMAIL%"=="" set ADMIN_EMAIL=admin@example.com
if "%ADMIN_PASSWORD%"=="" set ADMIN_PASSWORD=Admin12345

echo ============================================
echo Creating Admin Account
echo ============================================
echo.
echo API URL: %API_URL%
echo Email: %ADMIN_EMAIL%
echo Password: %ADMIN_PASSWORD%
echo.

REM Register the admin user
echo Registering admin user...
curl -s -X POST "%API_URL%/auth/register" ^
    -H "Content-Type: application/json" ^
    -d "{\"email\":\"%ADMIN_EMAIL%\",\"password\":\"%ADMIN_PASSWORD%\"}" ^
    -o response.json -w "%%{http_code}" > status.txt

set /p HTTP_CODE=<status.txt

if "%HTTP_CODE%"=="200" (
    echo.
    echo ✓ Admin account created successfully!
    echo.
    echo ============================================
    echo Login Credentials:
    echo ============================================
    echo Email:    %ADMIN_EMAIL%
    echo Password: %ADMIN_PASSWORD%
    echo.
    echo You can now log in at: http://localhost:5173
) else if "%HTTP_CODE%"=="409" (
    echo.
    echo ⚠ Admin account already exists
    echo.
    echo Email:    %ADMIN_EMAIL%
    echo Password: %ADMIN_PASSWORD%
) else (
    echo.
    echo ✗ Error: Failed to create admin account (HTTP %HTTP_CODE%)
    type response.json
)

del response.json status.txt 2>nul

echo.
echo ============================================
echo Next Steps:
echo ============================================
echo 1. Start the frontend: cd frontend && npm run dev
echo 2. Open http://localhost:5173 in your browser
echo 3. Click Login and use the credentials above
echo.
echo Done!

endlocal
pause
