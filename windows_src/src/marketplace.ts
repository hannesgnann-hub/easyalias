// Marketplace view: browse market.easyalias.org inside the app.
//
// Only packages for this system are listed. Opening one shows every alias
// command and automation step. "Import" downloads the package and hands it to
// the normal import dialog, where the user picks what to take over. Login,
// likes and uploads stay on the website. See src-tauri/src/market_api.rs.

import {
  ArrowLeft,
  BadgeCheck,
  Code,
  Coffee,
  Container,
  Cpu,
  Database,
  Download,
  ExternalLink,
  GitBranch,
  Heart,
  Network,
  Package,
  Search,
  Server,
  Ship,
  SunMoon,
  Terminal,
  Users,
  Workflow,
  X,
  createIcons
} from "lucide";
import { replaceAppHtml } from "./a11y";
import { inspectBackupFile, openBackupImport } from "./aliases/backup";
import { inspectAutomationBackupFile, openAutomationBackupImport } from "./automations/backup";
import { marketplaceUrl, websiteUrl } from "./constants";
import { appElement } from "./dom";
import { escapeHtml } from "./html";
import { clearMessages } from "./messages";
import { invokeCommand, isTauriRuntime, openExternalLink } from "./platform";
import { render } from "./render";
import { state } from "./state";

const PLATFORM_NAME = "Windows";

type MarketStep = { kind: string; command: string; seconds: number; behavior: string };
type MarketItem = { kind: string; name: string; command: string | null; steps: MarketStep[] | null };
type SafetyNote = { label: string; level: string; command: string };
type MarketPackage = {
  slug: string;
  title: string;
  summary: string;
  author: string;
  category: string;
  platforms: string[];
  risk: string;
  source: string;
  aliasCount: number;
  automationCount: number;
  likeCount: number;
  downloadCount: number;
  createdAt: string;
  items?: MarketItem[];
  safetyNotes?: SafetyNote[];
};
type MarketPage = { packages: MarketPackage[]; total: number; nextOffset: number | null };
type Kind = "all" | "alias" | "automation";

let packages: MarketPackage[] = [];
let total = 0;
let nextOffset: number | null = null;
let loaded = false;
let loading = false;
let listError = "";
let query = "";
let kind: Kind = "all";
let requestId = 0;
let searchTimer: ReturnType<typeof setTimeout> | null = null;

let detail: MarketPackage | null = null;
let detailLoading = false;
let detailError = "";
let riskAccepted = false;
let importing = false;

const kindOptions: { value: Kind; label: string }[] = [
  { value: "all", label: "All" },
  { value: "alias", label: "Alias packs" },
  { value: "automation", label: "Automation packs" }
];

async function loadPackages(reset: boolean) {
  if (!isTauriRuntime()) {
    listError = "The marketplace only works in the EasyAlias app.";
    render();
    return;
  }
  const id = ++requestId;
  loading = true;
  listError = "";
  if (reset) {
    packages = [];
    nextOffset = null;
  }
  render();
  try {
    const page = await invokeCommand<MarketPage>("marketplace_packages", {
      offset: reset ? 0 : (nextOffset ?? 0),
      query,
      kind
    });
    // A newer search started meanwhile: drop this answer.
    if (id !== requestId) return;
    packages = reset ? page.packages : [...packages, ...page.packages];
    total = page.total;
    nextOffset = page.nextOffset;
    loaded = true;
  } catch (error) {
    if (id !== requestId) return;
    listError = String(error);
  }
  loading = false;
  render();
}

async function openPackage(slug: string) {
  const summary = packages.find((item) => item.slug === slug) ?? null;
  detail = summary;
  detailLoading = true;
  detailError = "";
  riskAccepted = false;
  render();
  try {
    const full = await invokeCommand<MarketPackage>("marketplace_package", { slug });
    if (detail?.slug !== slug) return;
    detail = full;
  } catch (error) {
    if (detail?.slug !== slug) return;
    detailError = String(error);
  }
  detailLoading = false;
  render();
}

function closePackage() {
  if (importing) return;
  detail = null;
  detailError = "";
  render();
}

async function importPackage(target: "alias" | "automation") {
  if (!detail || importing) return;
  if (detail.source === "community" && !riskAccepted) {
    detailError = "Confirm that you have read the commands first.";
    render();
    return;
  }
  importing = true;
  detailError = "";
  render();
  try {
    const path = await invokeCommand<string>("marketplace_download", {
      slug: detail.slug,
      acceptCommunityRisk: detail.source === "community" && riskAccepted
    });
    importing = false;
    detail = null;
    // The regular import dialog reviews the package again and does the import.
    if (target === "alias") {
      state.currentView = "aliases";
      openBackupImport();
      await inspectBackupFile(path);
    } else {
      state.currentView = "automations";
      openAutomationBackupImport();
      await inspectAutomationBackupFile(path);
    }
  } catch (error) {
    importing = false;
    detailError = String(error);
    render();
  }
}

export function openMarketplaceView() {
  clearMessages();
  state.marketplaceReturnView = state.currentView === "automations" ? "automations" : "aliases";
  state.currentView = "marketplace";
  if (!loaded && !loading) void loadPackages(true);
  else render();
}

export function closeMarketplaceView() {
  if (importing) return;
  detail = null;
  state.currentView = state.marketplaceReturnView;
  render();
}

// A topic icon makes the list easier to scan. Guessed from the package text.
const TOPICS: [RegExp, string][] = [
  [/\bgit\b|github|gitlab/i, "git-branch"],
  [/docker|container|compose|podman/i, "container"],
  [/kube|k8s|helm/i, "ship"],
  [/maven|gradle|java|spring/i, "coffee"],
  [/rust|cargo/i, "cpu"],
  [/node|npm|yarn|pnpm|javascript|typescript|python|pip|venv/i, "code"],
  [/brew|homebrew|apt|winget|choco|package manager/i, "package"],
  [/network|wifi|dns|\bip\b|port/i, "network"],
  [/light|dark mode|theme|appearance/i, "sun-moon"],
  [/ssh|deploy|server/i, "server"],
  [/database|sql|postgres|mysql|redis|mongo/i, "database"]
];

function topicIcon(pkg: MarketPackage) {
  // The title says most about a package, the category least.
  for (const text of [pkg.title, pkg.summary, pkg.category]) {
    const match = TOPICS.find(([pattern]) => pattern.test(text));
    if (match) return match[1];
  }
  return pkg.automationCount && !pkg.aliasCount ? "workflow" : "terminal";
}

function plural(count: number, one: string, many: string) {
  return `${count} ${count === 1 ? one : many}`;
}

function typeLabel(pkg: MarketPackage) {
  const parts = [];
  if (pkg.aliasCount) parts.push(plural(pkg.aliasCount, "alias", "aliases"));
  if (pkg.automationCount) parts.push(plural(pkg.automationCount, "automation", "automations"));
  return parts.join(" · ");
}

function sourceBadge(pkg: MarketPackage) {
  return pkg.source === "official"
    ? `<span class="market-badge is-official"><i data-lucide="badge-check"></i>Official</span>`
    : `<span class="market-badge is-community"><i data-lucide="users"></i>Community</span>`;
}

function riskBadge(risk: string) {
  if (risk === "dangerous") return `<span class="market-badge is-danger">Risky commands</span>`;
  if (risk === "warning") return `<span class="market-badge is-warning">Check commands</span>`;
  return "";
}

function renderStats(pkg: MarketPackage) {
  return `
    <span class="market-stats">
      ${pkg.aliasCount ? `<span title="${plural(pkg.aliasCount, "alias", "aliases")}"><i data-lucide="terminal"></i>${pkg.aliasCount}</span>` : ""}
      ${pkg.automationCount ? `<span title="${plural(pkg.automationCount, "automation", "automations")}"><i data-lucide="workflow"></i>${pkg.automationCount}</span>` : ""}
      <span title="${plural(pkg.downloadCount, "download", "downloads")}"><i data-lucide="download"></i>${pkg.downloadCount}</span>
      <span title="${plural(pkg.likeCount, "like", "likes")}"><i data-lucide="heart"></i>${pkg.likeCount}</span>
    </span>`;
}

function renderCard(pkg: MarketPackage) {
  return `
    <li>
      <button type="button" class="market-card" data-market-action="open" data-slug="${escapeHtml(pkg.slug)}" aria-label="${escapeHtml(`${pkg.title}, ${pkg.source === "official" ? "official" : "community"} package, ${typeLabel(pkg)}`)}">
        <span class="market-icon" aria-hidden="true"><i data-lucide="${topicIcon(pkg)}"></i></span>
        <span class="market-card-body">
          <span class="market-card-head">
            <strong>${escapeHtml(pkg.title)}</strong>
            ${riskBadge(pkg.risk)}
          </span>
          <span class="market-card-summary">${escapeHtml(pkg.summary)}</span>
          <span class="market-card-foot">
            <span class="market-author">${pkg.source === "official" ? `<i data-lucide="badge-check"></i>` : ""}${escapeHtml(pkg.author)}</span>
            ${renderStats(pkg)}
          </span>
        </span>
      </button>
    </li>`;
}

function renderSkeletons() {
  return `<ul class="market-grid" aria-hidden="true">${Array.from({ length: 6 }, () => `<li><span class="market-card is-skeleton"><span class="market-icon"></span><span class="market-card-body"><span class="skeleton-line is-title"></span><span class="skeleton-line"></span><span class="skeleton-line is-short"></span></span></span></li>`).join("")}</ul>`;
}

function renderSection(title: string, hint: string, items: MarketPackage[]) {
  if (!items.length) return "";
  return `
    <section class="market-section" aria-label="${escapeHtml(title)}">
      <div class="market-section-head">
        <h2>${escapeHtml(title)} <span>${items.length}</span></h2>
        <p>${escapeHtml(hint)}</p>
      </div>
      <ul class="market-grid">${items.map(renderCard).join("")}</ul>
    </section>`;
}

function renderList() {
  if (listError && !packages.length) {
    return `<div class="market-empty"><p class="modal-error" data-announce="assertive">${escapeHtml(listError)}</p><button class="ghost-button" type="button" data-market-action="retry">Try again</button></div>`;
  }
  if (!packages.length) {
    if (loading) return `<p class="visually-hidden" data-announce="polite">Loading packages…</p>${renderSkeletons()}`;
    return `<div class="market-empty"><p>No packages for ${PLATFORM_NAME} match your search.</p>${query || kind !== "all" ? `<button class="ghost-button" type="button" data-market-action="reset">Show all packages</button>` : ""}</div>`;
  }
  const official = packages.filter((pkg) => pkg.source === "official");
  const community = packages.filter((pkg) => pkg.source !== "official");
  return `
    <p class="market-count">${plural(total, "package", "packages")} for ${PLATFORM_NAME}${query ? ` matching “${escapeHtml(query)}”` : ""}</p>
    ${renderSection("From EasyAlias", "Made and checked by EasyAlias.", official)}
    ${renderSection(official.length ? "From the community" : "Packages", "Shared by other users. Read the commands before you import them.", community)}
    ${listError ? `<p class="modal-error" data-announce="assertive">${escapeHtml(listError)}</p>` : ""}
    ${
      nextOffset !== null
        ? `<div class="market-more"><button class="ghost-button" type="button" data-market-action="more" ${loading ? "disabled" : ""}>${loading ? "Loading…" : `Show more (${total - packages.length} left)`}</button></div>`
        : ""
    }`;
}

function renderStep(step: MarketStep) {
  if (step.kind === "wait") return `<li><code class="market-wait">wait ${step.seconds}s</code></li>`;
  return `<li><code>${escapeHtml(step.command)}${step.behavior === "background" ? " &amp;" : ""}</code></li>`;
}

function renderItems(items: MarketItem[]) {
  const aliases = items.filter((item) => item.kind === "alias");
  const automations = items.filter((item) => item.kind === "automation");
  return `
    ${
      aliases.length
        ? `<h3 class="market-section-title"><i data-lucide="terminal"></i>Aliases <span>${aliases.length}</span></h3>
          <div class="market-alias-table" role="list">
            ${aliases.map((item) => `<div class="market-alias-row" role="listitem"><strong>${escapeHtml(item.name)}</strong><code>${escapeHtml(item.command ?? "")}</code></div>`).join("")}
          </div>`
        : ""
    }
    ${
      automations.length
        ? `<h3 class="market-section-title"><i data-lucide="workflow"></i>Automations <span>${automations.length}</span></h3>
          <ul class="market-items">
            ${automations
              .map(
                (item) => `
                  <li>
                    <strong>${escapeHtml(item.name)}</strong>
                    <ol class="market-steps">${(item.steps ?? [{ kind: "command", command: item.command ?? "", seconds: 0, behavior: "wait" }]).map(renderStep).join("")}</ol>
                  </li>`
              )
              .join("")}
          </ul>`
        : ""
    }`;
}

function renderDetail() {
  if (!detail) return "";
  const pkg = detail;
  const community = pkg.source === "community";
  const notes = pkg.safetyNotes ?? [];
  const canImport = Boolean(pkg.items) && !detailLoading && !importing;
  return `
    <section class="modal-layer" role="dialog" aria-modal="true" aria-labelledby="market-detail-title" data-dialog="market-detail">
      <div class="modal-card market-detail">
        <div class="market-detail-head">
          <span class="market-icon is-large" aria-hidden="true"><i data-lucide="${topicIcon(pkg)}"></i></span>
          <div class="market-detail-title">
            <h2 id="market-detail-title">${escapeHtml(pkg.title)}</h2>
            <p class="market-badges">${sourceBadge(pkg)}${riskBadge(pkg.risk)}<span class="market-by">by ${escapeHtml(pkg.author)}</span></p>
          </div>
          <button class="ghost-button modal-close" type="button" data-market-action="close-detail" ${importing ? "disabled" : ""}>Close</button>
        </div>
        <p class="market-detail-summary">${escapeHtml(pkg.summary)}</p>
        ${renderStats(pkg)}
        ${
          notes.length
            ? `<div class="market-notes" role="note">
                <p><strong>Automatic check:</strong> these commands need a closer look.</p>
                <ul>${notes.map((note) => `<li>${escapeHtml(note.label)}${note.level === "dangerous" ? " (risky)" : ""}: <code>${escapeHtml(note.command)}</code></li>`).join("")}</ul>
              </div>`
            : ""
        }
        <div class="market-detail-items">
          ${detailLoading ? `<p class="market-empty" data-announce="polite">Loading commands…</p>` : pkg.items ? renderItems(pkg.items) : ""}
        </div>
        ${
          community && pkg.items
            ? `<label class="market-risk">
                <input type="checkbox" name="market-risk" ${riskAccepted ? "checked" : ""} ${importing ? "disabled" : ""} />
                <span>I have read the commands. Community packages come from other users, and automatic checks cannot guarantee they are safe.</span>
              </label>`
            : ""
        }
        ${detailError ? `<p class="modal-error" data-announce="assertive">${escapeHtml(detailError)}</p>` : ""}
        <div class="modal-actions market-actions">
          <a class="ghost-button" href="${marketplaceUrl}" target="_blank" rel="noreferrer" data-external-link>Open on website</a>
          ${
            pkg.aliasCount
              ? `<button class="primary-button" type="button" data-market-action="import-aliases" ${canImport ? "" : "disabled"}>${importing ? "Downloading…" : `Import aliases (${pkg.aliasCount})`}</button>`
              : ""
          }
          ${
            pkg.automationCount
              ? `<button class="primary-button" type="button" data-market-action="import-automations" ${canImport ? "" : "disabled"}>${importing ? "Downloading…" : `Import automations (${pkg.automationCount})`}</button>`
              : ""
          }
        </div>
        <p class="import-safety">Nothing is saved yet: the import dialog shows the package again and you choose what to take over. Imported automations never get a hotkey or schedule.</p>
      </div>
    </section>`;
}

export function renderMarketplaceView() {
  replaceAppHtml(`
    <section class="shell market-shell">
      <header class="topbar">
        <div>
          <p class="eyebrow">EasyAlias</p>
          <h1>Marketplace</h1>
        </div>
        <div class="topbar-actions">
          <a class="header-icon-button" href="${marketplaceUrl}" target="_blank" rel="noreferrer" title="Open market.easyalias.org" aria-label="Open the marketplace website in your browser" data-external-link><i data-lucide="external-link"></i></a>
          <button class="header-icon-button" type="button" title="Back" aria-label="Back" data-market-action="back"><i data-lucide="arrow-left"></i></button>
        </div>
      </header>

      <div class="market-hero">
        <p>Ready-made aliases and automations for ${PLATFORM_NAME}. Open a package to read every command, then import what you need.</p>
        <p class="market-privacy">Loads from market.easyalias.org when you open this page. Nothing from your own aliases is sent. <a href="${websiteUrl}/app-privacy/desktop/" target="_blank" rel="noreferrer" data-external-link>Privacy</a></p>
      </div>

      <div class="market-toolbar">
        <label class="market-search">
          <i data-lucide="search"></i>
          <span class="visually-hidden">Search packages</span>
          <input type="search" name="market-search" value="${escapeHtml(query)}" placeholder="Search, e.g. git, docker, brew" autocomplete="off" spellcheck="false" />
        </label>
        <div class="settings-segment market-kind" role="group" aria-label="Package type">
          ${kindOptions
            .map(
              (option) =>
                `<button type="button" class="settings-segment-option ${kind === option.value ? "is-selected" : ""}" aria-pressed="${kind === option.value}" data-market-action="kind" data-value="${option.value}"><span>${option.label}</span></button>`
            )
            .join("")}
        </div>
      </div>

      ${renderList()}
    </section>
    ${renderDetail()}
  `);

  createIcons({
    icons: { ArrowLeft, BadgeCheck, Code, Coffee, Container, Cpu, Database, Download, ExternalLink, GitBranch, Heart, Network, Package, Search, Server, Ship, SunMoon, Terminal, Users, Workflow, X },
    attrs: { "aria-hidden": "true", width: "20", height: "20", "stroke-width": "2" }
  });

  appElement.querySelectorAll<HTMLAnchorElement>("[data-external-link]").forEach((link) => {
    link.addEventListener("click", openExternalLink);
  });

  appElement.querySelector<HTMLInputElement>('input[name="market-search"]')?.addEventListener("input", (event) => {
    query = (event.target as HTMLInputElement).value;
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => void loadPackages(true), 300);
  });

  appElement.querySelector<HTMLInputElement>('input[name="market-risk"]')?.addEventListener("change", (event) => {
    riskAccepted = (event.target as HTMLInputElement).checked;
    if (riskAccepted && detailError) {
      detailError = "";
      render();
    }
  });

  appElement.querySelectorAll<HTMLButtonElement>("button[data-market-action]").forEach((button) => {
    button.addEventListener("click", () => {
      const action = button.dataset.marketAction;
      if (action === "back") closeMarketplaceView();
      else if (action === "retry") void loadPackages(true);
      else if (action === "more") void loadPackages(false);
      else if (action === "reset") {
        query = "";
        kind = "all";
        void loadPackages(true);
      } else if (action === "kind" && button.dataset.value && button.dataset.value !== kind) {
        kind = button.dataset.value as Kind;
        void loadPackages(true);
      } else if (action === "open" && button.dataset.slug) void openPackage(button.dataset.slug);
      else if (action === "close-detail") closePackage();
      else if (action === "import-aliases") void importPackage("alias");
      else if (action === "import-automations") void importPackage("automation");
    });
  });
}
