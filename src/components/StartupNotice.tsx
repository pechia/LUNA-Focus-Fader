import React from "react";
import type { Language } from "../types/audio";
import { getStrings } from "../lib/i18n";

interface StartupNoticeProps {
  language?: Language;
  onEnable: () => void;
  onDismiss: () => void;
}

/**
 * First-run subtle prompt inviting the user to enable Launch at startup
 * (defaults to OFF per specification).
 */
export const StartupNotice: React.FC<StartupNoticeProps> = React.memo(function StartupNotice({
  language = "ja",
  onEnable,
  onDismiss,
}) {
  const t = getStrings(language);
  return (
    <div className="startup-notice" role="status">
      <span>{t.startupNoticeText}</span>
      <div className="startup-notice-actions">
        <button type="button" className="notice-btn notice-btn-primary" onClick={onEnable}>
          {t.startupNoticeEnable}
        </button>
        <button type="button" className="notice-btn notice-btn-ghost" onClick={onDismiss}>
          {t.startupNoticeClose}
        </button>
      </div>
    </div>
  );
});
