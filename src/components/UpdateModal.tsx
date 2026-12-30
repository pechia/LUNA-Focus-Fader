import React from "react";
import type { Language, UpdateStatusDto } from "../types/audio";
import { getStrings } from "../lib/i18n";

interface UpdateModalProps {
  language: Language;
  currentVersion: string;
  status: UpdateStatusDto;
  onConfirmInstall: () => void;
  onClose: () => void;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export const UpdateModal: React.FC<UpdateModalProps> = ({
  language,
  currentVersion,
  status,
  onConfirmInstall,
  onClose,
}) => {
  const t = getStrings(language);
  const nextVersion = status.availableVersion ?? "";
  const pct =
    status.totalBytes && status.totalBytes > 0
      ? Math.min(100, Math.round((status.downloadedBytes / status.totalBytes) * 100))
      : null;

  return (
    <div
      className="update-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={t.updateModalTitle}
      onClick={() => {
        if (!status.downloading) onClose();
      }}
    >
      <div className="update-modal" onClick={(e) => e.stopPropagation()}>
        <div className="update-modal-header">
          <span className="update-modal-title">{t.updateModalTitle}</span>
          {nextVersion && <span className="update-version-chip">v{nextVersion}</span>}
        </div>

        <p className="update-modal-body">
          {t.updateModalBody(currentVersion, nextVersion)}
        </p>

        {status.releaseNotes && status.releaseNotes.trim().length > 0 && (
          <div className="update-release-notes">{status.releaseNotes.trim()}</div>
        )}

        {status.downloading && (
          <div className="update-progress-block">
            <div className="update-progress-meta">
              <span>{t.updateDownloadingLabel}</span>
              <span className="update-progress-num">
                {pct !== null
                  ? `${pct}% (${formatBytes(status.downloadedBytes)} / ${formatBytes(
                      status.totalBytes!,
                    )})`
                  : formatBytes(status.downloadedBytes)}
              </span>
            </div>
            <div className="update-progress-track">
              <div
                className={`update-progress-fill ${pct === null ? "is-indeterminate" : ""}`}
                style={{ width: pct !== null ? `${pct}%` : "45%" }}
              />
            </div>
          </div>
        )}

        {status.error && (
          <div className="update-error-box" role="alert">
            <span className="update-error-title">{t.updateDownloadFailed}</span>
            <span className="update-error-detail">{status.error}</span>
          </div>
        )}

        <div className="update-modal-actions">
          <button
            type="button"
            className="update-btn update-btn-ghost"
            disabled={status.downloading}
            onClick={onClose}
          >
            {t.updateModalCancel}
          </button>
          <button
            type="button"
            className="update-btn update-btn-primary"
            disabled={status.downloading || !nextVersion}
            onClick={onConfirmInstall}
          >
            {status.downloading ? t.updateDownloadingLabel : t.updateModalConfirm}
          </button>
        </div>
      </div>
    </div>
  );
};
