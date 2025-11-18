"use client";

import { useEffect, useState } from "react";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "./ui/dialog";
import { Button } from "./ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./ui/select";
import { api, FileMetadata, ImageVariant, ShortLink } from "@/lib/api";
import {
  Copy,
  Check,
  Link as LinkIcon,
  Image as ImageIcon,
  Loader2,
  ExternalLink,
} from "lucide-react";
import Image from "next/image";

interface FileDetailsModalProps {
  file: FileMetadata | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onUpdate: () => void;
}

export function FileDetailsModal({
  file,
  open,
  onOpenChange,
  onUpdate,
}: FileDetailsModalProps) {
  const [visibility, setVisibility] = useState<number>(0);
  const [variants, setVariants] = useState<ImageVariant[]>([]);
  const [shortLinks, setShortLinks] = useState<ShortLink[]>([]);
  const [loadingVariants, setLoadingVariants] = useState(false);
  const [loadingShortLinks, setLoadingShortLinks] = useState(false);
  const [creatingShortLink, setCreatingShortLink] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState<string | null>(null);

  useEffect(() => {
    if (file && open) {
      setVisibility(file.visibility);
      loadVariants();
      loadShortLinks();
    }
  }, [file, open]);

  const loadVariants = async () => {
    if (!file) return;
    setLoadingVariants(true);
    try {
      const data = await api.getVariants(file.id);
      setVariants(data);
    } catch (error) {
      console.error("Failed to load variants:", error);
    } finally {
      setLoadingVariants(false);
    }
  };

  const loadShortLinks = async () => {
    if (!file) return;
    setLoadingShortLinks(true);
    try {
      const data = await api.getShortLinks(file.id);
      setShortLinks(data);
    } catch (error) {
      console.error("Failed to load short links:", error);
    } finally {
      setLoadingShortLinks(false);
    }
  };

  const handleVisibilityChange = async (newVisibility: string) => {
    if (!file) return;
    const visibilityValue = parseInt(newVisibility);
    try {
      await api.updateFile(file.id, { visibility: visibilityValue });
      setVisibility(visibilityValue);
      onUpdate();
    } catch (error) {
      console.error("Failed to update visibility:", error);
      alert("Failed to update visibility");
    }
  };

  const handleCreateShortLink = async () => {
    if (!file) return;
    setCreatingShortLink(true);
    try {
      const shortLink = await api.createShortLink(file.id);
      setShortLinks([...shortLinks, shortLink]);
    } catch (error) {
      console.error("Failed to create short link:", error);
      alert("Failed to create short link");
    } finally {
      setCreatingShortLink(false);
    }
  };

  const handleCopyUrl = (url: string) => {
    navigator.clipboard.writeText(url);
    setCopiedUrl(url);
    setTimeout(() => setCopiedUrl(null), 2000);
  };

  const getVisibilityLabel = (vis: number) => {
    switch (vis) {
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

  const formatBytes = (bytes: number): string => {
    if (bytes === 0) return "0 Bytes";
    const k = 1024;
    const sizes = ["Bytes", "KB", "MB", "GB"];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return Math.round((bytes / Math.pow(k, i)) * 100) / 100 + " " + sizes[i];
  };

  const isImage = file && file.content_type.startsWith("image/");

  // Group variants by kind
  const variantsByKind = variants.reduce((acc, variant) => {
    if (!acc[variant.kind]) {
      acc[variant.kind] = [];
    }
    acc[variant.kind].push(variant);
    return acc;
  }, {} as Record<string, ImageVariant[]>);

  if (!file) return null;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent onClose={() => onOpenChange(false)}>
        <DialogHeader>
          <DialogTitle>{file.filename}</DialogTitle>
        </DialogHeader>

        <div className="space-y-6">
          {/* File Preview */}
          {isImage && (
            <div className="relative aspect-video bg-gray-100 dark:bg-gray-800 rounded-lg overflow-hidden">
              <Image
                src={file.cdn_url}
                alt={file.filename}
                fill
                className="object-contain"
                unoptimized
              />
            </div>
          )}

          {/* File Info */}
          <div className="grid grid-cols-2 gap-4 text-sm">
            <div>
              <span className="text-gray-600 dark:text-gray-400">Type:</span>{" "}
              <span className="text-gray-900 dark:text-white">{file.content_type}</span>
            </div>
            <div>
              <span className="text-gray-600 dark:text-gray-400">Size:</span>{" "}
              <span className="text-gray-900 dark:text-white">{formatBytes(file.size)}</span>
            </div>
          </div>

          {/* Visibility Control */}
          <div>
            <label className="block text-sm font-medium text-gray-900 dark:text-white mb-2">
              Visibility
            </label>
            <Select value={visibility.toString()} onValueChange={handleVisibilityChange}>
              <SelectTrigger>
                <SelectValue>{getVisibilityLabel(visibility)}</SelectValue>
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="0">Private (only you)</SelectItem>
                <SelectItem value="1">Unlisted (anyone with link)</SelectItem>
                <SelectItem value="2">Public (visible to all)</SelectItem>
              </SelectContent>
            </Select>
          </div>

          {/* Short Links */}
          <div>
            <div className="flex items-center justify-between mb-3">
              <h3 className="text-lg font-semibold text-gray-900 dark:text-white">Short URLs</h3>
              <Button
                size="sm"
                onClick={handleCreateShortLink}
                disabled={creatingShortLink}
              >
                {creatingShortLink ? (
                  <>
                    <Loader2 className="w-4 h-4 mr-2 animate-spin" />
                    Creating...
                  </>
                ) : (
                  <>
                    <LinkIcon className="w-4 h-4 mr-2" />
                    Create Short URL
                  </>
                )}
              </Button>
            </div>

            {loadingShortLinks ? (
              <div className="text-center py-4 text-gray-600 dark:text-gray-400">
                Loading short links...
              </div>
            ) : shortLinks.length === 0 ? (
              <div className="text-center py-4 text-gray-600 dark:text-gray-400">
                No short URLs created yet
              </div>
            ) : (
              <div className="space-y-2">
                {shortLinks.map((link, index) => (
                  <div
                    key={index}
                    className="flex items-center justify-between p-3 bg-gray-50 dark:bg-gray-800 rounded-lg"
                  >
                    <div className="flex-1 min-w-0">
                      <div className="text-sm font-mono text-gray-900 dark:text-white truncate">
                        {link.url}
                      </div>
                      {link.target_label && (
                        <div className="text-xs text-gray-600 dark:text-gray-400 mt-1">
                          Variant: {link.target_label}
                        </div>
                      )}
                      {isImage && (
                        <div className="text-xs text-gray-500 dark:text-gray-500 mt-1">
                          Add resolution: _{"{"}480,640,800,1280,1920{"}"} (e.g., {link.url}_480)
                        </div>
                      )}
                    </div>
                    <div className="flex gap-2 ml-4">
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={() => handleCopyUrl(link.url)}
                      >
                        {copiedUrl === link.url ? (
                          <Check className="w-4 h-4" />
                        ) : (
                          <Copy className="w-4 h-4" />
                        )}
                      </Button>
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={() => window.open(link.url, "_blank")}
                      >
                        <ExternalLink className="w-4 h-4" />
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Image Variants */}
          {isImage && (
            <div>
              <h3 className="text-lg font-semibold text-gray-900 dark:text-white mb-3">
                Image Variants
              </h3>

              {loadingVariants ? (
                <div className="text-center py-4 text-gray-600 dark:text-gray-400">
                  Loading variants...
                </div>
              ) : variants.length === 0 ? (
                <div className="text-center py-4 text-gray-600 dark:text-gray-400">
                  <p>Image variants are being generated...</p>
                  <p className="text-sm mt-2">This usually takes a few seconds. Refresh to see them.</p>
                  <Button size="sm" variant="outline" onClick={loadVariants} className="mt-3">
                    Refresh
                  </Button>
                </div>
              ) : (
                <div className="space-y-4">
                  {Object.entries(variantsByKind).map(([kind, kindVariants]) => (
                    <div key={kind}>
                      <h4 className="text-sm font-medium text-gray-700 dark:text-gray-300 mb-2 capitalize">
                        {kind === "thumbnail" ? "Thumbnail" : kind === "web" ? "Web (JPEG)" : kind.toUpperCase()}
                      </h4>
                      <div className="grid grid-cols-2 md:grid-cols-3 gap-2">
                        {kindVariants.map((variant, index) => (
                          <div
                            key={index}
                            className="p-2 bg-gray-50 dark:bg-gray-800 rounded-lg text-xs"
                          >
                            <div className="font-medium text-gray-900 dark:text-white">
                              {variant.label}
                            </div>
                            <div className="text-gray-600 dark:text-gray-400 mt-1">
                              {variant.width} × {variant.height}
                            </div>
                            <div className="text-gray-500 dark:text-gray-500">
                              {variant.mime}
                            </div>
                          </div>
                        ))}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}
