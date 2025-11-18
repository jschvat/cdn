"use client";

import { useEffect, useState, useCallback } from "react";
import { useRouter } from "next/navigation";
import { AppLayout } from "@/components/app-layout";
import { Card, CardContent } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { api, UploadResponse } from "@/lib/api";
import {
  Upload,
  X,
  CheckCircle,
  AlertCircle,
  File,
  FileText,
  FileCode,
  FileArchive,
  FileVideo,
  FileAudio,
  Image as ImageIcon,
  FileSpreadsheet,
} from "lucide-react";

interface UploadedFile {
  file: File;
  status: "pending" | "uploading" | "success" | "error";
  progress: number;
  response?: UploadResponse;
  error?: string;
  previewUrl?: string;
}

export default function UploadPage() {
  const router = useRouter();
  const [files, setFiles] = useState<UploadedFile[]>([]);
  const [isDragging, setIsDragging] = useState(false);

  useEffect(() => {
    const token = api.getToken();
    if (!token) {
      router.push("/login");
      return;
    }
  }, [router]);

  const handleFiles = (fileList: FileList | null) => {
    if (!fileList) return;

    const newFiles: UploadedFile[] = Array.from(fileList).map((file) => {
      let previewUrl: string | undefined;

      // Create preview URL for images
      if (file.type.startsWith("image/")) {
        previewUrl = URL.createObjectURL(file);
      }

      return {
        file,
        status: "pending",
        progress: 0,
        previewUrl,
      };
    });

    setFiles((prev) => [...prev, ...newFiles]);
  };

  const handleDragEnter = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setIsDragging(true);
  }, []);

  const handleDragLeave = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setIsDragging(false);
  }, []);

  const handleDragOver = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
  }, []);

  const handleDrop = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setIsDragging(false);
    handleFiles(e.dataTransfer.files);
  }, []);

  const handleFileInput = (e: React.ChangeEvent<HTMLInputElement>) => {
    handleFiles(e.target.files);
  };

  const uploadFile = async (index: number) => {
    const uploadedFile = files[index];
    if (uploadedFile.status !== "pending") return;

    setFiles((prev) =>
      prev.map((f, i) => (i === index ? { ...f, status: "uploading", progress: 50 } : f))
    );

    try {
      const response = await api.uploadFile(uploadedFile.file);
      setFiles((prev) =>
        prev.map((f, i) =>
          i === index ? { ...f, status: "success", progress: 100, response } : f
        )
      );
    } catch (error) {
      setFiles((prev) =>
        prev.map((f, i) =>
          i === index
            ? {
                ...f,
                status: "error",
                progress: 0,
                error: error instanceof Error ? error.message : "Upload failed",
              }
            : f
        )
      );
    }
  };

  const uploadAll = async () => {
    for (let i = 0; i < files.length; i++) {
      if (files[i].status === "pending") {
        await uploadFile(i);
      }
    }
  };

  const removeFile = (index: number) => {
    const file = files[index];
    // Clean up preview URL if it exists
    if (file.previewUrl) {
      URL.revokeObjectURL(file.previewUrl);
    }
    setFiles((prev) => prev.filter((_, i) => i !== index));
  };

  // Clean up preview URLs on unmount
  useEffect(() => {
    return () => {
      files.forEach((f) => {
        if (f.previewUrl) {
          URL.revokeObjectURL(f.previewUrl);
        }
      });
    };
  }, [files]);

  const getFileIcon = (file: File) => {
    const type = file.type;
    const name = file.name.toLowerCase();

    // Images
    if (type.startsWith("image/")) {
      return <ImageIcon className="w-8 h-8 text-blue-500 flex-shrink-0" />;
    }

    // Videos
    if (type.startsWith("video/")) {
      return <FileVideo className="w-8 h-8 text-purple-500 flex-shrink-0" />;
    }

    // Audio
    if (type.startsWith("audio/")) {
      return <FileAudio className="w-8 h-8 text-pink-500 flex-shrink-0" />;
    }

    // Documents
    if (
      type.includes("pdf") ||
      type.includes("document") ||
      type.includes("word") ||
      name.endsWith(".doc") ||
      name.endsWith(".docx") ||
      name.endsWith(".txt") ||
      name.endsWith(".rtf")
    ) {
      return <FileText className="w-8 h-8 text-red-500 flex-shrink-0" />;
    }

    // Spreadsheets
    if (
      type.includes("sheet") ||
      type.includes("excel") ||
      name.endsWith(".xls") ||
      name.endsWith(".xlsx") ||
      name.endsWith(".csv")
    ) {
      return <FileSpreadsheet className="w-8 h-8 text-green-500 flex-shrink-0" />;
    }

    // Code files
    if (
      name.endsWith(".js") ||
      name.endsWith(".ts") ||
      name.endsWith(".jsx") ||
      name.endsWith(".tsx") ||
      name.endsWith(".py") ||
      name.endsWith(".java") ||
      name.endsWith(".cpp") ||
      name.endsWith(".c") ||
      name.endsWith(".h") ||
      name.endsWith(".css") ||
      name.endsWith(".html") ||
      name.endsWith(".json") ||
      name.endsWith(".xml") ||
      name.endsWith(".yaml") ||
      name.endsWith(".yml")
    ) {
      return <FileCode className="w-8 h-8 text-yellow-500 flex-shrink-0" />;
    }

    // Archives
    if (
      type.includes("zip") ||
      type.includes("rar") ||
      type.includes("7z") ||
      type.includes("tar") ||
      type.includes("gz") ||
      name.endsWith(".zip") ||
      name.endsWith(".rar") ||
      name.endsWith(".7z") ||
      name.endsWith(".tar") ||
      name.endsWith(".gz")
    ) {
      return <FileArchive className="w-8 h-8 text-orange-500 flex-shrink-0" />;
    }

    // Default
    return <File className="w-8 h-8 text-gray-400 flex-shrink-0" />;
  };

  const formatBytes = (bytes: number): string => {
    if (bytes === 0) return "0 Bytes";
    const k = 1024;
    const sizes = ["Bytes", "KB", "MB", "GB"];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return Math.round((bytes / Math.pow(k, i)) * 100) / 100 + " " + sizes[i];
  };

  const pendingCount = files.filter((f) => f.status === "pending").length;
  const successCount = files.filter((f) => f.status === "success").length;

  return (
    <AppLayout>
      <div className="space-y-6">
        <div>
          <h1 className="text-4xl font-bold text-gray-900 dark:text-white">Upload Files</h1>
          <p className="mt-2 text-gray-600 dark:text-gray-400">
            Upload files to your CDN
          </p>
        </div>

        <Card
          className={`border-2 border-dashed transition-colors ${
            isDragging
              ? "border-primary bg-primary/5"
              : "border-gray-300 dark:border-gray-600"
          }`}
          onDragEnter={handleDragEnter}
          onDragOver={handleDragOver}
          onDragLeave={handleDragLeave}
          onDrop={handleDrop}
        >
          <CardContent className="p-12">
            <div className="text-center">
              <Upload className="w-16 h-16 mx-auto text-gray-400 mb-4" />
              <h3 className="text-lg font-semibold text-gray-900 dark:text-white mb-2">
                Drop files here or click to browse
              </h3>
              <p className="text-gray-600 dark:text-gray-400 mb-6">
                Upload any file type, any size
              </p>
              <input
                type="file"
                multiple
                onChange={handleFileInput}
                className="hidden"
                id="file-input"
              />
              <label htmlFor="file-input" className="inline-block">
                <span className="inline-flex items-center justify-center rounded-md text-sm font-medium ring-offset-background transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 disabled:pointer-events-none disabled:opacity-50 bg-primary text-primary-foreground hover:bg-primary/90 h-10 px-4 py-2 cursor-pointer">
                  Select Files
                </span>
              </label>
            </div>
          </CardContent>
        </Card>

        {files.length > 0 && (
          <Card>
            <CardContent className="p-6">
              <div className="flex items-center justify-between mb-4">
                <h3 className="text-lg font-semibold text-gray-900 dark:text-white">
                  Files ({files.length})
                </h3>
                <div className="flex gap-2">
                  {pendingCount > 0 && (
                    <Button onClick={uploadAll}>Upload {pendingCount} File{pendingCount !== 1 ? "s" : ""}</Button>
                  )}
                  {successCount > 0 && (
                    <Button variant="outline" onClick={() => router.push("/library")}>
                      View in Library
                    </Button>
                  )}
                </div>
              </div>

              <div className="space-y-3">
                {files.map((uploadedFile, index) => (
                  <div
                    key={index}
                    className="flex items-center gap-4 p-4 border border-gray-200 dark:border-gray-700 rounded-lg"
                  >
                    {uploadedFile.previewUrl ? (
                      <div className="w-16 h-16 flex-shrink-0 rounded-lg overflow-hidden bg-gray-100 dark:bg-gray-800">
                        <img
                          src={uploadedFile.previewUrl}
                          alt={uploadedFile.file.name}
                          className="w-full h-full object-cover"
                        />
                      </div>
                    ) : (
                      getFileIcon(uploadedFile.file)
                    )}
                    <div className="flex-1 min-w-0">
                      <div className="flex items-center justify-between mb-1">
                        <p className="font-medium text-gray-900 dark:text-white truncate">
                          {uploadedFile.file.name}
                        </p>
                        <span className="text-sm text-gray-600 dark:text-gray-400 ml-2">
                          {formatBytes(uploadedFile.file.size)}
                        </span>
                      </div>
                      {uploadedFile.status === "uploading" && (
                        <div className="w-full bg-gray-200 dark:bg-gray-700 rounded-full h-2">
                          <div
                            className="bg-primary h-2 rounded-full transition-all"
                            style={{ width: `${uploadedFile.progress}%` }}
                          />
                        </div>
                      )}
                      {uploadedFile.status === "success" && uploadedFile.response && (
                        <p className="text-sm text-green-600 dark:text-green-400">
                          Uploaded successfully
                        </p>
                      )}
                      {uploadedFile.status === "error" && (
                        <p className="text-sm text-red-600 dark:text-red-400">
                          {uploadedFile.error}
                        </p>
                      )}
                    </div>
                    <div className="flex items-center gap-2">
                      {uploadedFile.status === "pending" && (
                        <Button
                          size="sm"
                          onClick={() => uploadFile(index)}
                          variant="outline"
                        >
                          Upload
                        </Button>
                      )}
                      {uploadedFile.status === "uploading" && (
                        <div className="w-6 h-6 border-2 border-primary border-t-transparent rounded-full animate-spin" />
                      )}
                      {uploadedFile.status === "success" && (
                        <CheckCircle className="w-6 h-6 text-green-600" />
                      )}
                      {uploadedFile.status === "error" && (
                        <AlertCircle className="w-6 h-6 text-red-600" />
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => removeFile(index)}
                      >
                        <X className="w-4 h-4" />
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            </CardContent>
          </Card>
        )}
      </div>
    </AppLayout>
  );
}
