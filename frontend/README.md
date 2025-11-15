# CDN Frontend

Modern Next.js 14 frontend for the CDN management dashboard built with Tailwind CSS and shadcn/ui components.

## Features

- **Authentication** - Login and registration pages with JWT token management
- **Dashboard** - Real-time statistics showing file count, storage used, bandwidth, and unique visitors
- **File Library** - Grid-based file gallery with search, preview, copy URL, download, and delete functionality
- **File Upload** - Drag-and-drop upload interface with multi-file support and progress tracking
- **Responsive Design** - Modern, clean UI inspired by Cloudinary and Cloudflare interfaces
- **Dark Mode Ready** - Full dark mode support with Tailwind CSS

## Tech Stack

- **Next.js 14** - React framework with App Router
- **TypeScript** - Type-safe development
- **Tailwind CSS v4** - Utility-first CSS framework
- **shadcn/ui** - High-quality UI components
- **Lucide React** - Beautiful icon library

## Getting Started

### Prerequisites

- Node.js 18+ installed
- CDN backend server running on `http://localhost:8080`

### Installation

```bash
# Install dependencies
npm install

# Start development server
npm run dev
```

The application will be available at [http://localhost:3000](http://localhost:3000)

### Build for Production

```bash
# Create production build
npm run build

# Start production server
npm start
```

## Environment Variables

Create a `.env.local` file:

```env
NEXT_PUBLIC_API_URL=http://localhost:8080
```

## Project Structure

```
frontend/
├── app/                    # Next.js App Router pages
│   ├── dashboard/         # Dashboard page with stats
│   ├── library/           # File library/gallery
│   ├── login/             # Login page
│   ├── register/          # Registration page
│   ├── upload/            # File upload page
│   ├── layout.tsx         # Root layout
│   ├── page.tsx           # Home page (redirects to dashboard/login)
│   └── globals.css        # Global styles and Tailwind config
├── components/
│   ├── ui/                # shadcn/ui components
│   │   ├── button.tsx
│   │   ├── card.tsx
│   │   ├── input.tsx
│   │   └── label.tsx
│   └── app-layout.tsx     # Shared layout for authenticated pages
├── lib/
│   ├── api.ts             # API client for backend communication
│   └── utils.ts           # Utility functions
└── public/                # Static assets
```

## API Integration

The frontend communicates with the CDN backend using a centralized API client ([lib/api.ts](lib/api.ts)):

### Authentication
- `POST /api/login` - User login
- `POST /api/register` - User registration

### Files
- `GET /api/files` - List all files
- `POST /upload` - Upload new file
- `DELETE /api/files/:id` - Delete file

### Stats
- `GET /api/stats` - Get CDN statistics

## Pages

### Login ([/login](app/login/page.tsx))
- Username and password authentication
- Error handling
- Redirect to dashboard on success
- Link to registration

### Register ([/register](app/register/page.tsx))
- User registration form
- Password confirmation
- Auto-login after registration
- Link to login

### Dashboard ([/dashboard](app/dashboard/page.tsx))
- Statistics cards showing:
  - Total files
  - Storage used
  - Bandwidth consumed
  - Unique visitors
- Quick action links to upload and library
- Real-time data from API

### Library ([/library](app/library/page.tsx))
- Grid-based file gallery
- Image previews for image files
- Search functionality
- File actions:
  - Copy CDN URL to clipboard
  - Download file
  - Delete file
- Empty state with upload call-to-action

### Upload ([/upload](app/upload/page.tsx))
- Drag-and-drop file upload
- Multiple file selection
- Upload progress tracking
- File list with:
  - Individual upload buttons
  - Batch upload functionality
  - Remove files before uploading
  - Success/error states
- Link to view uploaded files in library

## Components

### UI Components ([components/ui/](components/ui/))
Custom-built components following shadcn/ui patterns:
- **Button** - Multiple variants (default, destructive, outline, ghost, link)
- **Card** - Container components with header, content, footer
- **Input** - Form input with consistent styling
- **Label** - Form labels

### Layout Component ([components/app-layout.tsx](components/app-layout.tsx))
Shared layout for authenticated pages:
- Sidebar navigation
- Active route highlighting
- Logout functionality
- Consistent page structure

## Styling

The application uses Tailwind CSS v4 with a custom design system defined in [app/globals.css](app/globals.css):

- CSS custom properties for theming
- Light and dark mode support
- Consistent spacing and colors
- Responsive design utilities

## Development

### Adding New Pages

1. Create new directory in `app/`
2. Add `page.tsx` file
3. Wrap content in `<AppLayout>` for authenticated pages
4. Add route to sidebar in `app-layout.tsx`

### Adding New Components

1. Create component in `components/ui/`
2. Follow shadcn/ui patterns
3. Export from component file
4. Import where needed

## Migration from Old Frontend

The previous Materialize CSS frontend has been moved to `old-frontend/` directory. Key improvements in the new version:

- Modern Next.js 14 App Router (vs single React file)
- TypeScript for type safety
- Tailwind CSS for better customization
- Component-based architecture
- Better performance and SEO
- Cleaner, more professional UI

## Browser Support

- Chrome (latest)
- Firefox (latest)
- Safari (latest)
- Edge (latest)

## License

ISC
