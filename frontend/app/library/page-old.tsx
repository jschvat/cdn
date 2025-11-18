"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { AppLayout } from "@/components/app-layout";
import { Card } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { FileDetailsModal } from "@/components/file-details-modal";
import { api, FileMetadata } from "@/lib/api";
import { Search, Download, Trash2, Copy, Check, Image as ImageIcon, FileText, Film, Music, Info } from "lucide-react";
import Image from "next/image";

export default function LibraryPage() {
  const router = useRouter();
  const [files, setFiles] = useState<FileMetadata[]>([]);
  const [filteredFiles, setFilteredFiles] = useState<FileMetadata[]>([]);
  const [loading, setLoading] = useState(true);
  const [searchQuery, setSearchQuery] = useState("");
  const [copiedUrl, setCopiedUrl] = useState<number | null>(null);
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

  const handleDelete = async (fileId: number) => {
    if (!confirm("Are you sure you want to delete this file?")) {
      return;
    }

    try {
      await api.deleteFile(fileId);
      setFiles(files.filter((f) => f.id !== fileId));
    } catch (error) {
      console.error("Failed to delete file:", error);
      alert("Failed to delete file");
    }
  };

  const handleCopyUrl = (file: FileMetadata) => {
    navigator.clipboard.writeText(file.cdn_url);
    setCopiedUrl(file.id);
    setTimeout(() => setCopiedUrl(null), 2000);
  };

  const handleOpenDetails = (file: FileMetadata) => {
    setSelectedFile(file);
    setDetailsModalOpen(true);
  };

  const handleFileUpdate = async () => {
    // Refresh the file list after an update
    try {
      const data = await api.getFiles();
      setFiles(data);
      setFilteredFiles(data.filter((file) =>
        searchQuery ? file.filename.toLowerCase().includes(searchQuery.toLowerCase()) : true
      ));
    } catch (error) {
      console.error("Failed to refresh files:", error);
    }
  };

  const formatBytes = (bytes: number): string => {
    if (bytes === 0) return "0 Bytes";
    const k = 1024;
    const sizes = ["Bytes", "KB", "MB", "GB"];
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

  const isImage = (contentType: string) => contentType && contentType.startsWith("image/");

  if (loading) {
    return (
      <AppLayout>
        <div className="flex items-center justify-center h-64">
          <div className="text-muted-foreground">Loading files...</div>
        </div>
      </AppLayout>
    );
  }

  return (
    <AppLayout>
      <div className="space-y-6">
        <div className="flex items-center justify-between">
          <div>
            <h1 className="text-4xl font-bold text-gray-900 dark:text-white">Library</h1>
            <p className="mt-2 text-gray-600 dark:text-gray-400">
              {filteredFiles.length} {filteredFiles.length === 1 ? "file" : "files"}
            </p>
          </div>
          <Button onClick={() => router.push("/upload")}>Upload Files</Button>
        </div>

        <div className="relative">
          <Search className="absolute left-3 top-1/2 transform -translate-y-1/2 text-gray-400 w-5 h-5" />
          <Input
            type="text"
            placeholder="Search files..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            className="pl-10"
          />
        </div>

        {filteredFiles.length === 0 ? (
          <Card className="p-12 text-center">
            <FileText className="w-16 h-16 mx-auto text-gray-400 mb-4" />
            <h3 className="text-lg font-semibold text-gray-900 dark:text-white mb-2">
              {searchQuery ? "No files found" : "No files yet"}
            </h3>
            <p className="text-gray-600 dark:text-gray-400 mb-4">
              {searchQuery
                ? "Try a different search query"
                : "Upload your first file to get started"}
            </p>
            {!searchQuery && (
              <Button onClick={() => router.push("/upload")}>Upload Files</Button>
            )}
          </Card>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-4">
            {filteredFiles.map((file) => {
              const FileIcon = getFileIcon(file.content_type);
              return (
                <Card key={file.id} className="overflow-hidden hover:shadow-lg transition-shadow">
                  <div className="aspect-square bg-gray-100 dark:bg-gray-800 flex items-center justify-center relative">
                    {isImage(file.content_type) ? (
                      <Image
                        src={file.cdn_url}
                        alt={file.filename}
                        fill
                        className="object-cover"
                        unoptimized
                      />
                    ) : (
                      <FileIcon className="w-16 h-16 text-gray-400" />
                    )}
                  </div>
                  <div className="p-4">
                    <h3 className="font-medium text-gray-900 dark:text-white truncate" title={file.filename}>
                      {file.filename}
                    </h3>
                    <p className="text-sm text-gray-600 dark:text-gray-400 mt-1">
                      {formatBytes(file.size)}
                    </p>
                    <div className="flex gap-2 mt-4">
                      <Button
                        size="sm"
                        variant="outline"
                        className="flex-1"
                        onClick={() => handleOpenDetails(file)}
                      >
                        <Info className="w-4 h-4 mr-1" />
                        Details
                      </Button>
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={() => handleCopyUrl(file)}
                      >
                        {copiedUrl === file.id ? (
                          <Check className="w-4 h-4" />
                        ) : (
                          <Copy className="w-4 h-4" />
                        )}
                      </Button>
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={() => window.open(file.cdn_url, "_blank")}
                      >
                        <Download className="w-4 h-4" />
                      </Button>
                      <Button
                        size="sm"
                        variant="destructive"
                        onClick={() => handleDelete(file.id)}
                      >
                        <Trash2 className="w-4 h-4" />
                      </Button>
                    </div>
                  </div>
                </Card>
              );
            })}
          </div>
        )}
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
