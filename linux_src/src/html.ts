// HTML helpers for template-string rendering.

// Escape user-controlled strings before inserting them into template-string HTML.
export function escapeHtml(value: string) {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#039;");
}

// Shown in every import dialog: imported aliases and automations run as
// shell commands, so they deserve the same care as a script from the web.
export function renderImportTrustNote() {
  return `<strong class="import-trust-note">Packages and backups contain commands that run in your terminal, so only import files you trust and check every command first.</strong>`;
}
