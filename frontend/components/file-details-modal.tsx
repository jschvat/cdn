"use client";

import { useEffect, useState } from "react";
import { Dialog, DialogContent, DialogHeader, DialogTitle } from "./ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./ui/select";
import { api, FileMetadata, ImageVariant, ShortLink, EDGE_BASE_URL } from "@/lib/api";
import {
  Copy,
  Check,
  Link as LinkIcon,
  Loader2,
  ExternalLink,
  RefreshCw,
  Globe,
  Link2,
  EyeOff,
  Sparkles,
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
      setVariants([]);
      setShortLinks([]);
      loadVariants();
      loadShortLinks();
    }
  }, [file, open]);

  const loadVariants = async () => {
    if (!file) return;
    setLoadingVariants(true);

    // Extract the path from cdn_url and use edge server for transformations
    // cdn_url format: http://localhost:8080/media/checksum
    // edge_url format: http://localhost:8081/media/checksum?transformations
    const urlPath = new URL(file.cdn_url).pathname; // Extract /media/checksum
    const edgeBaseUrl = `${EDGE_BASE_URL}${urlPath}`;

    // Generate dynamic transformation URLs instead of fetching pre-generated variants
    // These will be created on-demand when first accessed
    const dynamicVariants: ImageVariant[] = [
      {
        file_id: file.id,
        kind: "thumbnail",
        label: "Thumbnail 200x200",
        filepath: `${edgeBaseUrl}?w=200&h=200&f=webp&q=80&fit=crop`,
        width: 200,
        height: 200,
        mime: "image/webp",
      },
      {
        file_id: file.id,
        kind: "web",
        label: "Web 800px",
        filepath: `${edgeBaseUrl}?w=800&f=webp&q=80`,
        width: 800,
        height: 0,
        mime: "image/webp",
      },
      {
        file_id: file.id,
        kind: "web",
        label: "Web 1920px",
        filepath: `${edgeBaseUrl}?w=1920&f=webp&q=85`,
        width: 1920,
        height: 0,
        mime: "image/webp",
      },
      {
        file_id: file.id,
        kind: "avif",
        label: "AVIF 400x400",
        filepath: `${edgeBaseUrl}?w=400&h=400&f=avif&q=50&fit=contain`,
        width: 400,
        height: 400,
        mime: "image/avif",
      },
      {
        file_id: file.id,
        kind: "avif",
        label: "AVIF 1920px",
        filepath: `${edgeBaseUrl}?w=1920&f=avif&q=60`,
        width: 1920,
        height: 0,
        mime: "image/avif",
      },
    ];

    setVariants(dynamicVariants);
    console.log("Generated on-demand transformation URLs:", dynamicVariants);
    setLoadingVariants(false);
  };

  const loadShortLinks = async () => {
    if (!file) return;
    setLoadingShortLinks(true);
    try {
      const data = await api.getShortLinks(file.id);
      setShortLinks(data);
    } catch (error) {
      console.error("Failed to load short links:", error);
      setShortLinks([]);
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

  const getVisibilityIcon = (vis: number) => {
    switch (vis) {
      case 0:
        return <EyeOff className="w-4 h-4" />;
      case 1:
        return <Link2 className="w-4 h-4" />;
      case 2:
        return <Globe className="w-4 h-4" />;
      default:
        return null;
    }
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
    if (bytes === 0) return "0 B";
    const k = 1024;
    const sizes = ["B", "KB", "MB", "GB"];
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
          <DialogTitle className="text-xl font-semibold">{file.filename}</DialogTitle>
        </DialogHeader>

        <div className="space-y-6 max-h-[calc(90vh-120px)] overflow-y-auto">
          {/* File Preview */}
          {isImage && (
            <div className="relative aspect-video bg-muted rounded-lg overflow-hidden border border-border">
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
          <div className="grid grid-cols-2 gap-4 p-4 bg-muted/30 rounded-lg">
            <div>
              <div className="text-xs text-muted-foreground mb-1">Type</div>
              <div className="text-sm font-medium">{file.content_type}</div>
            </div>
            <div>
              <div className="text-xs text-muted-foreground mb-1">Size</div>
              <div className="text-sm font-medium">{formatBytes(file.size)}</div>
            </div>
          </div>

          {/* Visibility Control */}
          <div>
            <label className="flex items-center gap-2 text-sm font-medium mb-2">
              {getVisibilityIcon(visibility)}
              <span>Visibility</span>
            </label>
            <Select value={visibility.toString()} onValueChange={handleVisibilityChange}>
              <SelectTrigger>
                <SelectValue>{getVisibilityLabel(visibility)}</SelectValue>
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="0">
                  <div className="flex items-center gap-2">
                    <EyeOff className="w-4 h-4" />
                    <div>
                      <div className="font-medium">Private</div>
                      <div className="text-xs text-muted-foreground">Only you can access</div>
                    </div>
                  </div>
                </SelectItem>
                <SelectItem value="1">
                  <div className="flex items-center gap-2">
                    <Link2 className="w-4 h-4" />
                    <div>
                      <div className="font-medium">Unlisted</div>
                      <div className="text-xs text-muted-foreground">Anyone with the link</div>
                    </div>
                  </div>
                </SelectItem>
                <SelectItem value="2">
                  <div className="flex items-center gap-2">
                    <Globe className="w-4 h-4" />
                    <div>
                      <div className="font-medium">Public</div>
                      <div className="text-xs text-muted-foreground">Visible to everyone</div>
                    </div>
                  </div>
                </SelectItem>
              </SelectContent>
            </Select>
          </div>

          {/* Short Links */}
          <div>
            <div className="flex items-center justify-between mb-3">
              <h3 className="text-sm font-semibold flex items-center gap-2">
                <LinkIcon className="w-4 h-4" />
                Short URLs
              </h3>
              <button
                onClick={handleCreateShortLink}
                disabled={creatingShortLink}
                className="inline-flex items-center gap-2 px-3 py-1.5 bg-primary text-primary-foreground rounded-md hover:bg-primary/90 transition-colors text-sm font-medium disabled:opacity-50"
              >
                {creatingShortLink ? (
                  <>
                    <Loader2 className="w-4 h-4 animate-spin" />
                    Creating...
                  </>
                ) : (
                  <>
                    <LinkIcon className="w-4 h-4" />
                    Create
                  </>
                )}
              </button>
            </div>

            {loadingShortLinks ? (
              <div className="text-center py-8 text-muted-foreground text-sm">
                <Loader2 className="w-5 h-5 animate-spin mx-auto mb-2" />
                Loading...
              </div>
            ) : shortLinks.length === 0 ? (
              <div className="text-center py-8 bg-muted/30 rounded-lg">
                <LinkIcon className="w-8 h-8 text-muted-foreground mx-auto mb-2" />
                <p className="text-sm text-muted-foreground">No short URLs yet</p>
                <p className="text-xs text-muted-foreground mt-1">Create one to easily share this file</p>
              </div>
            ) : (
              <div className="space-y-2">
                {shortLinks.map((link, index) => (
                  <div
                    key={index}
                    className="p-3 bg-muted/30 rounded-lg border border-border"
                  >
                    <div className="flex items-center justify-between gap-3">
                      <div className="flex-1 min-w-0">
                        <div className="text-sm font-mono font-medium truncate">
                          {link.url}
                        </div>
                        {isImage && (
                          <div className="text-xs text-muted-foreground mt-1.5 flex items-center gap-1">
                            <Sparkles className="w-3 h-3" />
                            Supports resolution variants: _480, _640, _800, _1280, _1920
                          </div>
                        )}
                      </div>
                      <div className="flex gap-2">
                        <button
                          onClick={() => handleCopyUrl(link.url)}
                          className="p-2 hover:bg-muted rounded-md transition-colors"
                          title="Copy URL"
                        >
                          {copiedUrl === link.url ? (
                            <Check className="w-4 h-4 text-green-600" />
                          ) : (
                            <Copy className="w-4 h-4 text-muted-foreground" />
                          )}
                        </button>
                        <button
                          onClick={() => window.open(link.url, "_blank")}
                          className="p-2 hover:bg-muted rounded-md transition-colors"
                          title="Open in new tab"
                        >
                          <ExternalLink className="w-4 h-4 text-muted-foreground" />
                        </button>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Image Variants */}
          {isImage && (
            <div>
              <div className="flex items-center justify-between mb-3">
                <div>
                  <h3 className="text-sm font-semibold flex items-center gap-2">
                    <Sparkles className="w-4 h-4" />
                    Image Variants
                  </h3>
                  <p className="text-xs text-muted-foreground mt-1">
                    Generated on-demand when first accessed
                  </p>
                </div>
                <button
                  onClick={loadVariants}
                  disabled={loadingVariants}
                  className="p-1.5 hover:bg-muted rounded-md transition-colors"
                  title="Refresh"
                >
                  <RefreshCw className={`w-4 h-4 text-muted-foreground ${loadingVariants ? "animate-spin" : ""}`} />
                </button>
              </div>

              {loadingVariants ? (
                <div className="text-center py-8 text-muted-foreground text-sm">
                  <Loader2 className="w-5 h-5 animate-spin mx-auto mb-2" />
                  Loading variants...
                </div>
              ) : variants.length === 0 ? (
                <div className="text-center py-8 bg-muted/30 rounded-lg border border-border border-dashed">
                  <Sparkles className="w-8 h-8 text-muted-foreground mx-auto mb-2" />
                  <p className="text-sm font-medium text-foreground">Variants are being generated</p>
                  <p className="text-xs text-muted-foreground mt-1 mb-3">This usually takes a few seconds</p>
                  <button
                    onClick={loadVariants}
                    className="inline-flex items-center gap-2 px-3 py-1.5 bg-primary text-primary-foreground rounded-md hover:bg-primary/90 transition-colors text-sm font-medium"
                  >
                    <RefreshCw className="w-4 h-4" />
                    Check Again
                  </button>
                </div>
              ) : (
                <div className="space-y-4">
                  {Object.entries(variantsByKind).map(([kind, kindVariants]) => (
                    <div key={kind}>
                      <h4 className="text-xs font-semibold text-muted-foreground uppercase tracking-wide mb-2">
                        {kind === "thumbnail" ? "Thumbnail" : kind === "web" ? "Web (WebP)" : kind.toUpperCase()}
                      </h4>
                      <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                        {kindVariants.map((variant, index) => (
                          <div
                            key={index}
                            className="p-3 bg-muted/30 rounded-lg border border-border"
                          >
                            <div className="flex items-start justify-between gap-2 mb-2">
                              <div className="flex-1 min-w-0">
                                <div className="text-sm font-medium">{variant.label}</div>
                                <div className="text-xs text-muted-foreground mt-1">
                                  {variant.width} × {variant.height > 0 ? variant.height : "auto"}
                                </div>
                                <div className="text-xs text-muted-foreground">{variant.mime}</div>
                              </div>
                            </div>
                            <div className="flex gap-2 mt-2">
                              <button
                                onClick={() => handleCopyUrl(variant.filepath)}
                                className="flex-1 inline-flex items-center justify-center gap-1.5 px-2 py-1.5 bg-primary/10 hover:bg-primary/20 text-primary rounded-md transition-colors text-xs font-medium"
                                title="Copy URL"
                              >
                                {copiedUrl === variant.filepath ? (
                                  <>
                                    <Check className="w-3 h-3" />
                                    Copied
                                  </>
                                ) : (
                                  <>
                                    <Copy className="w-3 h-3" />
                                    Copy
                                  </>
                                )}
                              </button>
                              <button
                                onClick={() => window.open(variant.filepath, "_blank")}
                                className="flex-1 inline-flex items-center justify-center gap-1.5 px-2 py-1.5 bg-muted hover:bg-muted/80 rounded-md transition-colors text-xs font-medium"
                                title="Open in new tab"
                              >
                                <ExternalLink className="w-3 h-3" />
                                View
                              </button>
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
