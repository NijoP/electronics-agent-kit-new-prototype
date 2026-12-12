// Dedicated VS Code-style Project Files workspace in the main navigation rail.
import { useState } from "react";
import { EmptyState } from "../design/ui";
import { FileExplorer } from "../shell/FileExplorer";
import { FileViewer } from "../shell/FileViewer";
import type { FileEntry } from "../shell/files";
import { Icons } from "../shell/icons";
import { registerWorkspace } from "../shell/registry";

function FilesWorkspace({
  projectId,
  projectName,
  projectDir,
  revision,
}: {
  projectId: string | null;
  projectName: string | null;
  projectDir: string | null;
  revision: number | null;
}) {
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  if (!projectId) {
    return (
      <div className="files-ws" role="region" aria-label="Files workspace" style={{ padding: "24px" }}>
        <EmptyState title="No project open">
          Open or create a project from Home to browse, create, and upload project files, datasheets, PDFs, and screenshots.
        </EmptyState>
      </div>
    );
  }

  return (
    <div
      className="files-ws"
      role="region"
      aria-label="Files workspace"
      style={{ display: "grid", gridTemplateColumns: "300px minmax(0, 1fr)", height: "100%", minHeight: 0 }}
    >
      <aside
        style={{
          borderRight: "var(--border) solid var(--line)",
          display: "flex",
          flexDirection: "column",
          minHeight: 0,
          overflow: "auto",
          padding: "8px",
        }}
        aria-label="Project file tree"
      >
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: "6px" }}>
          <strong style={{ fontSize: "var(--fs-sm)" }}>Explorer · {projectName ?? "Project"}</strong>
          {notice && <span className="muted" style={{ fontSize: "var(--fs-xs)" }}>{notice}</span>}
        </div>
        <FileExplorer
          projectId={projectId}
          rootLabel={projectDir ?? projectName ?? undefined}
          revision={revision ?? 0}
          onOpen={(entry: FileEntry) => {
            if (!entry.is_dir) setSelectedFile(entry.rel);
          }}
          onRemoved={(rel, isDir) => {
            if (selectedFile && (selectedFile === rel || (isDir && selectedFile.startsWith(`${rel}/`)))) {
              setSelectedFile(null);
            }
          }}
          onRenamed={(from, to) => {
            if (selectedFile === from) setSelectedFile(to);
          }}
          notify={setNotice}
        />
      </aside>
      <main style={{ display: "flex", flexDirection: "column", minHeight: 0, overflow: "auto" }}>
        {selectedFile ? (
          <FileViewer projectId={projectId} rel={selectedFile} revision={revision ?? 0} />
        ) : (
          <div style={{ padding: "24px" }}>
            <EmptyState title="Select a file to inspect">
              Create files/folders or upload PDFs, datasheets, images, screenshots, and source files from the Explorer toolbar on the left.
            </EmptyState>
          </div>
        )}
      </main>
    </div>
  );
}

registerWorkspace({
  id: "files",
  label: "Files workspace",
  navLabel: "Files",
  icon: Icons.files,
  order: 4,
  render: (ctx) => (
    <FilesWorkspace
      projectId={ctx.projectId}
      projectName={ctx.projectName}
      projectDir={ctx.projectDir}
      revision={ctx.revision}
    />
  ),
});
