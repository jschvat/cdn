# Gemini CDN Frontend Tester

Simple React + Vite client that exercises the media CDN backend in this
repository. It supports:

- Uploading one or more files through the `/upload` endpoint.
- Displaying inserted metadata, duplicate detections, generated variants, and server messages.
- Generating streaming download links for any file ID.
- Ready to call new admin endpoints (short link creation, cleanup) via cURL/Postman.

![Screenshot of the upload UI](./public/screenshot-placeholder.png)

## Getting Started

```bash
cd frontend
npm install        # already run during scaffolding
npm run dev        # start the Vite dev server (defaults to http://localhost:5173)
```

The app assumes the Rust backend is running locally on
`http://127.0.0.1:8080`. To target a different host/port, create a `.env`
file in this directory:

```bash
echo "VITE_API_BASE_URL=https://cdn.example.com" > .env
```

## Available Scripts

| Command           | Description                                        |
| ----------------- | -------------------------------------------------- |
| `npm run dev`     | Start Vite dev server with live reload             |
| `npm run build`   | Create a production build in `dist/`               |
| `npm run preview` | Preview the production build locally               |
| `npm run lint`    | Run the default ESLint configuration               |

## Implementation Notes

- Upload responses are typed (`UploadResponse`) so the UI can display inserted
  records, deduplicated items, generated variants, and server-side validation messages.
- Pre-compressed downloads, streaming, and cache headers are all respected:
  generated links point directly to the backend `/files/{id}` route.
- The UI is intentionally dependency-free beyond the default Vite/React stack
  to keep the tester lightweight.

Happy testing!
