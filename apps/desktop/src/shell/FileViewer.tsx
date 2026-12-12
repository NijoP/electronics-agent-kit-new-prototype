// Viewer for a project file opened from the explorer: supports text/code/config files,
// images/screenshots, and PDF documents. Design files remain editable only through Schematic/PCB.
import { useEffect, useState } from "react";
import { api } from "../api";
import { formatSize, type FileContent } from "./files";

function isImageRel(rel: string): boolean {
  return /\.(png|jpe?g|gif|webp|svg)$/i.test(rel);
}

function isPdfRel(rel: string): boolean {
  return /\.pdf$/i.test(rel);
}

export function FileViewer({ projectId, rel, revision }: { projectId: string; rel: string; revision: number }) {
  const [content, setContent] = useState<FileContent | null>(null);
  const [dataUrl, setDataUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);

  useEffect(() => {
    let live = true;
    setDataUrl(null);
    if (isImageRel(rel) || isPdfRel(rel)) {
      api
        .projectFileReadDataUrl(projectId, rel)
        .then((url) => live && (setDataUrl(url), setContent(null), setError(null)))
        .catch((e) => live && (setDataUrl(null), setError(String(e).replace(/^Error: /, ""))));
    } else {
      api
        .projectFileRead(projectId, rel)
        .then((c) => live && (setContent(c), setError(null)))
        .catch((e) => live && (setContent(null), setError(String(e).replace(/^Error: /, ""))));
    }
    return () => {
      live = false;
    };
  }, [projectId, rel, revision, nonce]);

  return (
    <section className="file-viewer" aria-label={`File ${rel}`}>
      <header className="fv-head">
        <strong>{rel}</strong>
        {content && <span className="muted">{formatSize(content.size)}</span>}
        <span className="muted">Read-only view — edit the design in the Schematic and PCB editors</span>
        <span className="spacer" />
        <button type="button" onClick={() => setNonce((n) => n + 1)} title="Read the file from disk again">Reload</button>
      </header>
      {error && <p role="alert" className="explorer-error">{error}</p>}
      {dataUrl && isImageRel(rel) && (
        <div className="fv-media" style={{ padding: "12px", overflow: "auto", flex: 1 }}>
          <img src={dataUrl} alt={rel} style={{ maxWidth: "100%", height: "auto", borderRadius: "4px" }} />
        </div>
      )}
      {dataUrl && isPdfRel(rel) && (
        <iframe
          src={dataUrl}
          title={rel}
          style={{ width: "100%", flex: 1, minHeight: "480px", border: "none", background: "#111" }}
        />
      )}
      {content?.text != null && <pre className="fv-body" tabIndex={0}>{content.text}</pre>}
      {content?.binary && <p className="empty-state">Binary file ({formatSize(content.size)}): it cannot be shown as text.</p>}
      {content?.truncated && <p className="empty-state">This file is {formatSize(content.size)}, larger than the {formatSize(512 * 1024)} the viewer loads.</p>}
    </section>
  );
}
