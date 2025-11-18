"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { AppLayout } from "@/components/app-layout";
import { FileDetailsModal } from "@/components/file-details-modal";
import { api, FileMetadata } from "@/lib/api";
import {
  Search,
  Grid3x3,
  List,
  SlidersHorizontal,
  Image as ImageIcon,
  FileText,
  Film,
  Music,
  File,
  MoreVertical,
  Link2,
  Eye,
  EyeOff,
  Globe,
} from "lucide-react";
import Image from "next/image";

export default function LibraryPage() {
  const router = useRouter();
  const [files, setFiles] = useState<FileMetadata[]>([]);
  const [filteredFiles, setFilteredFiles] = useState<FileMetadata[]>([]);
  const [loading, setLoading] = useState(true);
  const [searchQuery, setSearchQuery] = useState("");
  const [viewMode, setViewMode] = useState<"grid" | "list">("grid");
  const [selectedFile, setSelectedFile] = useState<FileMetadata | null>(null);
  const [detailsModalOpen, setDetailsModalOpen] = useState(false);

  useEffect(() => {
    const token = api.getToken();
    if (!token) {
      router.push("/login");
      return;
    }

    const fetchFiles = async () => {
      try {
        const data = await api.getFiles();
        setFiles(data);
        setFilteredFiles(data);
      } catch (error) {
        console.error("Failed to fetch files:", error);
      } finally {
        setLoading(false);
      }
    };

    fetchFiles();
  }, [router]);

  useEffect(() => {
    if (searchQuery) {
      const filtered = files.filter((file) =>
        file.filename.toLowerCase().includes(searchQuery.toLowerCase())
      );
      setFilteredFiles(filtered);
    } else {
      setFilteredFiles(files);
    }
  }, [searchQuery, files]);

  const handleOpenDetails = (file: FileMetadata) => {
    setSelectedFile(file);
    setDetailsModalOpen(true);
  };

  const handleFileUpdate = async () => {
    try {
      const data = await api.getFiles();
      setFiles(data);
      setFilteredFiles(
        data.filter((file) =>
          searchQuery
            ? file.filename.toLowerCase().includes(searchQuery.toLowerCase())
            : true
        )
      );
    } catch (error) {
      console.error("Failed to refresh files:", error);
    }
  };

  const formatBytes = (bytes: number): string => {
    if (bytes === 0) return "0 B";
    const k = 1024;
    const sizes = ["B", "KB", "MB", "GB"];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return Math.round((bytes / Math.pow(k, i)) * 100) / 100 + " " + sizes[i];
  };

  const getFileIcon = (contentType: string) => {
    if (!contentType) return FileText;
    if (contentType.startsWith("image/")) return ImageIcon;
    if (contentType.startsWith("video/")) return Film;
    if (contentType.startsWith("audio/")) return Music;
    return FileText;
  };

  const getVisibilityIcon = (visibility: number) => {
    switch (visibility) {
      case 0:
        return <EyeOff className="w-3 h-3" />;
      case 1:
        return <Link2 className="w-3 h-3" />;
      case 2:
        return <Globe className="w-3 h-3" />;
      default:
        return <Eye className="w-3 h-3" />;
    }
  };

  const getVisibilityLabel = (visibility: number) => {
    switch (visibility) {
      case 0:
        return "Private";
      case 1:
        return "Unlisted";
      case 2:
        return "Public";
      default:
        return "Unknown";
    }
  };

  const isImage = (contentType: string) =>
    contentType && contentType.startsWith("image/");

  if (loading) {
    return (
      <AppLayout>
        <div className="flex items-center justify-center h-screen">
          <div className="text-center">
            <div className="inline-block h-8 w-8 animate-spin rounded-full border-4 border-solid border-primary border-r-transparent"></div>
            <p className="mt-4 text-muted-foreground">Loading media library...</p>
          </div>
        </div>
      </AppLayout>
    );
  }

  return (
    <AppLayout>
      <div className="h-full flex flex-col">
        {/* Header */}
        <div className="bg-white border-b border-border px-6 py-4">
          <div className="flex items-center justify-between mb-4">
            <div>
              <h1 className="text-2xl font-semibold text-foreground">
                Media Library
              </h1>
              <p className="text-sm text-muted-foreground mt-1">
                {filteredFiles.length} {filteredFiles.length === 1 ? "asset" : "assets"}
              </p>
            </div>
            <button
              onClick={() => router.push("/upload")}
              className="inline-flex items-center justify-center px-4 py-2 bg-primary text-primary-foreground rounded-md hover:bg-primary/90 transition-colors font-medium text-sm"
            >
              Upload Files
            </button>
          </div>

          {/* Search and View Controls */}
          <div className="flex items-center gap-3">
            <div className="flex-1 relative">
              <Search className="absolute left-3 top-1/2 transform -translate-y-1/2 text-muted-foreground w-4 h-4" />
              <input
                type="text"
                placeholder="Search assets..."
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                className="w-full pl-10 pr-4 py-2 border border-input rounded-md focus:outline-none focus:ring-2 focus:ring-ring text-sm bg-background"
              />
            </div>
            <div className="flex items-center gap-2 border border-border rounded-md p-1">
              <button
                onClick={() => setViewMode("grid")}
                className={`p-2 rounded ${
                  viewMode === "grid"
                    ? "bg-muted text-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <Grid3x3 className="w-4 h-4" />
              </button>
              <button
                onClick={() => setViewMode("list")}
                className={`p-2 rounded ${
                  viewMode === "list"
                    ? "bg-muted text-foreground"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <List className="w-4 h-4" />
              </button>
            </div>
            <button className="p-2 border border-border rounded-md text-muted-foreground hover:text-foreground">
              <SlidersHorizontal className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Content */}
        <div className="flex-1 overflow-auto px-6 py-6">
          {filteredFiles.length === 0 ? (
            <div className="flex flex-col items-center justify-center h-full text-center">
              <div className="w-16 h-16 rounded-full bg-muted flex items-center justify-center mb-4">
                <File className="w-8 h-8 text-muted-foreground" />
              </div>
              <h3 className="text-lg font-semibold text-foreground mb-2">
                {searchQuery ? "No assets found" : "No assets yet"}
              </h3>
              <p className="text-sm text-muted-foreground mb-6 max-w-sm">
                {searchQuery
                  ? "Try adjusting your search terms"
                  : "Upload your first file to get started with your media library"}
              </p>
              {!searchQuery && (
                <button
                  onClick={() => router.push("/upload")}
                  className="inline-flex items-center justify-center px-4 py-2 bg-primary text-primary-foreground rounded-md hover:bg-primary/90 transition-colors font-medium text-sm"
                >
                  Upload Files
                </button>
              )}
            </div>
          ) : viewMode === "grid" ? (
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 2xl:grid-cols-5 gap-4">
              {filteredFiles.map((file) => {
                const FileIcon = getFileIcon(file.content_type);
                return (
                  <div
                    key={file.id}
                    className="group bg-card border border-border rounded-lg overflow-hidden hover:shadow-md transition-shadow cursor-pointer"
                    onClick={() => handleOpenDetails(file)}
                  >
                    {/* Thumbnail */}
                    <div className="aspect-video bg-muted flex items-center justify-center relative overflow-hidden">
                      {isImage(file.content_type) ? (
                        <Image
                          src={file.cdn_url}
                          alt={file.filename}
                          fill
                          className="object-cover"
                          unoptimized
                        />
                      ) : (
                        <FileIcon className="w-12 h-12 text-muted-foreground" />
                      )}
                      {/* Overlay on hover */}
                      <div className="absolute inset-0 bg-black/0 group-hover:bg-black/40 transition-colors flex items-center justify-center">
                        <button className="opacity-0 group-hover:opacity-100 transition-opacity bg-white text-foreground px-4 py-2 rounded-md text-sm font-medium">
                          View Details
                        </button>
                      </div>
                    </div>

                    {/* Info */}
                    <div className="p-3">
                      <div className="flex items-start justify-between gap-2">
                        <div className="flex-1 min-w-0">
                          <p
                            className="text-sm font-medium text-foreground truncate"
                            title={file.filename}
                          >
                            {file.filename}
                          </p>
                          <p className="text-xs text-muted-foreground mt-0.5">
                            {formatBytes(file.size)}
                          </p>
                        </div>
                        <div className="flex items-center gap-1">
                          <div
                            className="flex items-center gap-1 px-2 py-1 rounded text-xs bg-muted text-muted-foreground"
                            title={getVisibilityLabel(file.visibility)}
                          >
                            {getVisibilityIcon(file.visibility)}
                          </div>
                        </div>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="bg-card border border-border rounded-lg overflow-hidden">
              <table className="w-full">
                <thead className="bg-muted/50 border-b border-border">
                  <tr>
                    <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase tracking-wider">
                      Name
                    </th>
                    <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase tracking-wider">
                      Type
                    </th>
                    <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase tracking-wider">
                      Size
                    </th>
                    <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase tracking-wider">
                      Visibility
                    </th>
                    <th className="px-4 py-3 text-left text-xs font-medium text-muted-foreground uppercase tracking-wider w-16">
                    </th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-border">
                  {filteredFiles.map((file) => {
                    const FileIcon = getFileIcon(file.content_type);
                    return (
                      <tr
                        key={file.id}
                        className="hover:bg-muted/30 cursor-pointer transition-colors"
                        onClick={() => handleOpenDetails(file)}
                      >
                        <td className="px-4 py-3">
                          <div className="flex items-center gap-3">
                            <div className="w-10 h-10 bg-muted rounded flex items-center justify-center flex-shrink-0">
                              {isImage(file.content_type) ? (
                                <div className="relative w-full h-full">
                                  <Image
                                    src={file.cdn_url}
                                    alt={file.filename}
                                    fill
                                    className="object-cover rounded"
                                    unoptimized
                                  />
                                </div>
                              ) : (
                                <FileIcon className="w-5 h-5 text-muted-foreground" />
                              )}
                            </div>
                            <span className="text-sm font-medium text-foreground truncate max-w-md">
                              {file.filename}
                            </span>
                          </div>
                        </td>
                        <td className="px-4 py-3 text-sm text-muted-foreground">
                          {file.content_type.split("/")[1]?.toUpperCase() || "FILE"}
                        </td>
                        <td className="px-4 py-3 text-sm text-muted-foreground">
                          {formatBytes(file.size)}
                        </td>
                        <td className="px-4 py-3">
                          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium bg-muted text-foreground">
                            {getVisibilityIcon(file.visibility)}
                            {getVisibilityLabel(file.visibility)}
                          </span>
                        </td>
                        <td className="px-4 py-3">
                          <button className="p-1 hover:bg-muted rounded">
                            <MoreVertical className="w-4 h-4 text-muted-foreground" />
                          </button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </div>

      <FileDetailsModal
        file={selectedFile}
        open={detailsModalOpen}
        onOpenChange={setDetailsModalOpen}
        onUpdate={handleFileUpdate}
      />
    </AppLayout>
  );
}
